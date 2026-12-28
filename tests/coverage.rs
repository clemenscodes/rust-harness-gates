use std::fs;
use std::path::Path;
use std::process::Command;

#[test]
fn a_region_that_only_a_build_script_reaches_is_covered_by_no_test() {
    let case = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/coverage_of_a_build");
    let output = Command::new(env!("CARGO_BIN_EXE_gates"))
        .args(["coverage", "harbor"])
        .current_dir(case.join("tree"))
        .env("CARGO_TARGET_DIR", Path::new(env!("CARGO_TARGET_TMPDIR")).join("coverage_of_a_build"))
        .output()
        .expect("the output of the gate");
    let text = [output.stdout, output.stderr].concat();
    let text = String::from_utf8(text).expect("a text");
    let findings: String = text
        .split_inclusive('\n')
        .filter(|line| line.starts_with("[COVERAGE]"))
        .collect();
    let expectation = fs::read_to_string(case.join("expectation.txt")).expect("an expectation");
    assert!(findings == expectation, "the output of the gate is now:\n{text}");
}
