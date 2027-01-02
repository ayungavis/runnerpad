#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use support::{Machine, executable, outcome, script_name};

const FOLDER: &str = if cfg!(windows) { "%CD%" } else { "$PWD" };
const LOGIN: &str = if cfg!(windows) {
    "%GH_TOKEN%%GITHUB_TOKEN%"
} else {
    "$GH_TOKEN$GITHUB_TOKEN"
};

fn machine_with(script: &str) -> Machine {
    let machine = Machine::new();
    let folder = machine.install("me__App", "mac-app");
    executable(&folder.join(script_name("run")), script);
    machine
}

#[test]
fn uses_this_terminal_and_passes_on_the_exit_code() {
    let machine = machine_with(&format!("echo listening in {FOLDER}\nexit 7"));
    let outcome = outcome(machine.command(&["run", "me/App"]).env_remove("GH_TOKEN"));
    assert_eq!(outcome.code, Some(7), "{}", outcome.stderr);
    let folder = outcome.stdout.trim().strip_prefix("listening in ").unwrap();
    assert_eq!(
        std::path::Path::new(folder).canonicalize().unwrap(),
        machine.folder("me__App").canonicalize().unwrap()
    );
}

#[test]
fn keeps_your_github_login_away_from_jobs() {
    let machine = machine_with(&format!("echo login={LOGIN}"));
    let outcome = outcome(machine.command(&["run", "me/App"]).env("GITHUB_TOKEN", "x"));
    assert_eq!(outcome.stdout.trim(), "login=");
}

#[cfg(windows)]
#[test]
fn lets_jobs_run_powershell_scripts() {
    let machine = machine_with("powershell -NoProfile -File job.ps1");
    std::fs::write(machine.folder("me__App").join("job.ps1"), "'the job ran'").unwrap();
    let mut command = machine.command(&["run", "me/App"]);
    command.env("PATH", std::env::var_os("PATH").unwrap());
    command.env("PSExecutionPolicyPreference", "Restricted");
    assert_eq!(outcome(&mut command).stdout.trim(), "the job ran");
}

#[test]
fn explains_a_missing_runner_app() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    let outcome = machine.run(&["run", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("could not run"),
        "{}",
        outcome.stderr
    );
}
