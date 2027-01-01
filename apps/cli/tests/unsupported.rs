#![cfg(windows)]

mod support;

use support::{Machine, outcome};

const READY: [&[&str]; 6] = [
    &["update"],
    &["add", "me/App"],
    &["run", "me/App"],
    &["start", "me/App"],
    &["stop", "me/App"],
    &["status", "me/App"],
];
const NOT_READY: [&[&str]; 4] = [
    &["up", "me/App"],
    &["remove", "me/App"],
    &["remove", "me/App", "--local"],
    &["clean"],
];

fn assert_refused(machine: &Machine, arguments: &[&str], experiment: &str) {
    let mut command = machine.command(arguments);
    command
        .env_remove("GH_TOKEN")
        .env("RUNNERPAD_EXPERIMENTAL", experiment);
    let outcome = outcome(&mut command);
    assert_eq!(outcome.code, Some(1), "{arguments:?}");
    assert!(
        outcome.stderr.contains("does not support this system"),
        "{}",
        outcome.stderr
    );
    assert!(outcome.stderr.contains("use a Mac or Linux"));
}

#[test]
fn commands_stop_before_changing_anything() {
    let machine = Machine::new();
    for arguments in READY.into_iter().chain(NOT_READY) {
        assert_refused(&machine, arguments, "");
    }
    for arguments in NOT_READY {
        assert_refused(&machine, arguments, "windows");
    }
    assert!(!machine.home().exists());
}

#[test]
fn doctor_says_that_windows_is_planned() {
    let machine = Machine::new();
    let outcome = outcome(
        machine
            .command(&["doctor"])
            .env_remove("RUNNERPAD_EXPERIMENTAL"),
    );
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome
            .stdout
            .contains("FAIL  this system is not supported yet")
    );
}
