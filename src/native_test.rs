use crate::finding::Fault;
use std::process::{Child, Command, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

const TIME_BOUND: Duration = Duration::from_secs(300);
const PAUSE: Duration = Duration::from_millis(20);

pub fn run(program: &str, arguments: &[&str]) -> Result<(), Fault> {
    let fault = Fault::at(program);
    let mut listing = Command::new(program);
    listing.args(["--list", "--format", "terse"]);
    let output = listing.output().map_err(|error| fault(&error))?;
    if !output.status.success() {
        return Err(fault(&String::from_utf8_lossy(&output.stderr)));
    }
    for name in test_names(&String::from_utf8_lossy(&output.stdout)) {
        let mut command = Command::new(program);
        let mut child = command
            .args(["--exact", name])
            .args(arguments)
            .spawn()
            .map_err(|error| fault(&error))?;
        match wait(&mut child, TIME_BOUND).map_err(|error| fault(&error))? {
            Some(status) if status.success() => {}
            Some(status) => return Err(fault(&format!("the test `{name}` ends with {status}"))),
            None => {
                return Err(fault(&format!("the test `{name}` exceeds {TIME_BOUND:?}")));
            }
        }
    }
    Ok(())
}

fn test_names(listing: &str) -> impl Iterator<Item = &str> {
    listing.lines().filter_map(|line| line.strip_suffix(": test"))
}

fn wait(child: &mut Child, bound: Duration) -> std::io::Result<Option<ExitStatus>> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if start.elapsed() > bound {
            child.kill()?;
            child.wait()?;
            return Ok(None);
        }
        thread::sleep(PAUSE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn only_a_test_of_the_listing_has_a_name() {
        let listing = "tide::ebbs: test\ntide::speed: benchmark\n\n1 test, 1 benchmark\n";
        let names: Vec<&str> = test_names(listing).collect();
        assert_eq!(names, ["tide::ebbs"]);
    }

    #[test]
    #[ignore = "is started by the tests of the bound"]
    fn a_test_that_sleeps() {
        thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn a_program_past_its_bound_is_killed() {
        let mut command = Command::new(env::current_exe().expect("a program"));
        command.args(["--ignored", "--exact", "native_test::tests::a_test_that_sleeps"]);
        let mut child = command.spawn().expect("a child");
        let status = wait(&mut child, Duration::from_millis(100)).expect("a status");
        assert!(status.is_none());
    }

    #[test]
    fn a_program_within_its_bound_yields_its_status() {
        let mut command = Command::new(env::current_exe().expect("a program"));
        let mut child = command.arg("--list").spawn().expect("a child");
        let status = wait(&mut child, TIME_BOUND).expect("a status");
        assert!(status.is_some_and(|status| status.success()));
    }
}
