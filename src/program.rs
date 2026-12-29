use crate::finding::{Fault, Finding};
use crate::tree::{File, Tree};
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{env, fs, process};

const SCRATCH: &str = "$scratch";

static SCRATCH_NUMBER: AtomicUsize = AtomicUsize::new(0);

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

pub fn judge(tree: &Tree) -> Result<Vec<Report>, Fault> {
    let commands: Commands = toml::from_str(include_str!("../commands.toml"))
        .expect("commands.toml");
    let programs = commands.command.par_iter();
    let programs = programs.filter(|program| !program.crates || !tree.crates.is_empty());
    let reports = programs.map(|program| judge_program(tree, program));
    Ok(reports.collect::<Result<Vec<_>, Fault>>()?.into_iter().flatten().collect())
}

fn judge_program(tree: &Tree, program: &Program) -> Result<Vec<Report>, Fault> {
    let selected = select(tree, program);
    if program.directories {
        let reports = selected
            .par_iter()
            .map(|file| run(tree, program, &[parent_directory(&file.path)]));
        return Ok(reports.collect::<Result<Vec<_>, Fault>>()?.into_iter().flatten().collect());
    }
    if selected.is_empty() && (program.files.is_some() || program.shebang.is_some()) {
        return Ok(Vec::new());
    }
    let paths: Vec<&str> = selected.iter().map(|file| file.path.as_str()).collect();
    Ok(run(tree, program, &paths)?.into_iter().collect())
}

fn parent_directory(path: &str) -> &str {
    path.rsplit_once('/').map_or(".", |(directory, _)| directory)
}

pub struct Report {
    text: String,
    finding: Finding,
}

impl Report {
    pub fn print(self) -> Finding {
        print!("{}", self.text);
        self.finding
    }
}

fn scratch_directory() -> PathBuf {
    let number = SCRATCH_NUMBER.fetch_add(1, Ordering::Relaxed);
    env::temp_dir().join(format!("gates-{}-{number}", process::id()))
}

fn run(tree: &Tree, program: &Program, paths: &[&str]) -> Result<Option<Report>, Fault> {
    let scratch = scratch_directory();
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
    use super::{parent_directory, scratch_directory};

    #[test]
    fn two_programs_never_share_a_scratch_directory() {
        assert_ne!(scratch_directory(), scratch_directory());
    }

    #[test]
    fn a_file_at_the_root_has_the_root_as_its_directory() {
        assert_eq!(parent_directory("book.toml"), ".");
    }

    #[test]
    fn a_file_below_the_root_has_its_own_directory() {
        assert_eq!(parent_directory("crates/harbor/docs/book.toml"), "crates/harbor/docs");
    }
}
