use crate::finding::{Fault, Finding};
use crate::graph::program_entry;
use crate::rules::{END_TO_END_SETTING, is_end_to_end};
use crate::setting::Setting;
use crate::source::Source;
use crate::tree::File;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};

const REGION: usize = 0;
const PROFILE_VARIABLE: &str = "LLVM_PROFILE_FILE";
const FLAG_VARIABLE: &str = "CARGO_BUILD_RUSTFLAGS";
const FLAGS: &str = "-Cinstrument-coverage -Cllvm-args=-runtime-counter-relocation";

#[derive(Deserialize)]
struct Artifact {
    reason: String,
    executable: Option<PathBuf>,
    manifest_path: Option<PathBuf>,
    profile: Option<Profile>,
}

#[derive(Deserialize)]
struct Profile {
    test: bool,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    manifest_path: PathBuf,
}

#[derive(Deserialize)]
struct Export {
    data: Vec<Data>,
}

#[derive(Deserialize)]
struct Data {
    functions: Vec<Function>,
}

#[derive(Deserialize)]
struct Function {
    filenames: Vec<String>,
    regions: Vec<[usize; 8]>,
}

struct Directory(PathBuf);

impl Drop for Directory {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("[COVERAGE] {}: {error}", self.0.display());
        }
    }
}

fn output(command: &mut Command) -> Result<Vec<u8>, Fault> {
    let program = command.get_program().to_string_lossy().into_owned();
    let fault = Fault::at(&program);
    let output = command.stderr(Stdio::inherit()).output().map_err(|error| fault(&error))?;
    match output.status.success() {
        true => Ok(output.stdout),
        false => Err(fault(&output.status)),
    }
}

pub fn judge(package: &str, arguments: &[&str]) -> Result<Vec<Finding>, Fault> {
    let Options { programs, test_crates, arguments } = split_options(arguments);
    let setting = Setting::read(Path::new("."))?;
    let target = std::env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into());
    let directory = Path::new(&target).join(format!("coverage_profiles/{}", process::id()));
    fs::create_dir_all(&directory).map_err(|error| Fault::at(directory.display())(&error))?;
    let directory = fs::canonicalize(&directory)
        .map_err(|error| Fault::at(directory.display())(&error))?;
    let directory = Directory(directory);
    let end_to_end = fs::read_to_string(END_TO_END_SETTING).unwrap_or_default();
    let end_to_end = test_crates
        .iter()
        .chain([&package])
        .any(|name| is_end_to_end(&end_to_end, name));
    let (build, run, profile): (&[&str], &[&str], &str) = match end_to_end {
        true => (&["test", "--tests"], &["test", "--tests"], "%p-%m%c.profraw"),
        false => (
            &["test"],
            &["nextest", "run", "--profile", "debug", "--no-tests=warn"],
            "%p-%m.profraw",
        ),
    };
    let cargo = |words: &[&str], profile: &Path| {
        let mut command = Command::new("cargo");
        command.args(words).args(["--locked", "--package", package]);
        for test_crate in &test_crates {
            command.args(["--package", test_crate]);
        }
        command.args(arguments);
        command.env(PROFILE_VARIABLE, directory.0.join(profile));
        command.env(FLAG_VARIABLE, FLAGS);
        command
    };
    let build_profile = Path::new("build").join(profile);
    let build = output(
        cargo(build, &build_profile).args(["--no-run", "--message-format=json-render-diagnostics"]),
    )?;
    let manifest = manifest(package)?;
    let mut executables = executables(&build, &manifest)?;
    executables.extend(programs);
    if executables.is_empty() {
        return Err(Fault::from("cargo build made no executable of tests."));
    }
    output(cargo(run, Path::new(profile)).stdout(Stdio::inherit()))?;
    let root = std::env::current_dir()
        .map_err(|error| Fault::at("the current directory")(&error))?;
    let sources = manifest.with_file_name("src");
    let text = fs::read_to_string(&manifest)
        .map_err(|error| Fault::at(manifest.display())(&error))?;
    let entry = program_entry(&File { path: manifest.display().to_string(), text })?;
    let regions = export(&directory.0, &executables, &sources)?;
    let mut findings = select_gaps(&regions, &sources.join(entry))?;
    for finding in &mut findings {
        let path = Path::new(&finding.path)
            .strip_prefix(&root)
            .map(|path| path.display().to_string());
        finding.path = path.unwrap_or(finding.path.clone());
    }
    findings.retain(|finding| !setting.admits(finding));
    if findings.is_empty() {
        println!("[COVERAGE] every region of {package} is covered by its tests or admitted.");
    }
    Ok(findings)
}

struct Options<'a> {
    programs: Vec<PathBuf>,
    test_crates: Vec<&'a str>,
    arguments: &'a [&'a str],
}

