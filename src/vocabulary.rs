use crate::finding::{Fault, Finding};
use crate::graph::{Crate, JavaProject};
use crate::source::{Name, Source, Syntax};
use crate::tree::Tree;
use include_dir::{Dir, include_dir};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static LANGUAGES: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/languages");
static JAVA_PACKAGES: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    let file = LANGUAGES.get_file("java/packages.toml").expect("the languages of packages of Java");
    toml::from_str(file.contents_utf8().expect("a text")).expect("languages/java/packages.toml")
});
const JAVA_STANDARD_LIBRARY: &str = "java";
const RUST_WORDS: [&str; 2] = ["try", "type"];
const TEST_WORDS: [&str; 5] = ["tests", "fixture", "helper", "factory", "expectation"];

type Words = Vec<String>;

pub fn split_words(text: &str) -> Words {
    let mut words = Vec::new();
    for segment in text.split(|letter: char| !letter.is_alphanumeric()) {
        let letters: Vec<char> = segment.chars().collect();
        let mut word = String::new();
        for (index, letter) in letters.iter().enumerate() {
            let lower_before = word
                .ends_with(|last: char| last.is_ascii_lowercase() || last.is_ascii_digit());
            let lower_after = letters.get(index + 1).is_some_and(char::is_ascii_lowercase);
            if letter.is_ascii_uppercase() && (lower_before || (lower_after && !word.is_empty())) {
                words.push(std::mem::take(&mut word));
            }
            word.push(*letter);
        }
        words.push(word);
    }
    words.retain(|word| !word.is_empty());
    words
}

fn lower_words(text: &str) -> Words {
    split_words(text).iter().map(|word| word.to_lowercase()).collect()
}

fn stems(word: &str) -> Vec<String> {
    let mut stems = vec![word.to_string()];
    if !word.ends_with('s') || word.ends_with("ss") {
        return stems;
    }
    if let Some(stem) = word.strip_suffix("ies") {
        stems.push(format!("{stem}y"));
        return stems;
    }
    let sibilant = word.strip_suffix("es").filter(|stem| stem.ends_with(['s', 'x', 'z', 'h']));
    let singular = word.strip_suffix('s').filter(|stem| !stem.is_empty());
    stems.extend(sibilant.into_iter().chain(singular).map(String::from));
    stems
}

#[derive(Clone, Default)]
struct Language {
    spellings: BTreeSet<Words>,
    names: BTreeSet<Words>,
}

impl Language {
    fn insert_foreign(&mut self, name: &str, tree: &Tree) {
        self.insert_names(&format!("{name}.txt"), name, tree);
    }

    fn insert_java(&mut self, name: &str, tree: &Tree) {
        self.insert_names(&format!("java/{name}.txt"), name, tree);
    }

    fn insert_names(&mut self, path: &str, name: &str, tree: &Tree) {
        if let Some(file) = LANGUAGES.get_file(path) {
            self.names.extend(file.contents_utf8().unwrap_or_default().lines().map(lower_words));
        }
        let own = tree.setting.languages.get(name).into_iter().flatten();
        self.names.extend(own.map(|name| lower_words(name)));
    }

    fn insert_java_imports(&mut self, sources: &[&Source], tree: &Tree) {
        let imports = sources.iter().flat_map(|source| java_imports(source));
        for language in imports.filter_map(|import| import_library(&import)) {
            self.insert_java(language, tree);
        }
    }

    fn java_production(project: &JavaProject, sources: &[&Source], tree: &Tree) -> Self {
        let mut language = Self::default();
        language.insert_java(JAVA_STANDARD_LIBRARY, tree);
        language.spellings.extend(project.terms.keys().map(|term| lower_words(term)));
        language.insert_java_imports(sources, tree);
        language
    }

    fn insert_dependencies(&mut self, item: &Crate, development: bool, tree: &Tree) {
        let direct = item.dependencies.iter().filter(|entry| entry.development == development);
        let mut pending = Vec::new();
        for dependency in direct {
            self.insert_foreign(&dependency.name, tree);
            pending.extend(tree.target_of(dependency));
        }
        let mut closure = BTreeSet::new();
        while let Some(item) = pending.pop() {
            if closure.insert(&item.name) {
                self.spellings.extend(item.terms.keys().map(|term| lower_words(term)));
                let production = item.dependencies.iter().filter(|entry| !entry.development);
                pending.extend(production.filter_map(|entry| tree.target_of(entry)));
            }
        }
    }

