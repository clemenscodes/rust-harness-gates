use crate::finding::Finding;
use crate::source::Syntax;
use crate::tree::Tree;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

type Group = (String, String);

const FOREIGN: [&str; 4] = ["docs", "nix", "assets", "tests"];

pub fn judge(tree: &Tree) -> Vec<Finding> {
    let mut groups: BTreeMap<Group, BTreeSet<String>> = BTreeMap::new();
    let mut insert = |parent: &str, name: &str| {
        let word = name.split('_').next().unwrap_or_default().to_string();
        groups.entry((parent.to_string(), word)).or_default().insert(name.to_string());
    };
    for file in tree.files.iter().filter(|file| file.path.starts_with("crates/")) {
        let owner = tree.crate_of(&file.path).map_or("", |item| item.directory.as_str());
        for directory in Path::new(&file.path).ancestors().skip(1) {
            let below = directory
                .strip_prefix(owner)
                .ok()
                .and_then(|path| path.iter().next()?.to_str());
            let excluded = !owner.is_empty()
                && below.is_some_and(|name| {
                    name == "src" && directory.ends_with("src") || FOREIGN.contains(&name)
                });
            let names = directory.parent().zip(directory.file_name());
            if let Some((parent, name)) = names
                .filter(|(parent, _)| !excluded && !["", "crates"].map(Path::new).contains(parent))
            {
                insert(&parent.display().to_string(), &name.to_string_lossy());
            }
        }
    }
    for source in tree.sources.iter().filter(|source| source.path.contains("/src/")) {
        let root = source.syntax.root();
        for list in root
            .dfs()
            .filter(|node| matches!(&*node.kind(), "source_file" | "declaration_list"))
        {
            let modules: Vec<Syntax<'_>> = list
                .children()
                .filter(|node| node.kind() == "mod_item")
                .collect();
            if modules.iter().any(|module| module.field("body").is_some()) {
                let scope = format!("{}:{}", source.path, list.start_pos().line() + 1);
                for name in modules.iter().filter_map(|module| module.field("name")) {
                    insert(&scope, &name.text());
                }
            }
        }
    }
    let pairs = groups.into_iter().filter(|(_, names)| names.len() > 1);
    let findings = pairs.map(|((parent, word), names)| {
        let names = names.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ");
        let message = format!(
            "{names} share the word `{word}` and miss the parent it names; make them `{word}/...`."
        );
        Finding::of("sibling", &parent, message)
    });
    findings.collect()
}