fn split_options<'a>(arguments: &'a [&'a str]) -> Options<'a> {
    let mut options = Options { programs: Vec::new(), test_crates: Vec::new(), arguments };
    while let [option @ ("--program" | "--test-crate"), value, rest @ ..] = options.arguments {
        match *option {
            "--program" => options.programs.push(PathBuf::from(value)),
            _ => options.test_crates.push(value),
        }
        options.arguments = rest;
    }
    options
}

fn manifest(package: &str) -> Result<PathBuf, Fault> {
    let words = ["metadata", "--locked", "--no-deps", "--format-version", "1"];
    let metadata = output(Command::new("cargo").args(words))?;
    let metadata: Metadata = serde_json::from_slice(&metadata)
        .map_err(|error| Fault::at("cargo metadata")(&error))?;
    let package = metadata.packages.into_iter().find(|item| item.name == package);
    package
        .map(|package| package.manifest_path)
        .ok_or(Fault::from("the workspace has no crate of this name."))
}

fn executables(build: &[u8], manifest: &Path) -> Result<Vec<PathBuf>, Fault> {
    let mut executables = Vec::new();
    for line in build.split(|byte| *byte == b'\n').filter(|line| line.starts_with(b"{")) {
        let artifact = serde_json::from_slice(line)
            .map_err(|error| Fault::at("cargo build")(&error))?;
        let Artifact { reason, executable, manifest_path, profile } = artifact;
        let is_test = reason == "compiler-artifact" && profile.is_some_and(|profile| profile.test);
        if is_test && manifest_path.is_some_and(|path| path == manifest) {
            executables.extend(executable);
        }
    }
    Ok(executables)
}

type Span = [usize; 4];

fn export(
    directory: &Path,
    executables: &[PathBuf],
    sources: &Path,
) -> Result<BTreeMap<(String, Span), usize>, Fault> {
    let library = output(Command::new("rustc").args(["--print", "target-libdir"]))?;
    let library = PathBuf::from(String::from_utf8_lossy(&library).trim());
    let tool = |name: &str| Command::new(library.with_file_name("bin").join(name));
    let sections = output(tool("llvm-objdump").arg("--section-headers").args(executables))?;
    if !String::from_utf8_lossy(&sections).contains("__llvm_cov") {
        return Ok(BTreeMap::new());
    }
    let entries = fs::read_dir(directory)
        .map_err(|error| Fault::at(directory.display())(&error))?;
    let profiles: Vec<PathBuf> = entries.filter_map(|entry| Some(entry.ok()?.path())).collect();
    let profiles: Vec<_> = profiles
        .iter()
        .filter(|path| path.extension() == Some(OsStr::new("profraw")))
        .collect();
    let empty_profile = directory.join("empty.proftext");
    let profiles = match profiles.is_empty() {
        true => {
            fs::write(&empty_profile, "")
                .map_err(|error| Fault::at(empty_profile.display())(&error))?;
            vec![&empty_profile]
        }
        false => profiles,
    };
    let data = directory.join("coverage.profdata");
    output(tool("llvm-profdata").args(["merge", "-sparse", "-o"]).arg(&data).args(profiles))?;
    let mut command = tool("llvm-cov");
    command.args(["export", "-format=text"]).arg(format!("-instr-profile={}", data.display()));
    for executable in executables {
        command.arg("-object").arg(executable);
    }
    let export = output(command.arg("-sources").arg(sources))?;
    let export: Export = serde_json::from_slice(&export)
        .map_err(|error| Fault::at("llvm-cov export")(&error))?;
    let mut regions = BTreeMap::new();
    for function in export.data.into_iter().flat_map(|data| data.functions) {
        for [line, column, end_line, end_column, count, file, _, kind] in function.regions {
            let path = &function.filenames[file];
            if kind == REGION && Path::new(path).starts_with(sources) {
                let span = [line, column, end_line, end_column];
                let greatest = regions.entry((path.clone(), span)).or_insert(count);
                *greatest = count.max(*greatest);
            }
        }
    }
    Ok(regions)
}

fn select_gaps(
    regions: &BTreeMap<(String, Span), usize>,
    entry: &Path,
) -> Result<Vec<Finding>, Fault> {
    let mut ends: BTreeMap<&str, usize> = BTreeMap::new();
    let mut findings = Vec::new();
    for ((path, [line, column, ..]), _) in regions.iter().filter(|(_, count)| **count == 0) {
        if Path::new(path) == entry {
            continue;
        }
        if !ends.contains_key(path.as_str()) {
            let text = fs::read_to_string(path).map_err(|error| Fault::at(path)(&error))?;
            let lines_before = |end: usize| {
                text.get(..end).map_or(usize::MAX, |front| front.lines().count() + 1)
            };
            let source = Source::parse(&File { path: path.clone(), text: text.clone() });
            let end = source.map_or(usize::MAX, |source| lines_before(source.production_end));
            ends.insert(path, end);
        }
        if *line < ends[path.as_str()] {
            let message = String::from("no test covers this region.");
            findings.push(Finding::at("coverage", path, (*line, *column), message));
        }
    }
    Ok(findings)
}
