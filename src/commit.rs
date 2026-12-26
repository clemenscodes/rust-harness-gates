use crate::finding::{Fault, Finding};
use crate::names::text_words;
use crate::setting::Setting;
use regex::Regex;
use std::fs;
use std::path::Path;
use std::process::Command;

const SUBJECT: &str = r"^(build|chore|ci|docs|feat|fix|perf|refactor|revert|style|test)(\([a-z0-9_-]+\))?!?: \S.*$";

pub fn judge(path: &Path) -> Result<Vec<Finding>, Fault> {
    let fault = Fault::at(path.display());
    let text = fs::read_to_string(path).map_err(|error| fault(&error))?;
    let message: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
    let message = message.join("\n").trim().to_string();
    let subject = message.lines().next().unwrap_or_default();
    let report = |message: String| Finding::of("commit", "message", message);
    let setting = Setting::read(Path::new("."))?;
    let mut findings = Vec::new();
    if !Regex::new(SUBJECT).expect("a pattern").is_match(subject) {
        findings.push(report(format!("the subject is not a conventional commit: {subject}")));
    }
    let output = Command::new("git").args(["interpret-trailers", "--parse"]).arg(path).output();
    let output = output.map_err(|error| fault(&error))?;
    let trailers = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        return Err(fault(&String::from_utf8_lossy(&output.stderr)));
    }
    if !trailers.trim().is_empty() {
        findings.push(report(format!(
            "the message must not contain a trailer, but has: {}",
            trailers.trim()
        )));
    }
    for (_, word) in text_words(&message, &setting.texts) {
        findings.push(report(format!(
            "the message contains a word that is wrong in every technical text: {word}"
        )));
    }
    Ok(findings)
}
