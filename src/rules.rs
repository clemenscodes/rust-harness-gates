use crate::finding::Finding;
use crate::source::{Root, Source, Syntax};
use crate::tree::Tree;
use ast_grep_config::{
    DeserializeEnv, GlobalRules, RuleCollection, RuleConfig, SerializableGlobalRule, from_multiple,
    from_yaml_string,
};
use ast_grep_core::matcher::MatcherExt;
use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{Matcher, NodeMatch};
use ast_grep_language::SupportLang;
use include_dir::{Dir, include_dir};
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

pub const END_TO_END_SETTING: &str = ".config/nextest.toml";

static FILES: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/rules");
static NAMES: LazyLock<RuleCollection<SupportLang>> = LazyLock::new(|| read(&["names"]));
static RULES: LazyLock<RuleCollection<SupportLang>> = LazyLock::new(|| {
    let gates: Vec<&str> = gates().filter(|gate| *gate != "names").collect();
    read(&gates)
});

#[derive(Default, Deserialize)]
#[serde(default)]
struct Scope {
    tests: bool,
    unit: bool,
    text: Option<String>,
}

#[derive(Deserialize)]
struct Header {
    id: String,
    #[serde(default)]
    metadata: Scope,
}

static TEXTS: LazyLock<HashMap<&str, Regex>> = LazyLock::new(|| {
    let texts = SCOPES.iter().filter_map(|header| {
        let text = header.metadata.text.as_ref()?;
        Some((header.id.as_str(), Regex::new(text).expect("the text of a rule")))
    });
    texts.collect()
});

static SCOPES: LazyLock<Vec<Header>> = LazyLock::new(|| {
    let texts = gates().map(text);
    texts.flat_map(|text| from_multiple::<Header>(text).expect("a header of a rule")).collect()
});

fn text(gate: &str) -> &'static str {
    let file = FILES.get_file(format!("{gate}.yml")).expect("a file of rules");
    file.contents_utf8().expect("a text")
}

fn gates() -> impl Iterator<Item = &'static str> {
    let stems = FILES.files().filter_map(|file| file.path().file_stem()?.to_str());
    stems.filter(|stem| !stem.ends_with("-utilities"))
}

fn read(gates: &[&str]) -> RuleCollection<SupportLang> {
    let utilities = from_multiple::<SerializableGlobalRule<SupportLang>>(text("error-utilities"))
        .expect("the utilities of the rules");
    let globals: GlobalRules = DeserializeEnv::parse_global_utils(utilities)
        .expect("the utilities");
    let mut rules = Vec::new();
    for gate in gates {
        let parsed = from_yaml_string(text(gate), &globals);
        rules.extend(parsed.unwrap_or_else(|error| panic!("rules/{gate}.yml: {error:?}")));
    }
    RuleCollection::try_new(rules).expect("the globs of the rules")
}

type Found<'tree> = NodeMatch<'tree, StrDoc<SupportLang>>;

fn matches<'tree>(
    rules: &[&RuleConfig<SupportLang>],
    syntax: &'tree Root,
) -> Vec<Vec<Found<'tree>>> {
    let mut every_kind = Vec::new();
    let mut kinds: HashMap<usize, Vec<usize>> = HashMap::new();
    for (position, rule) in rules.iter().enumerate() {
        match rule.matcher.potential_kinds() {
            Some(potential) => {
                potential.iter().for_each(|kind| kinds.entry(kind).or_default().push(position));
            }
            None => every_kind.push(position),
        }
    }
    let mut found: Vec<Vec<Found<'tree>>> = rules.iter().map(|_| Vec::new()).collect();
    for node in syntax.root().dfs() {
        let named = kinds.get(&usize::from(node.kind_id())).into_iter().flatten();
        for position in named.chain(&every_kind) {
            found[*position].extend(rules[*position].matcher.match_node(node.clone()));
        }
    }
    found
}

pub fn names<'tree>(
    language: SupportLang,
    syntax: &'tree Root,
) -> Vec<(&'static str, Syntax<'tree>)> {
    let rules = NAMES.get_rule_from_lang(Path::new(""), language);
    let mut names = Vec::new();
    for (rule, found) in rules.iter().zip(matches(&rules, syntax)) {
        let nodes = found.iter().map(|found| found.get_node().clone());
        names.extend(nodes.map(|node| (rule.message.as_str(), node)));
    }
    names
}

pub fn is_end_to_end(setting: &str, package: &str) -> bool {
    setting.contains(&format!("package(={package})"))
}

pub fn judge(tree: &Tree) -> Vec<Finding> {
    tree.sources.par_iter().flat_map_iter(|source| judge_source(tree, source)).collect()
}

fn judge_source(tree: &Tree, source: &Source) -> Vec<Finding> {
    let end_to_end = tree.text(END_TO_END_SETTING).unwrap_or_default();
    let owner = tree.crate_of(&source.path);
    let unit = owner.is_none_or(|item| !is_end_to_end(end_to_end, &item.name));
    let mut findings = Vec::new();
    let entry = owner.and_then(|item| Some(format!("{}/src/{}", item.directory, item.entry?)));
    let path = match entry.is_some_and(|entry| entry == source.path) {
        true => Path::new(&source.path).with_file_name("main.rs"),
        false => Path::new(&source.path).to_path_buf(),
    };
    let mut rules = RULES.get_rule_from_lang(&path, source.language);
    let text = source.syntax.source();
    rules.retain(|rule| TEXTS.get(rule.id.as_str()).is_none_or(|needed| needed.is_match(text)));
    for (rule, found) in rules.iter().zip(matches(&rules, &source.syntax)) {
        let header = SCOPES.iter().find(|header| header.id == rule.id).expect("a header");
        if header.metadata.unit && !unit {
            continue;
        }
        let gate = gates().filter(|gate| rule.id.starts_with(gate)).max_by_key(|gate| gate.len());
        let gate = gate.expect("the id of a rule begins with its gate");
        for found in found {
            if header.metadata.tests || found.range().start < source.production_end {
                let start = found.start_pos();
                let position = (start.line() + 1, start.column(&found) + 1);
                let message = rule.get_message(&found);
                findings.push(Finding::at(gate, &source.path, position, message));
            }
        }
    }
    findings
}
