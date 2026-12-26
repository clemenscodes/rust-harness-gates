use crate::finding::Finding;
use crate::rules::END_TO_END_SETTING;
use crate::source::Source;
use crate::tree::Tree;
use std::collections::{BTreeMap, BTreeSet};

struct Export {
    child: String,
    item: String,
    position: (usize, usize),
}

fn exports(source: &Source) -> Vec<Export> {
    let mut exports = Vec::new();
    for node in source.syntax.root().children().filter(|node| node.kind() == "use_declaration") {
        let public = node.children().any(|child| child.kind() == "visibility_modifier");
        let argument = node.field("argument").map(|argument| argument.text().to_string());
        let Some((child, items)) = argument
            .as_deref()
            .and_then(|text| text.split_once("::"))
            .filter(|_| public)
        else {
            continue;
        };
        let start = node.start_pos();
        for item in items.trim_matches(['{', '}']).split(',') {
            let item = item.trim().split(" as ").next().unwrap_or_default().to_string();
            let position = (start.line() + 1, start.column(&node) + 1);
            exports.push(Export { child: child.to_string(), item, position });
        }
    }
    exports.retain(|export| !export.item.is_empty());
    exports
}

pub fn judge(tree: &Tree) -> Vec<Finding> {
    let mut findings = Vec::new();
    let sources = tree.sources.iter().filter(|source| source.path.ends_with(".rs"));
    let exports: BTreeMap<&str, Vec<Export>> = sources
        .map(|source| (source.path.as_str(), exports(source)))
        .collect();
    for (path, entries) in exports.iter().filter(|(path, _)| !path.ends_with("/lib.rs")) {
        let directory = path.rsplit_once('/').map_or("", |(directory, _)| directory);
        for Export { child, item, position } in entries {
            let module = format!("{directory}/{child}/mod.rs");
            let inner: BTreeSet<_> = exports
                .get(module.as_str())
                .into_iter()
                .flatten()
                .map(|export| &export.item)
                .collect();
            if inner.contains(item) {
                let message = format!(
                    "publishes `{item}`, which {module} already published. Nothing publishes twice."
                );
                findings.push(Finding::at("interface", path, *position, message));
            }
        }
    }
    let suites = tree.text(END_TO_END_SETTING).unwrap_or_default();
    for item in &tree.crates {
        let tests = format!("{}/tests/", item.directory);
        let files = tree
            .files
            .iter()
            .filter_map(|file| Some((file, file.path.strip_prefix(&tests)?)));
        let admitted = |path: &str| {
            path.split_once('/').is_some_and(|(suite, _)| {
                suite == "assets" || suites.contains(&format!("binary(~{suite})"))
            })
        };
        for (file, _) in files.filter(|(_, path)| !admitted(path)) {
            findings.push(Finding::of("test", &file.path, "a test lives inline in the source it proves, and the directory `tests` contains only `tests/assets` and the suites a profile of .config/nextest.toml selects by `binary(~<suite>)`.".into()));
        }
    }
    findings
}
