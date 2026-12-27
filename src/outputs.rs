use crate::finding::{Fault, Finding};
use crate::rules::{END_TO_END_SETTING, is_end_to_end};
use crate::tree::Tree;
use regex::Regex;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;

const VARIABLE: &str = "FLAKE_OUTPUTS";
const DOCUMENT: &str = "docs/OUTPUTS.md";
const CRATE_TASKS: &str = ".moon/tasks/crate.yml";
const TEST_TASK: &str = "cargo/crate";

#[derive(Deserialize)]
struct Tasks {
    tasks: BTreeMap<String, Task>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Project {
    workspace: ProjectWorkspace,
    tasks: serde_json::Value,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ProjectWorkspace {
    inherited_tasks: InheritedTasks,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct InheritedTasks {
    exclude: Vec<String>,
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
    findings.extend(judge_end_to_end_crates(tree)?);
    let Some(path) = env::var_os(VARIABLE) else {
        return Ok(findings);
    };
    let text = fs::read_to_string(&path).map_err(|error| Fault::at(VARIABLE)(&error))?;
    let outputs: BTreeSet<&str> = text.lines().collect();
    let row = Regex::new(r"(?m)^\| `([^`]+)` \| ([a-z]+)").expect("a pattern");
    let document = tree.text(DOCUMENT).unwrap_or_default();
    let rows = row.captures_iter(document).map(|row| format!("{} {}", &row[1], &row[2]));
    let (tasks, excluded) = checks_of_tasks(tree)?;
    let mut recorded = expand(tree, rows, "<crate>");
    recorded.retain(|row| row.strip_suffix(" check").is_none_or(|name| !excluded.contains(name)));
    let checks: BTreeSet<&str> = outputs
        .iter()
        .filter_map(|output| output.strip_suffix(" check"))
        .collect();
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

type Names = BTreeSet<String>;

impl Project {
    fn read(tree: &Tree, path: &str) -> Result<Self, Fault> {
        let text = tree.text(path).unwrap_or("{}");
        ast_grep_config::from_str(text).map_err(|error| Fault::at(path)(&error))
    }

    fn runs_end_to_end_tests(&self) -> bool {
        let command = match &self.tasks[TEST_TASK]["command"] {
            serde_json::Value::Null => return false,
            serde_json::Value::String(command) => command.clone(),
            command => command.to_string(),
        };
        !command.contains("nextest") || command.contains("--ignore-default-filter")
    }
}

fn judge_end_to_end_crates(tree: &Tree) -> Result<Vec<Finding>, Fault> {
    let shared = tree.text(CRATE_TASKS).unwrap_or_default();
    if !shared.contains(&format!("{TEST_TASK}:")) {
        return Ok(Vec::new());
    }
    let setting = tree.text(END_TO_END_SETTING).unwrap_or_default();
    let mut findings = Vec::new();
    for item in tree.crates.iter().filter(|item| is_end_to_end(setting, &item.name)) {
        let path = format!("{}/moon.yml", item.directory);
        let project = Project::read(tree, &path)?;
        let excluded = &project.workspace.inherited_tasks.exclude;
        if !excluded.iter().any(|task| task == TEST_TASK) && !project.runs_end_to_end_tests() {
            findings.push(Finding::of("pipeline", &path, format!("the default filter of {END_TO_END_SETTING} leaves this crate out, so its task `{TEST_TASK}` passes and runs no test. Name the command of the task here, such as `cargo test --release --locked --tests --package $project`.")));
        }
    }
    Ok(findings)
}

fn checks_of_tasks(tree: &Tree) -> Result<(Names, Names), Fault> {
    let check = Regex::new(r"checks\.x86_64-linux\.([$a-zA-Z0-9_-]+)").expect("a pattern");
    let select = |text: &str| -> Vec<String> {
        check.captures_iter(text).map(|check| check[1].to_string()).collect()
    };
    let shared = tree.text(CRATE_TASKS).unwrap_or("tasks: {}");
    let Tasks { tasks: shared } = ast_grep_config::from_str(shared)
        .map_err(|error| Fault::at(CRATE_TASKS)(&error))?;
    let mut checks: BTreeSet<String> = select(tree.text("moon.yml").unwrap_or_default())
        .into_iter()
        .collect();
    let mut left_out = Names::new();
    for item in &tree.crates {
        let path = format!("{}/moon.yml", item.directory);
        let text = tree.text(&path).unwrap_or("{}");
        let excluded = Project::read(tree, &path)?.workspace.inherited_tasks.exclude;
        for (name, task) in &shared {
            let names = select(&task.command).into_iter();
            let names = names.map(|check| check.replace("$project", &item.name));
            if excluded.contains(name) { &mut left_out } else { &mut checks }.extend(names);
        }
        let own = select(text).into_iter();
        checks.extend(own.map(|check| check.replace("$project", &item.name)));
    }
    Ok((checks, left_out))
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
