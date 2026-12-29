#![cfg(not(target_os = "macos"))]

mod support;

use std::process::Command;

use support::{Machine, outcome};

const COMMANDS: [&[&str]; 9] = [
    &["update"],
    &["add", "me/App"],
    &["up", "me/App"],
    &["remove", "me/App"],
    &["remove", "me/App", "--local"],
    &["start", "me/App"],
    &["stop", "me/App"],
    &["status", "me/App"],
    &["run", "me/App"],
];

fn assert_unsupported(machine: &Machine, command: &mut Command) {
    let outcome = outcome(command.env_remove("GH_TOKEN"));
    assert_eq!(outcome.code, Some(1), "{command:?}");
    assert!(
        outcome.stderr.contains("does not support this system"),
        "{}",
        outcome.stderr
    );
    assert!(!machine.home().exists());
}

#[test]
fn commands_stop_before_changing_anything() {
    let machine = Machine::new();
    for arguments in COMMANDS {
        let mut command = machine.command(arguments);
        assert_unsupported(&machine, command.env_remove("RUNNERPAD_EXPERIMENTAL"));
    }
}

#[test]
fn unfinished_commands_stay_off_in_the_linux_experiment() {
    let machine = Machine::new();
    for arguments in &COMMANDS[2..5] {
        assert_unsupported(&machine, &mut machine.command(arguments));
    }
}
