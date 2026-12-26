use crate::rules;
use crate::tree::File;
use ast_grep_core::tree_sitter::{LanguageExt, StrDoc};
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use std::collections::BTreeSet;

pub type Root = AstGrep<StrDoc<SupportLang>>;
pub type Syntax<'tree> = Node<'tree, StrDoc<SupportLang>>;

pub struct Name {
    pub kind: String,
    pub text: String,
    pub position: (usize, usize),
    pub production: bool,
}

pub struct Source {
    pub path: String,
    pub language: SupportLang,
    pub syntax: Root,
    pub production_end: usize,
    pub declarations: Vec<Name>,
    pub uses: Vec<Name>,
}

const TEST_MODULES: [(&str, &str); 2] = [
    ("tests", "#[cfg(test)]"),
    ("fixture", "#[cfg(any(test,feature=\"fixture\"))]"),
];

impl Source {
    pub fn parse(file: &File) -> Option<Self> {
        let File { path, text } = file;
        let shebang = text
            .lines()
            .next()
            .is_some_and(|line| line.starts_with("#!") && line.contains("sh"));
        let language = match path.rsplit_once('.') {
            Some((_, "rs")) => SupportLang::Rust,
            Some((_, "nix")) => SupportLang::Nix,
            Some((_, "py")) => SupportLang::Python,
            Some((_, "sh")) => SupportLang::Bash,
            _ if shebang => SupportLang::Bash,
            _ => return None,
        };
        let syntax = language.ast_grep(text);
        let production_end = production_end(&syntax.root());
        let mut declarations = Vec::new();
        let mut starts = BTreeSet::new();
        for (kind, node) in rules::names(language, &syntax) {
            if starts.insert(node.range().start) {
                declarations.push(name(kind, &node, production_end, 0));
            }
        }
        if language == SupportLang::Nix {
            declarations.extend(shell_names(&syntax));
        }
        let foreign = declarations
            .extract_if(.., |name| name.kind == "implementation")
            .collect::<Vec<_>>();
        let uses = match language {
            SupportLang::Rust => {
                let root = syntax.root();
                let leaves = root.dfs().filter(|node| is_identifier(node));
                let leaves = leaves.filter(|node| !starts.contains(&node.range().start));
                leaves.map(|node| name("use", &node, production_end, 0)).chain(foreign).collect()
            }
            _ => Vec::new(),
        };
        let path = path.clone();
        Some(Self { path, language, syntax, production_end, declarations, uses })
    }
}

fn is_identifier(node: &Syntax<'_>) -> bool {
    matches!(
        &*node.kind(),
        "identifier"
            | "type_identifier"
            | "field_identifier"
            | "shorthand_field_identifier"
            | "metavariable"
    )
}

fn name(kind: &str, node: &Syntax<'_>, production_end: usize, line_offset: usize) -> Name {
    let start = node.start_pos();
    let text = node.text();
    let text = text.trim_start_matches("r#").trim_start_matches('$').to_string();
    let kind = kind.to_string();
    let position = (start.line() + 1 + line_offset, start.column(node) + 1);
    let production = node.range().start < production_end;
    Name { kind, text, position, production }
}

fn production_end(root: &Syntax<'_>) -> usize {
    let items: Vec<_> = root.children().filter(Node::is_named).collect();
    let mut items = items.as_slice();
    let mut end = usize::MAX;
    for (name, attribute) in TEST_MODULES {
        let Some((module, front)) = items.split_last() else {
            break;
        };
        if module.kind() != "mod_item"
            || module.field("name").is_none_or(|node| node.text() != name)
        {
            continue;
        }
        let count = front.iter().rev().take_while(|item| item.kind() == "attribute_item").count();
        let (front, attributes) = front.split_at(front.len() - count);
        let test = attributes.iter().find(|item| item.text().replace(' ', "") == attribute);
        let Some(test) = test else {
            break;
        };
        end = test.range().start;
        items = front;
    }
    end
}

fn shell_names(syntax: &Root) -> Vec<Name> {
    let mut names = Vec::new();
    for string in syntax.root().dfs().filter(|node| node.kind() == "indented_string_expression") {
        let text = string.text();
        let script = text.trim_start_matches("''").trim_end_matches("''").replace("''$", "$");
        let line_offset = string.start_pos().line();
        let shell = SupportLang::Bash.ast_grep(&script);
        for (kind, node) in rules::names(SupportLang::Bash, &shell) {
            names.push(name(kind, &node, usize::MAX, line_offset));
        }
    }
    names
}
