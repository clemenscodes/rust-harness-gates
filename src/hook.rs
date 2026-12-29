use crate::finding::Fault;
use regex::Regex;
use serde::Deserialize;
use serde_json::json;
use std::io;

#[derive(Deserialize)]
struct Hooks {
    refusal: Vec<Rule>,
    reminder: Vec<Rule>,
}

#[derive(Deserialize)]
struct Rule {
    pattern: String,
    #[serde(default)]
    requirements: Vec<String>,
    message: String,
}

#[derive(Deserialize)]
struct Payload {
    tool_input: ToolInput,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ToolInput {
    command: Option<String>,
    file_path: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Silence,
    Reminder(String),
    Refusal(String),
}

impl Rule {
    fn applies(&self, text: &str) -> bool {
        let is_match = |pattern: &String| Regex::new(pattern).expect("a pattern").is_match(text);
        let is_satisfied = !self.requirements.is_empty() && self.requirements.iter().all(is_match);
        is_match(&self.pattern) && !is_satisfied
    }
}

pub fn judge() -> Result<(), Fault> {
    let payload = io::read_to_string(io::stdin())
        .map_err(|error| Fault::at("standard input")(&error))?;
    match verdict(&payload)? {
        Verdict::Silence => Ok(()),
        Verdict::Reminder(message) => {
            let output = json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "additionalContext": message,
                },
            });
            println!("{output}");
            Ok(())
        }
        Verdict::Refusal(message) => Err(Fault::from(message.as_str())),
    }
}

fn verdict(payload: &str) -> Result<Verdict, Fault> {
    let hooks: Hooks = toml::from_str(include_str!("../hooks.toml")).expect("hooks.toml");
    let payload: Payload = serde_json::from_str(payload)
        .map_err(|error| Fault::at("the payload of the hook")(&error))?;
    let ToolInput { command, file_path } = payload.tool_input;
    let command = command.unwrap_or_default();
    let touched_text = file_path.unwrap_or_else(|| command.clone());
    if let Some(rule) = hooks.refusal.into_iter().find(|rule| rule.applies(&command)) {
        return Ok(Verdict::Refusal(rule.message));
    }
    let reminder = hooks.reminder.into_iter().find(|rule| rule.applies(&touched_text));
    Ok(reminder.map_or(Verdict::Silence, |rule| Verdict::Reminder(rule.message)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command_verdict(command: &str) -> Verdict {
        let payload = json!({ "tool_name": "Bash", "tool_input": { "command": command } });
        verdict(&payload.to_string()).expect("a verdict")
    }

    fn file_verdict(path: &str) -> Verdict {
        let payload = json!({
            "tool_name": "Edit",
            "tool_input": { "file_path": path, "new_string": "moon run --force" },
        });
        verdict(&payload.to_string()).expect("a verdict")
    }

    #[test]
    fn a_command_that_breaks_a_rule_is_refused() {
        let commands = [
            "moon run harbor:pure --force",
            "moon ci",
            "cd harbor && moon ci --downstream deep",
            "nix develop --command cargo test",
            "bash -c 'cargo test'",
            "true\ncargo +nightly test --workspace",
            "timeout 60 cargo test",
            "nix build path:$PWD#harbor",
            "cd harbor && nix flake check \"path:.\"",
            "nix develop --override-input ship path:/home/harbor/ship",
        ];
        for command in commands {
            let outcome = command_verdict(command);
            assert!(matches!(outcome, Verdict::Refusal(..)), "{command}: {outcome:?}");
        }
    }

    #[test]
    fn a_command_that_follows_every_rule_is_answered_with_silence() {
        let commands = [
            "moon ci --downstream deep --include-relations",
            "moon ci --include-relations --downstream=deep",
            "cargo nextest run --profile debug",
            "git push --force",
            "nix build .#harbor",
            "nix eval git+file:///home/harbor#ship",
            "nix build path:/nix/store/harbor-source#ship",
            "ls $XDG_RUNTIME_DIR && echo path:$PWD",
            "grep 'the cargo test' README.md",
        ];
        for command in commands {
            assert_eq!(command_verdict(command), Verdict::Silence, "{command}");
        }
    }

    #[test]
    fn a_change_of_a_vocabulary_is_answered_with_the_noun_rule() {
        for outcome in [
            command_verdict("sed -i s/a/b/ crates/harbor/core/vocabulary.toml"),
            file_verdict("/harbor/crates/harbor/core/vocabulary.toml"),
        ] {
            assert!(matches!(outcome, Verdict::Reminder(..)), "{outcome:?}");
        }
        assert_eq!(file_verdict("/harbor/README.md"), Verdict::Silence);
    }

    #[test]
    fn a_payload_that_is_no_json_is_an_error() {
        assert!(verdict("harbor").is_err());
    }
}
