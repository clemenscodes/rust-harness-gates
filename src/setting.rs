use crate::finding::{Fault, Finding};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const PATH: &str = "gates.toml";

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Setting {
    pub nouns: Vec<String>,
    pub texts: Vec<String>,
    pub foreign_names: BTreeMap<String, Vec<String>>,
    pub languages: BTreeMap<String, Vec<String>>,
    pub libraries: BTreeMap<String, String>,
    admissions: BTreeMap<String, Vec<String>>,
}

impl Setting {
    pub fn read(root: &Path) -> Result<Self, Fault> {
        let path = root.join(PATH);
        if !path.exists() {
            return Ok(Self::default());
        }
        let fault = Fault::at(PATH);
        let text = fs::read_to_string(&path).map_err(|error| fault(&error))?;
        toml::from_str(&text).map_err(|error| fault(&error))
    }

    pub fn foreign_names_of(&self, path: &str) -> Vec<&str> {
        let listed = self.foreign_names.iter().filter(|(file, _)| path == PATH || path == *file);
        listed.flat_map(|(_, names)| names).map(String::as_str).collect()
    }

    pub fn admits(&self, finding: &Finding) -> bool {
        self.admissions.get(&finding.gate).is_some_and(|paths| {
            paths.iter().any(|path| Path::new(&finding.path).starts_with(path))
        })
    }

    pub fn admits_within(&self, gate: &str, directory: &Path) -> bool {
        self.admissions.get(gate).is_some_and(|paths| {
            paths
                .iter()
                .any(|path| Path::new(path).starts_with(directory) || directory.starts_with(path))
        })
    }
}
