use crate::finding::{Fault, Finding};
use crate::tree::{File, Tree};
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;
use std::process::Command;
use std::{env, fs, process};

const SCRATCH: &str = "$scratch";

#[derive(Deserialize)]
struct Commands {
    command: Vec<Program>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Program {
    gate: String,
    words: Vec<String>,
    files: Option<String>,
    shebang: Option<String>,
    directories: bool,
    crates: bool,
    refused_output: Option<String>,
}

fn select<'tree>(tree: &'tree Tree, program: &Program) -> Vec<&'tree File> {
    let compile = |text: &Option<String>| {
        text.as_ref().map(|text| Regex::new(text).expect("a pattern"))
    };
    let (files, shebang) = (compile(&program.files), compile(&program.shebang));
    let selected = tree.files.iter().filter(|file| {
        let line = file.text.lines().next().unwrap_or_default();
        files.as_ref().is_some_and(|files| files.is_match(&file.path))
            || shebang.as_ref().is_some_and(|shebang| shebang.is_match(line))
    });
    selected.collect()
}

pub fn judge(tree: &Tree) -> Result<Vec<Finding>, Fault> {
    let commands: Commands = toml::from_str(include_str!("../commands.toml"))
        .expect("commands.toml");
    let mut findings = Vec::new();
    let commands = commands.command.iter();
    for program in commands.filter(|program| !program.crates || !tree.crates.is_empty()) {
        let selected = select(tree, program);
        if program.directories {
            let directories = selected
                .par_iter()
                .map(|file| run(tree, program, &[parent_directory(&file.path)]));
            for report in directories.collect::<Result<Vec<_>, Fault>>()? {
                findings.extend(report.map(Report::print));
            }
        } else if !selected.is_empty() || (program.files.is_none() && program.shebang.is_none()) {
            let paths: Vec<&str> = selected.iter().map(|file| file.path.as_str()).collect();
            findings.extend(run(tree, program, &paths)?.map(Report::print));
        }
    }
    Ok(findings)
}

fn parent_directory(path: &str) -> &str {
    path.rsplit_once('/').map_or(".", |(directory, _)| directory)
}

struct Report {
    text: String,
    finding: Finding,
}

impl Report {
    fn print(self) -> Finding {
        print!("{}", self.text);
        self.finding
    }
}

fn run(tree: &Tree, program: &Program, paths: &[&str]) -> Result<Option<Report>, Fault> {
    let name = paths.first().unwrap_or(&".").replace('/', "-");
    let scratch = env::temp_dir().join(format!("gates-{}-{name}", process::id()));
    let words = program.words.iter().map(|word| match word.as_str() {
        SCRATCH => scratch.display().to_string(),
        _ => word.clone(),
    });
    let words: Vec<String> = words.collect();
    let fault = Fault::at(&words[0]);
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).args(paths).current_dir(&tree.root);
    let output = command.output().map_err(|error| fault(&error))?;
    if scratch.exists() {
        fs::remove_dir_all(&scratch).map_err(|error| fault(&error))?;
    }
    let text = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    let refused = program.refused_output.as_ref().is_some_and(|refused| text.contains(refused));
    if output.status.success() && !refused {
        return Ok(None);
    }
    let path = if program.directories { paths[0] } else { "." };
    let message = format!("`{}` reports what is printed above.", program.words.join(" "));
    let finding = Finding::of(&program.gate, path, message);
    Ok(Some(Report { text: text.into_owned(), finding }))
}

#[cfg(test)]
mod tests {
    use super::parent_directory;

    #[test]
    fn a_file_at_the_root_has_the_root_as_its_directory() {
        assert_eq!(parent_directory("book.toml"), ".");
    }

    #[test]
    fn a_file_below_the_root_has_its_own_directory() {
        assert_eq!(parent_directory("crates/harbor/docs/book.toml"), "crates/harbor/docs");
    }
}
