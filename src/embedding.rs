use crate::finding::Finding;
use crate::source::{Source, Syntax};
use crate::tree::Tree;
use regex::Regex;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

const MACROS: [&str; 4] = ["include", "include_bytes", "include_dir", "include_str"];
const MANIFESTS: [&str; 2] = ["Cargo.toml", "Cargo.lock"];

static FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^\(\s*"([^"$]+)"\s*,?\s*\)$"#));
static CRATE_FILE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r#"^\(\s*(?:"\$CARGO_MANIFEST_DIR|"#,
        r#"concat!\(\s*env!\(\s*"CARGO_MANIFEST_DIR"\s*\)\s*,\s*")/([^"]+)"[\s,)]*$"#
    ))
});
static TEXT: LazyLock<Regex> = LazyLock::new(|| pattern(r#""([^"]+)""#));
static TEST_ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^#\s*\[\s*(?:cfg\s*\(\s*test\s*\)|(?:\w+\s*::\s*)*\w*test\b)")
});

struct Embedding {
    path: String,
    production: bool,
    position: (usize, usize),
}

struct Paths {
    compilation: Vec<String>,
    test: Vec<String>,
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a pattern")
}

impl Paths {
    fn parse(definition: &str) -> Self {
        let list = |attribute: &str| {
            let list = pattern(&format!(r"\b{attribute}\s*=\s*\[([^\]]*)\]"));
            let elements = list.captures(definition).map(|found| found[1].to_string());
            let elements = elements.unwrap_or_default();
            TEXT.captures_iter(&elements).map(|found| found[1].to_string()).collect()
        };
        Self { compilation: list("compilationPaths"), test: list("testPaths") }
    }

    fn cover(&self, embedding: &Embedding) -> bool {
        let tests = self.test.iter().filter(|_| !embedding.production);
        let mut paths = self.compilation.iter().chain(tests);
        paths.any(|path| Path::new(&embedding.path).starts_with(path))
    }
}

fn normalize(path: &Path) -> String {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                normal.pop();
            }
            Component::CurDir => {}
            _ => normal.push(component),
        }
    }
    normal.display().to_string()
}

fn has_test_attribute(item: &Syntax<'_>) -> bool {
    let siblings = std::iter::successors(item.prev(), Syntax::prev);
    let mut attributes = siblings.take_while(|sibling| sibling.kind() == "attribute_item");
    attributes.any(|attribute| TEST_ATTRIBUTE.is_match(&attribute.text()))
}

fn embedding(source: &Source, directory: &str, name: &Syntax<'_>) -> Option<Embedding> {
    let arguments = name.next().filter(|mark| mark.text() == "!")?.next()?.text().to_string();
    let path = match FILE.captures(&arguments) {
        Some(found) => Path::new(&source.path).parent()?.join(&found[1]),
        None => Path::new(directory).join(&CRATE_FILE.captures(&arguments)?[1]),
    };
    let tests = format!("{directory}/tests/");
    let start = name.start_pos();
    Some(Embedding {
        path: normalize(&path),
        production: !source.path.starts_with(&tests)
            && !name.ancestors().any(|item| has_test_attribute(&item)),
        position: (start.line() + 1, start.column(name) + 1),
    })
}

fn embeddings(source: &Source, directory: &str) -> Vec<Embedding> {
    if !source.syntax.source().contains("include") {
        return Vec::new();
    }
    let root = source.syntax.root();
    let names = root.dfs().filter(|node| node.kind() == "identifier");
    let names = names.filter(|node| MACROS.contains(&&*node.text()));
    names.filter_map(|name| embedding(source, directory, &name)).collect()
}

pub fn judge(tree: &Tree) -> Vec<Finding> {
    let mut findings = Vec::new();
    for item in &tree.crates {
        let directory = &item.directory;
        let definition = format!("{directory}/nix/default.nix");
        let Some(text) = tree.text(&definition) else {
            continue;
        };
        let mut paths = Paths::parse(text);
        paths.compilation.extend(MANIFESTS.map(str::to_string));
        paths.compilation.extend(["src", "Cargo.toml"].map(|name| format!("{directory}/{name}")));
        for source in tree.sources_of(item) {
            let embeddings = embeddings(source, directory).into_iter();
            for embedding in embeddings.filter(|embedding| !paths.cover(embedding)) {
                let attributes = match embedding.production {
                    true => "`compilationPaths`",
                    false => "`testPaths` or `compilationPaths`",
                };
                let message = format!(
                    "embeds `{}`, which {attributes} of {definition} do not name. Cargo finds the file and the build of Nix does not, so only that build fails.",
                    embedding.path
                );
                findings.push(Finding::at("embedding", &source.path, embedding.position, message));
            }
        }
    }
    findings
}
