use crate::finding::{Fault, Finding};
use crate::tree::Tree;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

const FILE: &str = "docs/UBIQUITOUS_LANGUAGE.md";

struct Vocabulary<'tree> {
    directory: &'tree str,
    terms: &'tree BTreeMap<String, String>,
    owner: &'static str,
}

fn vocabularies(tree: &Tree) -> Vec<Vocabulary<'_>> {
    let crates = tree.crates.iter().map(|item| Vocabulary {
        directory: &item.directory,
        terms: &item.terms,
        owner: "crate",
    });
    let projects = tree.java_projects.iter().map(|project| Vocabulary {
        directory: &project.directory,
        terms: &project.terms,
        owner: "project",
    });
    crates.chain(projects).collect()
}

fn print(terms: &BTreeMap<String, String>) -> String {
    let mut text = String::from(
        "# The ubiquitous language\n\n| Word | What it means |\n|---|---|\n",
    );
    for (term, definition) in terms {
        let definition = definition.trim().replace('|', "\\|");
        text.push_str(&format!("| {term} | {definition} |\n"));
    }
    text
}

pub fn write(tree: &Tree) -> Result<Vec<Finding>, Fault> {
    for vocabulary in vocabularies(tree).iter().filter(|vocabulary| !vocabulary.terms.is_empty()) {
        let path = format!("{}/{FILE}", vocabulary.directory);
        let book = print(vocabulary.terms);
        if tree.text(&path) != Some(&book) {
            fs::write(tree.root.join(&path), book).map_err(|error| Fault::at(&path)(&error))?;
            println!("[BOOK] {path} now contains {} terms.", vocabulary.terms.len());
        }
    }
    Ok(Vec::new())
}

pub fn judge(tree: &Tree) -> Result<Vec<Finding>, Fault> {
    let mut findings = Vec::new();
    for vocabulary in vocabularies(tree) {
        let path = format!("{}/{FILE}", vocabulary.directory);
        if tree.text(&path) != Some(&print(vocabulary.terms)) {
            let message = format!(
                "is not the book the program prints from the vocabulary.toml of its {}. `cargo run --package gates -- book` prints it.",
                vocabulary.owner
            );
            findings.push(Finding::of("ubiquitous-language", &path, message));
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
