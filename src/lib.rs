mod book;
mod commit;
mod coverage;
mod embedding;
mod finding;
mod graph;
mod hook;
mod interface;
mod layer;
mod names;
mod native_test;
mod outputs;
mod program;
mod rules;
mod setting;
mod sibling;
mod source;
mod tree;
mod vocabulary;

use finding::{Fault, Finding};
use std::env;
use std::path::Path;
use std::process::ExitCode;
use tree::Tree;

const USAGE: &str = "\
gates check              judge the tree in the current directory
gates book               print the book of terms of every crate and every project of Java
gates coverage <crate>   run the tests of a crate and judge the regions they reach,
                         with every further argument passed to cargo
gates coverage <crate> --program <path>
                         judge as well what the tests reach in a program they start,
                         built ahead with the same instrumentation
gates coverage <crate> --test-crate <crate>
                         run the tests of another crate as well, such as the crate
                         whose tests start the program of this one
gates commit <file>      judge the message of a commit
gates hook               judge the call of a tool an agent is about to make, whose payload
                         comes from the standard input
gates test <program>     run every test of a program of tests in a process of its own, one
                         after the other and each within five minutes, with every further
                         argument passed to the program";

pub fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let root = Path::new(".");
    let outcome = match words.as_slice() {
        ["check"] => check(root),
        ["book"] => Tree::read(root).and_then(|tree| book::write(&tree)),
        ["coverage", package, arguments @ ..] => coverage::judge(package, arguments),
        ["commit", file] => commit::judge(Path::new(file)),
        ["test", program, arguments @ ..] => {
            native_test::run(program, arguments).map(|()| Vec::new())
        }
        ["hook"] => hook::judge().map(|()| Vec::new()),
        _ => Err(Fault::from(USAGE)),
    };
    match outcome {
        Ok(findings) if findings.is_empty() => ExitCode::SUCCESS,
        Ok(findings) => {
            for finding in &findings {
                println!("{finding}");
            }
            println!("[GATES] {} findings.", findings.len());
            ExitCode::FAILURE
        }
        Err(fault) => {
            eprintln!("[GATES] {fault}");
            ExitCode::from(2)
        }
    }
}

fn check(root: &Path) -> Result<Vec<Finding>, Fault> {
    let tree = Tree::read(root)?;
    let (findings, reports) = rayon::join(|| judge(&tree), || program::judge(&tree));
    let mut findings = findings?;
    findings.extend(reports?.into_iter().map(program::Report::print));
    if findings.is_empty() {
        println!(
            "[GATES] {} files and {} crates follow every rule.",
            tree.files.len(),
            tree.crates.len()
        );
    }
    Ok(findings)
}

fn judge(tree: &Tree) -> Result<Vec<Finding>, Fault> {
    let mut findings = rules::judge(tree);
    findings.extend(names::judge(tree)?);
    findings.extend(vocabulary::judge(tree)?);
    findings.extend(book::judge(tree)?);
    findings.extend(graph::judge(tree));
    findings.extend(layer::judge(tree)?);
    findings.extend(embedding::judge(tree));
    findings.extend(sibling::judge(tree));
    findings.extend(outputs::judge(tree)?);
    findings.extend(interface::judge(tree));
    findings.retain(|finding| !tree.setting.admits(finding));
    findings.sort();
    findings.dedup();
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn judge_case(name: &str) {
        let case = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(name);
        let tree = Tree::read(&case.join("tree")).expect("a tree");
        let findings: Vec<String> = judge(&tree)
            .expect("findings")
            .iter()
            .map(Finding::to_string)
            .collect();
        let expectation = fs::read_to_string(case.join("expectation.txt")).unwrap_or_default();
        let findings = findings.join("\n") + "\n";
        assert!(findings == expectation, "the findings of {name} are now:\n{findings}");
    }

    #[test]
    fn every_gate_reports_its_findings() {
        judge_case("gates");
    }

    #[test]
    fn the_rules_of_errors_report_their_findings() {
        judge_case("errors");
    }

    #[test]
    fn a_setting_refuses_and_admits_what_its_repository_names() {
        judge_case("setting");
    }

    #[test]
    fn an_end_to_end_crate_whose_task_runs_no_test_is_a_finding() {
        judge_case("end_to_end");
    }

    #[test]
    fn a_core_reached_past_the_application_of_its_context_is_a_finding() {
        judge_case("bounded_context");
    }

    #[test]
    fn a_library_a_foreign_program_loads_is_a_program_and_decides_nothing() {
        judge_case("loadable_library");
    }

    #[test]
    fn an_embedded_file_the_build_of_nix_does_not_see_is_a_finding() {
        judge_case("embedding");
    }

    #[test]
    fn a_digit_is_a_word_of_a_foreign_name_and_of_no_name_of_the_tree() {
        judge_case("foreign_digit");
    }

    #[test]
    fn a_workspace_without_a_crate_has_no_finding() {
        judge_case("workspace");
    }

    #[test]
    fn a_build_script_speaks_the_names_of_its_dependencies() {
        judge_case("build_dependency");
    }

    #[test]
    fn an_attribute_inside_a_pattern_declares_no_name() {
        judge_case("pattern_attribute");
    }

    #[test]
    fn a_model_a_caller_can_fill_is_a_finding() {
        judge_case("model_property");
    }

    #[test]
    fn a_java_project_reports_the_findings_of_its_names() {
        judge_case("java");
    }

    #[test]
    fn a_vocabulary_of_a_java_project_that_is_no_toml_is_an_error() {
        let files = [
            tree::File { path: "packages/shelf/vocabulary.toml".into(), text: "Shelf".into() },
            tree::File { path: "packages/shelf/Shelf.java".into(), text: "class Shelf {}".into() },
        ];
        let fault = graph::JavaProject::try_read(&files).err().expect("a fault");
        assert!(fault.to_string().starts_with("packages/shelf/vocabulary.toml: "), "{fault}");
    }
}
