use crate::finding::{Fault, Finding};
use crate::graph::{Crate, Dependency};
use crate::outputs::judge_core_tag;
use crate::tree::Tree;
use serde::Deserialize;
use std::sync::LazyLock;

const DECLARATION: &str = "crates/domain_driven_design/application";
const BUILDING_BLOCKS: &str = "domain_driven_design_application";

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
            if outer > own && target.name != BUILDING_BLOCKS {
                findings.push(Finding::of(
                    "layer",
                    &manifest,
                    format!(
                        "depends on `{}`, the {}, and the {} never names an outer layer.",
                        target.name, LAYERS[outer].name, LAYERS[own].name
                    ),
                ));
            }
            if LAYERS[outer].segment == "infrastructure"
                && LAYERS[own].segment != "infrastructure"
                && item.entry.is_none()
            {
                findings.push(Finding::of("adapter", &manifest, format!("reaches the adapter `{}`, and only the entry that composes a program may name one, the `main.rs` or the `lib.rs` of a cdylib. Name the port instead, and let the program compose the adapter.", target.name)));
            }
        }
        if let Some(own) = rank(item) {
            findings.extend(judge_context(tree, item, &LAYERS[own].segment));
        }
        if is_core(item) {
            findings.extend(judge_core_tag(tree, item)?);
        }
    }
    Ok(findings)
}

pub fn is_layer_segment(segment: &str) -> bool {
    LAYERS.iter().any(|layer| layer.segment == segment)
}

fn context(item: &Crate) -> Vec<&str> {
    let segments: Vec<&str> = item.directory.split('/').collect();
    let position = segments.iter().rposition(|segment| is_layer_segment(segment));
    let position = position.unwrap_or(segments.len());
    segments[..position].to_vec()
}

pub fn is_core(item: &Crate) -> bool {
    rank(item).is_some_and(|rank| LAYERS[rank].segment == "core")
}

fn judge_context(tree: &Tree, item: &Crate, segment: &str) -> Vec<Finding> {
    let manifest = format!("{}/Cargo.toml", item.directory);
    let mut findings = Vec::new();
    let own_core = |dependency: &Dependency| {
        let target = tree.target_of(dependency).filter(|target| is_core(target));
        dependency.directory.is_some()
            && target.is_some_and(|target| context(target) == context(item))
    };
    for dependency in item.dependencies.iter().filter(|dependency| !own_core(dependency)) {
        let target = tree.target_of(dependency);
        let name = &dependency.name;
        if target.is_some_and(is_core) {
            findings.push(Finding::of("layer", &manifest, format!("reaches the core `{name}`, which is private to its bounded context. Only the application of the same context names it, and everyone else asks that application.")));
        } else if matches!(segment, "core" | "application")
            && !dependency.development
            && name != BUILDING_BLOCKS
            && !target.is_some_and(|target| rank(target) > rank(item))
        {
            findings.push(Finding::of("layer", &manifest, format!("depends on `{name}`, and the {segment} names no crate but the core of its own context and `{BUILDING_BLOCKS}`. An adapter brings it in through a port of the application.")));
        }
    }
    if !matches!(segment, "core" | "application") {
        let reached = item.dependencies.iter().filter(|dependency| own_core(dependency));
        findings.extend(reached.map(|dependency| Finding::of("layer", &manifest, format!("reaches the core `{}`, which only the application of its context names. The application answers in types of its own.", dependency.name))));
    }
    let library = format!("{}/src/lib.rs", item.directory);
    let source = tree.files.iter().find(|file| file.path == library);
    if segment == "core" && source.is_some_and(|source| !source.text.contains("#![no_std]")) {
        findings.push(Finding::of(
            "layer",
            &library,
            "a core builds without the standard library, and this one does not state `#![no_std]`."
                .into(),
        ));
    }
    findings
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
