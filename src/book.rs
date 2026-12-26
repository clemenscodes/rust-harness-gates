use crate::finding::{Fault, Finding};
use crate::graph::Crate;
use crate::tree::Tree;
use std::collections::BTreeSet;
use std::fs;

const FILE: &str = "docs/UBIQUITOUS_LANGUAGE.md";

fn print(item: &Crate) -> String {
    let mut text = String::from(
        "# The ubiquitous language\n\n| Word | What it means |\n|---|---|\n",
    );
    for (term, definition) in &item.terms {
        let definition = definition.trim().replace('|', "\\|");
        text.push_str(&format!("| {term} | {definition} |\n"));
    }
    text
}

pub fn write(tree: &Tree) -> Result<Vec<Finding>, Fault> {
    for item in tree.crates.iter().filter(|item| !item.terms.is_empty()) {
        let path = format!("{}/{FILE}", item.directory);
        if tree.text(&path) != Some(&print(item)) {
            fs::write(tree.root.join(&path), print(item))
                .map_err(|error| Fault::at(&path)(&error))?;
            println!("[BOOK] {path} now contains {} terms.", item.terms.len());
        }
    }
    Ok(Vec::new())
}

pub fn judge(tree: &Tree) -> Result<Vec<Finding>, Fault> {
    let mut findings = Vec::new();
    for item in &tree.crates {
        let path = format!("{}/{FILE}", item.directory);
        if tree.text(&path) != Some(&print(item)) {
            let message = "is not the book the program prints from the vocabulary.toml of its crate. `cargo run --package gates -- book` prints it.";
            findings.push(Finding::of("ubiquitous-language", &path, message.into()));
        }
    }
    for manifest in tree.files.iter().filter(|file| file.path.ends_with("book.toml")) {
        findings.extend(judge_summary(tree, &manifest.path, &manifest.text)?);
    }
    Ok(findings)
}

fn judge_summary(tree: &Tree, path: &str, text: &str) -> Result<Vec<Finding>, Fault> {
    let manifest: toml::Table = toml::from_str(text).map_err(|error| Fault::at(path)(&error))?;
    let pages = manifest.get("book").and_then(|book| book.get("src")?.as_str()).unwrap_or("src");
    let directory = format!("{}{pages}/", path.trim_end_matches("book.toml"));
    let summary = format!("{directory}SUMMARY.md");
    let Some(text) = tree.text(&summary) else {
        return Ok(vec![Finding::of("book", &summary, "the book has no summary.".into())]);
    };
    let mut findings = Vec::new();
    let mut named = BTreeSet::new();
    for link in text.split("](").skip(1).filter_map(|rest| rest.split(')').next()) {
        let page = link.trim_start_matches("./");
        if !named.insert(page) {
            findings.push(Finding::of("book", &summary, format!("names the page `{page}` twice.")));
        }
    }
    let pages = tree.files.iter().filter_map(|file| file.path.strip_prefix(&directory));
    let pages: BTreeSet<&str> = pages
        .filter(|page| page.ends_with(".md") && *page != "SUMMARY.md")
        .collect();
    for page in named.symmetric_difference(&pages) {
        let state = if named.contains(page) {
            "names a page that does not exist"
        } else {
            "leaves out the page"
        };
        findings.push(Finding::of("book", &summary, format!("{state}: `{page}`.")));
    }
    Ok(findings)
}
