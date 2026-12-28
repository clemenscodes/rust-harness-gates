use crate::finding::{Fault, Finding};
use crate::graph::Crate;
use crate::tree::Tree;
use serde::Deserialize;
use std::sync::LazyLock;

const DECLARATION: &str = "crates/domain_driven_design/core";

#[derive(Deserialize)]
struct Layers {
    layer: Vec<Layer>,
}

#[derive(Deserialize, PartialEq)]
struct Layer {
    name: String,
    segment: String,
    r#type: String,
}

static LAYERS: LazyLock<Vec<Layer>> = LazyLock::new(|| {
    let layers: Layers = toml::from_str(include_str!("../layers.toml")).expect("layers.toml");
    layers.layer
});

fn rank(item: &Crate) -> Option<usize> {
    if item.directory == DECLARATION {
        return None;
    }
    let segments = item.directory.split('/').rev();
    let mut ranks = segments
        .filter_map(|segment| LAYERS.iter().position(|layer| layer.segment == segment));
    ranks.next()
}

fn module_rank(path: &str) -> Option<usize> {
    let (_, module) = path.split_once("/src/")?;
    let module = module.split('/').next()?;
    LAYERS.iter().position(|layer| layer.name == module)
}

pub fn judge(tree: &Tree) -> Result<Vec<Finding>, Fault> {
    let mut findings = Vec::new();
    for item in &tree.crates {
        let manifest = format!("{}/Cargo.toml", item.directory);
        let declaration = item.directory == DECLARATION;
        let modules = tree.sources_of(item).any(|source| module_rank(&source.path).is_some());
        let own = rank(item).or((item.entry.is_some() && !modules).then_some(LAYERS.len() - 1));
        if own.is_none() && !modules && !declaration {
            findings.push(Finding::of("layer", &manifest, "no segment core, application, infrastructure or presentation, no module of a layer under src and no src/main.rs give this crate a layer.".into()));
        }
        let expected = own.map(|rank| LAYERS[rank].name.as_str());
        let tags = item.project.iter().flat_map(|project| &project.tags);
        let named: Vec<&str> = tags
            .map(String::as_str)
            .filter(|tag| LAYERS.iter().any(|layer| layer.name == *tag))
            .collect();
        if item.project.is_some()
            && !(modules && own.is_none())
            && named != Vec::from_iter(expected)
        {
            let expected = expected.unwrap_or("no layer");
            findings.push(Finding::of("layer", &format!("{}/moon.yml", item.directory), format!("the tags name the layers {named:?}, and the path of the crate gives it {expected}. moon enforces the layers through these tags.")));
        }
        for source in tree.sources_of(item).filter(|_| !declaration) {
            let rank = own.or_else(|| module_rank(&source.path));
            findings.extend(judge_types(source, rank));
        }
        for dependency in item.dependencies.iter().filter(|dependency| !dependency.development) {
            let target = tree.target_of(dependency);
            let (Some(target), Some(own)) = (target, own) else {
                continue;
            };
            let Some(outer) = rank(target) else {
                continue;
            };
            if outer > own {
                findings.push(Finding::of(
                    "layer",
                    &manifest,
                    format!(
                        "depends on `{}`, the {}, and the {} never names an outer layer.",
                        target.name, LAYERS[outer].name, LAYERS[own].name
                    ),
                ));
            }
            if LAYERS[outer].segment == "core" && LAYERS[own].segment == "presentation" {
                findings.push(Finding::of("layer", &manifest, format!("depends on `{}`, the {}, and a presentation never names a value of the core. The application translates it into a type of its own.", target.name, LAYERS[outer].name)));
            }
            if LAYERS[outer].segment == "infrastructure"
                && LAYERS[own].segment != "infrastructure"
                && item.entry.is_none()
            {
                findings.push(Finding::of("adapter", &manifest, format!("reaches the adapter `{}`, and only the entry that composes a program may name one, the `main.rs` or the `lib.rs` of a cdylib. Name the port instead, and let the program compose the adapter.", target.name)));
            }
        }
    }
    Ok(findings)
}

fn judge_types(source: &crate::source::Source, rank: Option<usize>) -> Vec<Finding> {
    let root = source.syntax.root();
    let types = root.dfs().filter(|node| node.kind() == "type_item");
    let layers = types.filter(|node| node.field("name").is_some_and(|name| name.text() == "Layer"));
    let layers = layers.filter(|node| node.range().start < source.production_end);
    let mut findings = Vec::new();
    for binding in layers.filter_map(|node| node.field("type")) {
        let text = binding.text().rsplit("::").next().unwrap_or_default().to_string();
        let expected = rank.map(|rank| LAYERS[rank].r#type.as_str());
        if expected != Some(&text) {
            let expected = expected.unwrap_or("none");
            let start = binding.start_pos();
            let position = (start.line() + 1, start.column(&binding) + 1);
            findings.push(Finding::at(
                "layer",
                &source.path,
                position,
                format!("`{text}` is no layer of this path, whose layer is {expected}."),
            ));
        }
    }
    findings
}