    fn production(item: &Crate, tree: &Tree) -> Self {
        let mut language = Self::default();
        language.insert_foreign("rust", tree);
        language.insert_foreign("std", tree);
        language.spellings.extend(RUST_WORDS.map(lower_words));
        language.spellings.extend(item.terms.keys().map(|term| lower_words(term)));
        language.insert_dependencies(item, false, tree);
        language
    }

    fn tests(production: &Self, item: &Crate, tree: &Tree) -> Self {
        let mut language = production.clone();
        language.spellings.extend(TEST_WORDS.map(lower_words));
        language.insert_dependencies(item, true, tree);
        let names = std::mem::take(&mut language.names);
        language.spellings.extend(names);
        language
    }

    fn spelled(&self, words: &[String]) -> Option<BTreeSet<Words>> {
        let count = words.len();
        let mut pieces = Vec::new();
        for start in 0..count {
            for end in start + 1..=count {
                for stem in stems(&words[end - 1]) {
                    let mut piece = words[start..end].to_vec();
                    piece[end - start - 1] = stem;
                    if self.spellings.contains(&piece) {
                        pieces.push((start, end, piece));
                    }
                }
            }
        }
        let (mut front, mut back) = (vec![false; count + 1], vec![false; count + 1]);
        (front[0], back[count]) = (true, true);
        for (start, end, _) in &pieces {
            front[*end] |= front[*start];
        }
        for (start, end, _) in pieces.iter().rev() {
            back[*start] |= back[*end];
        }
        let whole = pieces.into_iter().filter(|(start, end, _)| front[*start] && back[*end]);
        front[count].then(|| whole.map(|(_, _, piece)| piece).collect())
    }

    fn admits(&self, words: &[String], declaration: bool) -> bool {
        self.spelled(words).is_some() || (!declaration && self.names.contains(words))
    }
}

#[derive(Default)]
struct Verdict {
    findings: Vec<Finding>,
    spellings: BTreeSet<Words>,
}

struct Languages<'language> {
    production: &'language Language,
    tests: &'language Language,
    owner: &'static str,
}

impl Verdict {
    fn judge_names(&mut self, source: &Source, languages: &Languages<'_>) {
        let declarations = source.declarations.iter().map(|name| (name, true));
        let names = declarations.chain(source.uses.iter().map(|name| (name, false)));
        for (name, declaration) in names.filter(|(name, _)| !exempt(name)) {
            let words = lower_words(&name.text);
            let valid = name.text.is_ascii()
                && words.iter().all(|word| word.starts_with(char::is_alphabetic));
            let admitted = match name.production {
                true => languages.production.admits(&words, declaration),
                false => languages.tests.admits(&words, declaration),
            };
            if !valid || !admitted {
                let message = format!(
                    "`{}` is not made of words of this {}'s vocabulary.",
                    name.text, languages.owner
                );
                self.findings.push(Finding::at("language", &source.path, name.position, message));
            }
            if name.production {
                self.spellings.extend(languages.production.spelled(&words).into_iter().flatten());
            }
        }
    }
}

fn judge_crate(item: &Crate, tree: &Tree) -> Verdict {
    let production = Language::production(item, tree);
    let tests = Language::tests(&production, item, tree);
    let languages = Languages { production: &production, tests: &tests, owner: "crate" };
    let spellings = production.spelled(&lower_words(&item.name)).unwrap_or_default();
    let mut verdict = Verdict { findings: Vec::new(), spellings };
    for source in tree.sources_of(item) {
        verdict.judge_names(source, &languages);
        verdict.findings.extend(judge_verbs(item, source));
    }
    verdict
}

fn judge_java_project(project: &JavaProject, tree: &Tree) -> Verdict {
    let sources: Vec<&Source> = tree.java_sources(project).collect();
    let production = Language::java_production(project, &sources, tree);
    let languages = Languages { production: &production, tests: &production, owner: "project" };
    let mut verdict = Verdict::default();
    for source in sources {
        verdict.judge_names(source, &languages);
    }
    verdict
}

fn judge_terms(
    path: &str,
    terms: &BTreeMap<String, String>,
    spellings: &BTreeSet<Words>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (term, definition) in terms {
        if definition.trim().is_empty() {
            findings.push(Finding::of(
                "language",
                path,
                format!("the term `{term}` has no definition."),
            ));
        }
        if !spellings.contains(&lower_words(term)) {
            let message = format!(
                "defines the term `{term}`, but no package name and no identifier in production code uses it."
            );
            findings.push(Finding::of("unused-term", path, message));
        }
    }
    findings
}

