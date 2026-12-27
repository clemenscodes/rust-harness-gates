use crate::finding::Fault;
use crate::graph::{Crate, Dependency, JavaProject};
use crate::setting::Setting;
use crate::source::Source;
use ignore::WalkBuilder;
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};

pub struct File {
    pub path: String,
    pub text: String,
}

pub struct Tree {
    pub root: PathBuf,
    pub setting: Setting,
    pub files: Vec<File>,
    pub sources: Vec<Source>,
    pub crates: Vec<Crate>,
    pub foreign_crates: Vec<Crate>,
    pub java_projects: Vec<JavaProject>,
}

impl Tree {
    pub fn read(root: &Path) -> Result<Self, Fault> {
        let setting = Setting::read(root)?;
        let walk = WalkBuilder::new(root)
            .hidden(false)
            .require_git(false)
            .filter_entry(|entry| entry.file_name() != ".git")
            .sort_by_file_path(Path::cmp)
            .build();
        let mut files = Vec::new();
        for entry in walk {
            let entry = entry.map_err(|error| Fault::from(error.to_string()))?;
            if !entry.file_type().is_some_and(|kind| kind.is_file()) {
                continue;
            }
            let path = entry.path().strip_prefix(root).unwrap_or(entry.path());
            let path = path.display().to_string();
            let bytes = fs::read(entry.path()).map_err(|error| Fault::at(&path)(&error))?;
            if let Ok(text) = String::from_utf8(bytes) {
                files.push(File { path, text });
            }
        }
        let crates = Crate::read(&files)?;
        let foreign_crates = match files.iter().any(|file| file.path == "Cargo.lock") {
            true => Crate::read_foreign(root)?,
            false => Vec::new(),
        };
        let java_projects = JavaProject::try_read(&files)?;
        let sources = files.par_iter().filter_map(Source::parse).collect();
        let root = root.to_path_buf();
        Ok(Self { root, setting, files, sources, crates, foreign_crates, java_projects })
    }

    pub fn text(&self, path: &str) -> Option<&str> {
        let file = self.files.iter().find(|file| file.path == path)?;
        Some(&file.text)
    }

    pub fn target_of(&self, dependency: &Dependency) -> Option<&Crate> {
        match &dependency.directory {
            Some(directory) => self.crates.iter().find(|item| item.directory == *directory),
            None => self.foreign_crates.iter().find(|item| item.name == dependency.name),
        }
    }

    pub fn crate_of(&self, path: &str) -> Option<&Crate> {
        let holds = |item: &&Crate| Path::new(path).starts_with(&item.directory);
        self.crates.iter().filter(holds).max_by_key(|item| item.directory.len())
    }

    pub fn sources_of(&self, item: &Crate) -> impl Iterator<Item = &Source> {
        self.sources.iter().filter(move |source| {
            source.path.ends_with(".rs")
                && self
                    .crate_of(&source.path)
                    .is_some_and(|owner| owner.directory == item.directory)
        })
    }

    pub fn java_sources(&self, project: &JavaProject) -> impl Iterator<Item = &Source> {
        let innermost_project = |path: &str| {
            let holder = |item: &&JavaProject| Path::new(path).starts_with(&item.directory);
            self.java_projects.iter().filter(holder).max_by_key(|item| item.directory.len())
        };
        self.sources.iter().filter(move |source| {
            source.path.ends_with(".java")
                && innermost_project(&source.path)
                    .is_some_and(|owner| owner.directory == project.directory)
        })
    }
}
