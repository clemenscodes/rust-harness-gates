use crate::finding::{Fault, Finding};
use crate::tree::Tree;
use regex::Regex;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;

const VARIABLE: &str = "FLAKE_OUTPUTS";
const DOCUMENT: &str = "docs/OUTPUTS.md";
const CRATE_TASKS: &str = ".moon/tasks/crate.yml";

#[derive(Deserialize)]
struct Tasks {
    tasks: BTreeMap<String, Task>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Task {
    command: String,
    inputs: Vec<String>,
    deps: Vec<serde_json::Value>,
}

pub fn judge(tree: &Tree) -> Result<Vec<Finding>, Fault> {
    let mut findings = judge_tasks(tree)?;
    let Some(path) = env::var_os(VARIABLE) else {
        return Ok(findings);
    };
    let text = fs::read_to_string(&path).map_err(|error| Fault::at(VARIABLE)(&error))?;
    let outputs: BTreeSet<&str> = text.lines().collect();
    let row = Regex::new(r"(?m)^\| `([^`]+)` \| ([a-z]+)").expect("a pattern");
    let document = tree.text(DOCUMENT).unwrap_or_default();
    let rows = row.captures_iter(document).map(|row| format!("{} {}", &row[1], &row[2]));
    let recorded = expand(tree, rows, "<crate>");
    let checks: BTreeSet<&str> = outputs
        .iter()
        .filter_map(|output| output.strip_suffix(" check"))
        .collect();
    let tasks = built_checks(tree);
    let pairs = [
        ("outputs", DOCUMENT, &recorded, outputs, "an output of the flake"),
        ("pipeline", CRATE_TASKS, &tasks, checks, "a check of the flake"),
    ];
    for (gate, path, named, present, noun) in pairs {
        let named: BTreeSet<&str> = named.iter().map(String::as_str).collect();
        for name in named.symmetric_difference(&present) {
            let state = if named.contains(name) {
                "is named here and is not"
            } else {
                "is missing here and is"
            };
            findings.push(Finding::of(gate, path, format!("`{name}` {state} {noun}.")));
        }
    }
    Ok(findings)
}

fn expand(tree: &Tree, names: impl Iterator<Item = String>, placeholder: &str) -> BTreeSet<String> {
    let expansion = names.flat_map(|name| match name.contains(placeholder) {
        true => tree.crates.iter().map(|item| name.replace(placeholder, &item.name)).collect(),
        false => vec![name],
    });
    expansion.collect()
}

fn built_checks(tree: &Tree) -> BTreeSet<String> {
    let check = Regex::new(r"checks\.x86_64-linux\.([$a-zA-Z0-9_-]+)").expect("a pattern");
    let select = |text: &str| -> Vec<String> {
        check.captures_iter(text).map(|check| check[1].to_string()).collect()
    };
    let shared = [CRATE_TASKS, "moon.yml"].map(|path| select(tree.text(path).unwrap_or_default()));
    let mut checks = expand(tree, shared.into_iter().flatten(), "$project");
    for item in &tree.crates {
        let text = tree.text(&format!("{}/moon.yml", item.directory)).unwrap_or_default();
        checks.extend(select(text).iter().map(|name| name.replace("$project", &item.name)));
    }
    checks
}

fn judge_tasks(tree: &Tree) -> Result<Vec<Finding>, Fault> {
    let Some(text) = tree.text("moon.yml") else {
        return Ok(Vec::new());
    };
    let Tasks { tasks } = ast_grep_config::from_str(text)
        .map_err(|error| Fault::at("moon.yml")(&error))?;
    let gated = tasks.get("ci").map_or(&[][..], |task| &task.deps);
    let mut findings = Vec::new();
    for (name, task) in tasks.iter().filter(|(_, task)| task.command.contains(".#checks.")) {
        if !gated.iter().any(|dependency| dependency.as_str() == Some(name)) {
            findings.push(Finding::of(
                "pipeline",
                "moon.yml",
                format!("the task `{name}` is not in `ci`, so `ci` never reaches it."),
            ));
        }
        let entry = |path: &str| {
            path.trim_start_matches('/').split(['/', '*']).next().map(String::from)
        };
        let inputs: BTreeSet<_> = task.inputs.iter().filter_map(|path| entry(path)).collect();
        let entries: BTreeSet<_> = tree.files.iter().filter_map(|file| entry(&file.path)).collect();
        for entry in entries.difference(&inputs).filter(|entry| *entry != "crates") {
            findings.push(Finding::of("pipeline", "moon.yml", format!("the gates read `{entry}` and the task `{name}` does not list it, so moon answers from a cache that never saw the change.")));
        }
    }
    Ok(findings)
}
