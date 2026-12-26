use crate::finding::{Fault, Finding};
use crate::tree::{File, Tree};
use regex::Regex;
use serde::Deserialize;
use std::path::Path;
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
    for program in &commands.command {
        let selected = select(tree, program);
        if program.directories {
            for file in selected {
                let directory = Path::new(&file.path).parent().unwrap_or(Path::new("."));
                findings.extend(run(tree, program, &[&directory.display().to_string()])?);
            }
        } else if !selected.is_empty() || (program.files.is_none() && program.shebang.is_none()) {
            let paths: Vec<&str> = selected.iter().map(|file| file.path.as_str()).collect();
            findings.extend(run(tree, program, &paths)?);
        }
    }
    Ok(findings)
}

fn run(tree: &Tree, program: &Program, paths: &[&str]) -> Result<Option<Finding>, Fault> {
    let scratch = env::temp_dir().join(format!("gates-{}", process::id()));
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
    print!("{text}");
    let path = if program.directories { paths[0] } else { "." };
    let message = format!("`{}` reports what is printed above.", program.words.join(" "));
    Ok(Some(Finding::of(&program.gate, path, message)))
}
