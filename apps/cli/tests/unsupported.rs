#![cfg(windows)]

mod support;

use support::{Machine, outcome};

const COMMANDS: [&[&str]; 10] = [
    &["update"],
    &["add", "me/App"],
    &["run", "me/App"],
    &["start", "me/App"],
    &["stop", "me/App"],
    &["status", "me/App"],
    &["up", "me/App"],
    &["remove", "me/App"],
    &["remove", "me/App", "--local"],
    &["clean"],
];

#[test]
fn commands_stop_before_changing_anything() {
    let machine = Machine::new();
    for arguments in COMMANDS {
        let mut command = machine.command(arguments);
        command
            .env_remove("GH_TOKEN")
            .env_remove("RUNNERPAD_EXPERIMENTAL");
        let outcome = outcome(&mut command);
        assert_eq!(outcome.code, Some(1), "{arguments:?}");
        assert!(
            outcome.stderr.contains("does not support this system"),
            "{}",
            outcome.stderr
        );
        assert!(outcome.stderr.contains("use a Mac or Linux"));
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
