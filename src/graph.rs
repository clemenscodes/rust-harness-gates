use crate::finding::{Fault, Finding};
use crate::tree::{File, Tree};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Manifest {
    package: Package,
    #[serde(rename = "lib")]
    library: Library,
    dependencies: toml::Table,
    #[serde(rename = "dev-dependencies")]
    development_dependencies: toml::Table,
    #[serde(rename = "build-dependencies")]
    build_dependencies: toml::Table,
    target: BTreeMap<String, Manifest>,
    features: BTreeMap<String, Vec<String>>,
    lints: toml::Table,
    workspace: Workspace,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Package {
    name: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Library {
    #[serde(rename = "crate-type", alias = "crate_type")]
    crate_types: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Workspace {
    members: BTreeSet<String>,
    dependencies: toml::Table,
    lints: toml::Table,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Project {
    pub id: String,
    pub tags: Vec<String>,
    #[serde(rename = "dependsOn")]
    depends_on: Vec<Relation>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Relation {
    Production(String),
    Scoped {
        id: String,
        #[serde(default)]
        scope: String,
    },
}

pub struct Dependency {
    pub name: String,
    pub development: bool,
    pub directory: Option<String>,
}

pub struct Crate {
    pub directory: String,
    pub name: String,
    pub dependencies: Vec<Dependency>,
    pub project: Option<Project>,
    pub terms: BTreeMap<String, String>,
    pub entry: Option<&'static str>,
}

pub struct JavaProject {
    pub directory: String,
    pub terms: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<ForeignPackage>,
}

#[derive(Deserialize)]
struct ForeignPackage {
    name: String,
    source: Option<String>,
    manifest_path: PathBuf,
    dependencies: Vec<ForeignDependency>,
}

#[derive(Deserialize)]
struct ForeignDependency {
    name: String,
    kind: Option<String>,
}

impl ForeignPackage {
    fn directory(&self) -> Result<String, Fault> {
        let path = self.manifest_path.with_file_name("");
        let segments: Vec<&str> = path.iter().filter_map(|segment| segment.to_str()).collect();
        let mut directories = (0..segments.len()).map(|start| segments[start..].join("/"));
        let directory = directories.find(|directory| directory.replace('/', "_") == self.name);
        let directory = directory.map(|directory| format!("crates/{directory}"));
        directory.ok_or_else(|| {
            let message = format!("no end of this path spells the name of the crate `{}`", self.name);
            Fault::at(self.manifest_path.display())(&message)
        })
    }
}

fn parse_manifest(file: &File) -> Result<Manifest, Fault> {
    toml::from_str(&file.text).map_err(|error| Fault::at(&file.path)(&error))
}

const FIXTURE: &str = "fixture";
const MAIN: &str = "main.rs";
const LOADABLE_LIBRARY: &str = "cdylib";

pub fn program_entry(manifest: &File) -> Result<&'static str, Fault> {
    Ok(parse_manifest(manifest)?.library_entry().unwrap_or(MAIN))
}

impl Manifest {
    fn library_entry(&self) -> Option<&'static str> {
        (self.library.crate_types == [LOADABLE_LIBRARY]).then_some("lib.rs")
    }

    fn fixture_owners(&self) -> Vec<&str> {
        let tables = [&self.dependencies, &self.workspace.dependencies];
        let entries = tables.into_iter().flatten().filter(|(_, entry)| {
            let features = entry.get("features").and_then(toml::Value::as_array);
            features
                .is_some_and(|features| features.iter().any(|name| name.as_str() == Some(FIXTURE)))
        });
        let features = self.features.iter().filter(|(name, enabled)| {
            let mut enabled = enabled.iter().filter_map(|entry| entry.rsplit('/').next());
            *name != FIXTURE && enabled.any(|entry| entry == FIXTURE)
        });
        let names = entries.map(|(name, _)| name).chain(features.map(|(name, _)| name));
        let platforms = self.target.values().flat_map(Self::fixture_owners);
        names.map(String::as_str).chain(platforms).collect()
    }

    fn dependencies(&self, workspace: &Workspace, directory: &str) -> Vec<Dependency> {
        let tables = [
            (false, &self.dependencies),
            (false, &self.build_dependencies),
            (true, &self.development_dependencies),
        ];
        let mut dependencies = Vec::new();
        for (development, table) in tables {
            for (name, entry) in table {
                let own = entry.get("path").and_then(toml::Value::as_str);
                let shared = workspace
                    .dependencies
                    .get(name)
                    .and_then(|entry| entry.get("path")?.as_str());
                let own = own.map(|path| resolve(directory, path));
                let directory = own.or_else(|| shared.map(|path| resolve("", path)));
                dependencies.push(Dependency { name: name.clone(), development, directory });
            }
        }
        let platforms = self.target.values();
        dependencies
            .extend(platforms.flat_map(|manifest| manifest.dependencies(workspace, directory)));
        dependencies
    }
}

fn resolve(directory: &str, path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    for segment in directory.split('/').chain(path.split('/')) {
        match segment {
            "" | "." => {}
            ".." => drop(segments.pop()),
            _ => segments.push(segment),
        }
    }
    segments.join("/")
}

impl Crate {
    pub fn read(files: &[File]) -> Result<Vec<Self>, Fault> {
        let find = |path: String| files.iter().find(move |file| file.path == path);
        let workspace = match find("Cargo.toml".into()) {
            Some(file) => parse_manifest(file)?.workspace,
            None => Workspace::default(),
        };
        let mut crates = Vec::new();
        for file in files.iter().filter(|file| file.path.starts_with("crates/")) {
            let Some(directory) = file.path.strip_suffix("/Cargo.toml") else {
                continue;
            };
            let manifest = parse_manifest(file)?;
            let project = match find(format!("{directory}/moon.yml")) {
                Some(file) => Some(
                    ast_grep_config::from_str(&file.text)
                        .map_err(|error| Fault::at(&file.path)(&error))?,
                ),
                None => None,
            };
            let terms = match find(format!("{directory}/vocabulary.toml")) {
                Some(file) => {
                    toml::from_str(&file.text).map_err(|error| Fault::at(&file.path)(&error))?
                }
                None => BTreeMap::new(),
            };
            let main = find(format!("{directory}/src/{MAIN}")).map(|_| MAIN);
            crates.push(Self {
                entry: manifest.library_entry().or(main),
                directory: directory.to_string(),
                dependencies: manifest.dependencies(&workspace, directory),
                name: manifest.package.name,
                project,
                terms,
            });
        }
        Ok(crates)
    }

    pub fn read_foreign(root: &Path) -> Result<Vec<Self>, Fault> {
        let fault = Fault::at("cargo metadata");
        let mut command = Command::new("cargo");
        command.args(["metadata", "--locked", "--format-version", "1"]).current_dir(root);
        let output = command.output().map_err(|error| fault(&error))?;
        if !output.status.success() {
            return Err(fault(&String::from_utf8_lossy(&output.stderr)));
        }
        let metadata: Metadata = serde_json::from_slice(&output.stdout)
            .map_err(|error| fault(&error))?;
        let mut crates = Vec::new();
        for package in metadata.packages.into_iter().filter(|package| package.source.is_some()) {
            let path = package.manifest_path.with_file_name("vocabulary.toml");
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let directory = package.directory()?;
            let dependencies = package.dependencies.into_iter().map(|dependency| Dependency {
                development: dependency.kind.is_some(),
                name: dependency.name,
                directory: None,
            });
            crates.push(Self {
                directory,
                name: package.name,
                dependencies: dependencies.collect(),
                project: None,
                terms: toml::from_str(&text).map_err(|error| Fault::at(path.display())(&error))?,
                entry: None,
            });
        }
        Ok(crates)
    }

    pub fn vocabulary_path(&self) -> String {
        format!("{}/vocabulary.toml", self.directory)
    }

    pub fn expected_name(&self) -> String {
        self.directory.trim_start_matches("crates/").replace('/', "_")
    }

    fn dependency_scopes(&self) -> BTreeMap<String, &'static str> {
        let local = self.dependencies.iter().filter_map(|dependency| {
            let name = dependency
                .directory
                .as_ref()?
                .trim_start_matches("crates/")
                .replace('/', "_");
            Some((name, if dependency.development { "development" } else { "production" }))
        });
        let mut scopes = BTreeMap::new();
        for (name, scope) in local {
            let entry = scopes.entry(name).or_insert(scope);
            if scope == "production" {
                *entry = scope;
            }
        }
        scopes
    }
}

impl JavaProject {
    pub fn try_read(files: &[File]) -> Result<Vec<Self>, Fault> {
        let mut projects = Vec::new();
        for file in files.iter().filter(|file| !file.path.starts_with("crates/")) {
            let Some(directory) = file.path.strip_suffix("/vocabulary.toml") else {
                continue;
            };
            let is_java_source = |source: &File| {
                source.path.ends_with(".java") && Path::new(&source.path).starts_with(directory)
            };
            if files.iter().any(is_java_source) {
                let terms = toml::from_str(&file.text)
                    .map_err(|error| Fault::at(&file.path)(&error))?;
                projects.push(Self { directory: directory.to_string(), terms });
            }
        }
        Ok(projects)
    }

    pub fn vocabulary_path(&self) -> String {
        format!("{}/vocabulary.toml", self.directory)
    }
}

impl Project {
    fn relation_scopes(&self) -> BTreeMap<String, &str> {
        let scopes = self.depends_on.iter().map(|relation| match relation {
            Relation::Production(id) => (id.clone(), "production"),
            Relation::Scoped { id, scope } if scope.is_empty() => (id.clone(), "production"),
            Relation::Scoped { id, scope } => (id.clone(), scope.as_str()),
        });
        scopes.collect()
    }
}

pub fn judge(tree: &Tree) -> Vec<Finding> {
    let mut findings = judge_manifests(tree);
    for item in &tree.crates {
        let expected = item.expected_name();
        let mut report = |gate: &str, file: &str, message: String| {
            findings.push(Finding::of(gate, &format!("{}/{file}", item.directory), message));
        };
        if item.name != expected {
            report(
                "crate-name",
                "Cargo.toml",
                format!("the crate is named `{}`, and its path names it `{expected}`.", item.name),
            );
        }
        let Some(project) = &item.project else {
            report(
                "dependencies",
                "moon.yml",
                "the crate has no moon.yml, so moon knows nothing of it.".into(),
            );
            continue;
        };
        if project.id != expected {
            report(
                "crate-name",
                "moon.yml",
                format!(
                    "the project of moon is `{}`, and its path names it `{expected}`.",
                    project.id
                ),
            );
        }
        let (named, related) = (item.dependency_scopes(), project.relation_scopes());
        for (name, scope) in &named {
            if related.get(name) != Some(scope) {
                report(
                    "dependencies",
                    "moon.yml",
                    format!(
                        "the dependsOn leaves out the {scope} dependency `{name}` of the Cargo.toml, so neither the cache nor the constraints of moon see it."
                    ),
                );
            }
        }
        for name in related.keys().filter(|name| !named.contains_key(*name)) {
            report(
                "dependencies",
                "moon.yml",
                format!("the dependsOn names `{name}`, which the Cargo.toml never names."),
            );
        }
    }
    findings
}

fn judge_lints(tree: &Tree, path: &str, lints: &toml::Table) -> Option<Finding> {
    if lints.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
        return None;
    }
    let directory = Path::new(path).parent()?;
    if !tree.setting.admits_within("unsafe-code", directory) {
        let message = "takes no lint of the workspace: it needs `[lints]` with `workspace = true`.";
        return Some(Finding::of("lint", path, message.into()));
    }
    let warnings = lints.get("rust").and_then(|table| table.get("warnings"));
    let level = warnings.map(|warnings| warnings.get("level").unwrap_or(warnings));
    if level.and_then(toml::Value::as_str) == Some("deny") {
        return None;
    }
    let message = "names lints of its own for its admitted `unsafe`, and they lack `warnings = \"deny\"` under `[lints.rust]`.";
    Some(Finding::of("lint", path, message.into()))
}

fn judge_manifests(tree: &Tree) -> Vec<Finding> {
    let mut findings = Vec::new();
    let manifests = tree.files.iter().filter(|file| {
        file.path == "Cargo.toml"
            || (file.path.starts_with("crates/") && file.path.ends_with("/Cargo.toml"))
    });
    for file in manifests {
        let Ok(manifest) = parse_manifest(file) else {
            continue;
        };
        for name in manifest.fixture_owners() {
            findings.push(Finding::of("test", &file.path, format!("`{name}` enables the feature `fixture` for production code. Only an entry of [dev-dependencies] enables it.")));
        }
        let level = |lints: &toml::Table| {
            lints.get("rust").and_then(|table| table.get("unsafe_code")).cloned()
        };
        if file.path != "Cargo.toml" {
            if level(&manifest.lints).is_some() {
                findings.push(Finding::of(
                    "unsafe-code",
                    &file.path,
                    "sets the lint unsafe_code outside the manifest of the workspace.".into(),
                ));
            }
            findings.extend(judge_lints(tree, &file.path, &manifest.lints));
            continue;
        }
        if level(&manifest.workspace.lints).as_ref().and_then(toml::Value::as_str) != Some("forbid")
        {
            findings.push(Finding::of(
                "unsafe-code",
                &file.path,
                "the manifest of the workspace must forbid unsafe_code.".into(),
            ));
        }
        let directories: BTreeSet<String> = tree
            .crates
            .iter()
            .map(|item| item.directory.clone())
            .collect();
        let members: BTreeSet<String> = manifest.workspace.members.into_iter().collect();
        for directory in members.symmetric_difference(&directories) {
            let state = if members.contains(directory) {
                "is a member without a crate"
            } else {
                "is a crate that is no member"
            };
            findings.push(Finding::of(
                "dependencies",
                &file.path,
                format!("`{directory}` {state}."),
            ));
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directory_of(name: &str, directory: &str) -> Result<String, Fault> {
        let manifest_path = Path::new("/checkout").join(directory).join("Cargo.toml");
        let package = ForeignPackage {
            name: name.into(),
            source: None,
            manifest_path,
            dependencies: Vec::new(),
        };
        package.directory()
    }

    #[test]
    fn a_directory_of_a_foreign_crate_has_its_underscores() {
        let directory = "crates/kitchen/infrastructure/core_reader/scheduler";
        let name = "kitchen_infrastructure_core_reader_scheduler";
        assert!(directory_of(name, directory).is_ok_and(|found| found == directory));
    }

    #[test]
    fn a_foreign_crate_whose_path_does_not_spell_its_name_is_an_error() {
        let fault = directory_of("kitchen_core_recipe", "recipe").expect_err("a fault");
        let message = "/checkout/recipe/Cargo.toml: no end of this path spells the name of the crate `kitchen_core_recipe`";
        assert_eq!(fault.to_string(), message);
    }
}