pub fn judge(tree: &Tree) -> Result<Vec<Finding>, Fault> {
    let crates = tree.crates.par_iter().map(|item| judge_crate(item, tree));
    let projects = tree.java_projects.par_iter().map(|project| judge_java_project(project, tree));
    let verdicts: Vec<Verdict> = crates.chain(projects).collect();
    let mut findings = Vec::new();
    let mut spellings = BTreeSet::new();
    for verdict in verdicts {
        findings.extend(verdict.findings);
        spellings.extend(verdict.spellings);
    }
    for item in &tree.crates {
        findings.extend(judge_terms(&item.vocabulary_path(), &item.terms, &spellings));
    }
    for project in &tree.java_projects {
        findings.extend(judge_terms(&project.vocabulary_path(), &project.terms, &spellings));
    }
    Ok(findings)
}

fn java_imports(source: &Source) -> Vec<String> {
    let root = source.syntax.root();
    let imports = root.dfs().filter(|node| node.kind() == "import_declaration");
    let paths = imports.filter_map(|node| {
        node.children().find(|child| matches!(&*child.kind(), "scoped_identifier" | "identifier"))
    });
    paths.map(|path| path.text().to_string()).collect()
}

fn import_library(import: &str) -> Option<&'static str> {
    let packages = JAVA_PACKAGES.iter().filter(|(package, _)| {
        import.strip_prefix(package.as_str()).is_some_and(|suffix| suffix.starts_with('.'))
    });
    let package = packages.max_by_key(|(package, _)| package.len());
    package.map(|(_, language)| language.as_str())
}

fn exempt(name: &Name) -> bool {
    matches!(name.kind.as_str(), "test" | "program" | "constructor")
}

fn judge_verbs(item: &Crate, source: &Source) -> Vec<Finding> {
    let mut nouns = BTreeMap::new();
    let mut phrases = Vec::new();
    for (term, definition) in &item.terms {
        let words = lower_words(term);
        match (definition.starts_with("To "), words.as_slice()) {
            (true, [_, _, ..]) => phrases.push(words),
            (false, [noun]) => drop(nouns.insert(noun.clone(), definition)),
            _ => {}
        }
    }
    let root = source.syntax.root();
    let functions = root.dfs().filter(|node| node.kind() == "function_item");
    let functions = functions.filter(|node| node.range().start < source.production_end);
    let functions = functions.filter(|node| {
        !node.text().split("fn ").next().is_some_and(|front| front.contains("async"))
    });
    let functions = functions.filter(|node| !is_component(node));
    let mut findings = Vec::new();
    for function in functions {
        let (Some(name), Some(body)) = (function.field("name"), function.field("body")) else {
            continue;
        };
        let words = lower_words(&name.text());
        let words = words.strip_prefix(&[String::from("try")]).unwrap_or(&words);
        let boolean = function.field("return_type").is_some_and(|kind| kind.text() == "bool");
        let Some(head) = words.first().filter(|_| !boolean && !is_getter(&body.text())) else {
            continue;
        };
        if phrases.iter().any(|phrase| words.starts_with(phrase)) {
            continue;
        }
        if let Some((noun, definition)) = stems(head)
            .iter()
            .find_map(|stem| nouns.get_key_value(stem))
        {
            let start = name.start_pos();
            let position = (start.line() + 1, start.column(&name) + 1);
            let message = format!(
                "`fn {}` is named for the thing `{noun}` ({definition}), but it is not a getter, whose body is one line or a `match self` whose arms are values. Put the verb in front of the thing, such as `parse_`, `resolve_` or `compose_`.",
                name.text()
            );
            findings.push(Finding::at("verb", &source.path, position, message));
        }
    }
    findings
}

fn is_component(function: &Syntax<'_>) -> bool {
    let attributes = function.prev_all().take_while(|item| item.kind() == "attribute_item");
    attributes.into_iter().any(|item| item.text() == "#[component]")
}

fn is_getter(body: &str) -> bool {
    let body = body.trim_start_matches('{').trim_end_matches('}');
    let lines: Vec<&str> = body.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    match lines.as_slice() {
        [] => false,
        [_] => true,
        ["match self {", arms @ ..] => arms.iter().all(|line| line.contains("=>") || *line == "}"),
        _ => false,
    }
}
