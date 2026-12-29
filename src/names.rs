use crate::finding::{Fault, Finding};
use crate::setting::PATH;
use crate::source::Name;
use crate::tree::Tree;
use crate::vocabulary::split_words;
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize)]
struct Words {
    texts: String,
    #[serde(deserialize_with = "serde_pattern::deserialize")]
    foreign_texts: Option<Regex>,
    nouns: String,
    term_nouns: String,
    rule: Vec<Rule>,
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Position {
    #[default]
    Any,
    First,
    Last,
    Alone,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Exception {
    Nouns,
    TermNouns,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    #[serde(default = "word_gate")]
    gate: String,
    #[serde(default)]
    kinds: Vec<String>,
    #[serde(default)]
    position: Position,
    #[serde(default)]
    words: String,
    #[serde(default)]
    test_words: String,
    #[serde(default, deserialize_with = "serde_pattern::deserialize")]
    pattern: Option<Regex>,
    except: Option<Exception>,
    #[serde(default)]
    production: bool,
    #[serde(default, deserialize_with = "serde_pattern::deserialize")]
    admitted_paths: Option<Regex>,
    message: String,
}

mod serde_pattern {
    use super::Regex;
    use serde::{Deserialize, Deserializer, de::Error};

    pub fn deserialize<'text, D: Deserializer<'text>>(input: D) -> Result<Option<Regex>, D::Error> {
        let text = String::deserialize(input)?;
        Regex::new(&text).map(Some).map_err(D::Error::custom)
    }
}

static WORDS: LazyLock<Words> = LazyLock::new(|| {
    toml::from_str(include_str!("../words.toml")).expect("words.toml")
});

fn word_gate() -> String {
    String::from("word")
}

fn lists(words: &str, word: &str) -> bool {
    words.split_whitespace().any(|listed| listed == word)
}

impl Rule {
    fn refuses(&self, path: &str, name: &Name, words: &[String], nouns: &[String]) -> bool {
        let kind = if name.kind == "test" { "function" } else { &name.kind };
        let judged = match self.kinds.as_slice() {
            [] => !matches!(kind, "term" | "program" | "constructor"),
            kinds => kinds.iter().any(|judged| judged == kind),
        };
        if !judged {
            return false;
        }
        if self.production && !name.production {
            return false;
        }
        if self.admitted_paths.as_ref().is_some_and(|paths| paths.is_match(path)) {
            return false;
        }
        let snake = words.join("_");
        let first = words.iter().find(|word| *word != "try" || words.len() == 1);
        let candidates: Vec<&str> = match self.position {
            Position::Any if self.pattern.is_some() => vec![&snake],
            Position::Any => words.iter().map(String::as_str).collect(),
            Position::First => first.into_iter().map(String::as_str).collect(),
            Position::Last => words.last().into_iter().map(String::as_str).collect(),
            Position::Alone => vec![&snake],
        };
        candidates.into_iter().any(|word| {
            let exempt = self.except.is_some_and(|exception| {
                let listed = match exception {
                    Exception::Nouns => &WORDS.nouns,
                    Exception::TermNouns => &WORDS.term_nouns,
                };
                lists(listed, word) || nouns.iter().any(|noun| noun.eq_ignore_ascii_case(word))
            });
            let matches = self.pattern.as_ref().is_some_and(|pattern| pattern.is_match(word));
            let exempt = exempt || (name.kind == "test" && lists(&self.test_words, word));
            !exempt && (matches || lists(&self.words, word))
        })
    }
}

pub fn text_words(text: &str, own: &[String]) -> impl Iterator<Item = (usize, String)> {
    text.lines().enumerate().flat_map(move |(index, line)| {
        let words = split_words(line).into_iter().map(|word| word.to_lowercase());
        let refused = words.filter(|word| lists(&WORDS.texts, word) || own.contains(word));
        refused.map(move |word| (index + 1, word))
    })
}

fn without_foreign_names(text: &str, names: &[&str]) -> String {
    let edge = |symbol: Option<char>| match symbol {
        Some(symbol) if symbol.is_alphanumeric() || symbol == '_' => r"\b",
        _ => "",
    };
    names.iter().fold(text.to_string(), |text, name| {
        let start = edge(name.chars().next());
        let end = edge(name.chars().last());
        let pattern = format!("{start}{}{end}", regex::escape(name));
        Regex::new(&pattern).expect("a pattern").replace_all(&text, " ").into_owned()
    })
}

fn judge_name(path: &str, name: &Name, nouns: &[String]) -> Option<Finding> {
    let words: Vec<String> = split_words(&name.text)
        .iter()
        .map(|word| word.to_lowercase())
        .collect();
    let rule = WORDS.rule.iter().find(|rule| rule.refuses(path, name, &words, nouns))?;
    let message = format!("`{}` {}", name.text, rule.message);
    Some(Finding::at(&rule.gate, path, name.position, message))
}

pub fn judge(tree: &Tree) -> Result<Vec<Finding>, Fault> {
    let nouns = &tree.setting.nouns;
    let foreign = |path: &str| {
        WORDS.foreign_texts.as_ref().is_some_and(|paths| paths.is_match(path))
    };
    let texts = tree.files.par_iter().filter(|file| !foreign(&file.path)).flat_map_iter(|file| {
        let own = if file.path == PATH { &[][..] } else { &tree.setting.texts };
        let text = without_foreign_names(&file.text, &tree.setting.foreign_names_of(&file.path));
        let refused = text_words(&text, own).map(|(line, word)| {
            let message = format!(
                "`{word}` is wrong in every technical text. State what the thing is and what it does."
            );
            Finding::at("word", &file.path, (line, 1), message)
        });
        refused.collect::<Vec<_>>()
    });
    let mut findings: Vec<Finding> = texts.collect();
    findings.par_extend(tree.sources.par_iter().flat_map_iter(|source| {
        let names = source.declarations.iter();
        names.filter_map(|name| judge_name(&source.path, name, nouns))
    }));
    for item in &tree.crates {
        let manifest = format!("{}/Cargo.toml", item.directory);
        let package = Name {
            kind: "module".into(),
            text: item.name.clone(),
            position: (1, 1),
            production: true,
        };
        findings.extend(judge_name(&manifest, &package, nouns));
        findings.extend(judge_terms(&item.vocabulary_path(), item.terms.keys(), nouns));
    }
    for project in &tree.java_projects {
        findings.extend(judge_terms(&project.vocabulary_path(), project.terms.keys(), nouns));
    }
    Ok(findings)
}

fn judge_terms<'term>(
    path: &str,
    terms: impl Iterator<Item = &'term String>,
    nouns: &[String],
) -> Vec<Finding> {
    let names = terms.map(|term| Name {
        kind: "term".into(),
        text: term.clone(),
        position: (1, 1),
        production: true,
    });
    names.filter_map(|term| judge_name(path, &term, nouns)).collect()
}
