#![cfg(unix)]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::fs;

use serde_json::{Value, json};
use support::{
    Machine, Outcome, host_name, outcome, runner_entry, runners_path,
    services::fake_services_per_runner,
};

const TOKEN: &str = "POST /repos/me/App/actions/runners/registration-token";
fn name(instance: u32) -> String {
    match instance {
        1 => format!("{}-app", host_name()),
        _ => format!("{}-app-{instance}", host_name()),
    }
}

fn on_github(machine: &Machine, runners: &[(u32, &str)]) {
    let entries: Vec<_> = runners
        .iter()
        .map(|(instance, status)| runner_entry(&name(*instance), status))
        .collect();
    machine.github_repo("me/App", true, &entries.join(","));
}

fn machine() -> Machine {
    let machine = Machine::new();
    machine.install_app(&format!(
        "log=\"{}/log\"\n{}",
        machine.home().display(),
        config()
    ));
    fake_services_per_runner(&machine);
    machine.tool("scutil", "echo My-Mac");
    machine.github(TOKEN, 201, r#"{"token": "one-time-secret"}"#);
    on_github(&machine, &[(1, "online"), (2, "online"), (3, "online")]);
    machine
}

fn config() -> &'static str {
    r#"while [ "$1" != --name ]; do shift; done
case "$2" in *-3) [ ! -e "$log.refuse" ] || { echo refused; exit 1; } ;; esac
echo "{\"agentName\": \"$2\"}" > .runner
echo "$2" > agent
echo "register $2" >> "$log""#
}

fn up(machine: &Machine, arguments: &[&str]) -> Outcome {
    let arguments = [&["up", "me/App"], arguments].concat();
    outcome(
        machine
            .command(&arguments)
            .env("RUNNERPAD_EXPERIMENTAL", "scaling"),
    )
}

fn steps(machine: &Machine) -> Vec<String> {
    let log = machine.home().join("log");
    let steps = fs::read_to_string(&log).unwrap_or_default();
    let _ = fs::remove_file(log);
    steps.lines().map(str::to_owned).collect()
}

fn added(instance: u32) -> [String; 3] {
    ["register", "install", "start"].map(|step| format!("{step} {}", name(instance)))
}

#[test]
fn adds_and_starts_the_missing_runners() {
    let machine = machine();
    let outcome = up(&machine, &["--count", "3"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(
        outcome
            .stdout
            .starts_with("Online (3 runners). In me/App's workflow use:  runs-on: [self-hosted, "),
        "{}",
        outcome.stdout
    );
    assert_eq!(steps(&machine), [added(1), added(2), added(3)].concat());
    for folder in ["me__App", "2/me__App", "3/me__App"] {
        assert!(machine.folder(folder).join("bin/tool").is_file());
    }
    assert_eq!(machine.requests(TOKEN), 1);
}

#[test]
fn never_removes_runners_and_is_safe_to_repeat() {
    let machine = machine();
    up(&machine, &["--count", "3"]);
    steps(&machine);
    for arguments in [&["--count", "3"][..], &["--count", "1"], &[]] {
        let outcome = up(&machine, arguments);
        assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
        assert!(outcome.stdout.starts_with("Online (3 runners)."));
        assert_eq!(steps(&machine), [""; 0]);
    }
}

#[test]
fn starts_every_stopped_runner_without_a_count() {
    let machine = machine();
    up(&machine, &["--count", "2"]);
    steps(&machine);
    for instance in [1, 2] {
        fs::remove_file(machine.home().join("running").join(name(instance))).unwrap();
    }
    let outcome = up(&machine, &[]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    let started = [1, 2].map(|instance| format!("start {}", name(instance)));
    assert_eq!(steps(&machine), started);
}

#[test]
fn fills_the_lowest_free_numbers() {
    let machine = machine();
    up(&machine, &["--count", "2"]);
    steps(&machine);
    fs::remove_dir_all(machine.folder("me__App")).unwrap();
    fs::remove_file(machine.home().join("running").join(name(1))).unwrap();
    let outcome = up(&machine, &["--count", "3"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(steps(&machine), [added(1), added(3)].concat());
}

#[test]
fn keeps_finished_runners_when_a_later_one_fails() {
    let machine = machine();
    let refuse = machine.home().join("log.refuse");
    fs::write(&refuse, "").unwrap();
    let failed = up(&machine, &["--count", "3"]);
    assert_eq!(failed.code, Some(1));
    assert!(failed.stderr.contains("could not register"));
    assert_eq!(steps(&machine), [added(1), added(2)].concat());
    assert!(!machine.folder("3").exists());

    fs::remove_file(refuse).unwrap();
    let repeated = up(&machine, &["--count", "3"]);
    assert_eq!(repeated.code, Some(0), "{}", repeated.stderr);
    assert_eq!(steps(&machine), added(3));
}

#[test]
fn waits_for_every_runner() {
    let machine = machine();
    on_github(&machine, &[(1, "online"), (2, "offline")]);
    let outcome = up(&machine, &["--count", "2", "--timeout", "0"]);
    assert_eq!(outcome.code, Some(1));
    assert_eq!(outcome.stdout, "");
    assert!(
        outcome
            .stderr
            .contains("the runner for me/App #2 did not come online"),
        "{}",
        outcome.stderr
    );
    assert!(outcome.stderr.contains("2/me__App/_diag"));
    assert_eq!(machine.requests(&runners_path("me/App", 1)), 1);
}

#[test]
fn names_a_lost_runner_and_adds_nothing() {
    let machine = machine();
    machine.install("me__App", &name(1));
    machine.install("2/me__App", &name(2));
    on_github(&machine, &[(1, "online")]);
    let outcome = up(&machine, &["--count", "3"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains(
            "runnerpad remove me/App --instance 2 --local (this deletes its checkouts), \
             then: runnerpad up me/App --count 2"
        ),
        "{}",
        outcome.stderr
    );
    assert_eq!(steps(&machine), [""; 0]);
}

#[test]
fn keeps_the_spelling_of_the_first_runner() {
    let machine = machine();
    up(&machine, &[]);
    let outcome = outcome(
        machine
            .command(&["up", "ME/app", "--count", "2"])
            .env("RUNNERPAD_EXPERIMENTAL", "scaling"),
    );
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    let folder = fs::read_dir(machine.folder("2")).unwrap().next().unwrap();
    assert_eq!(folder.unwrap().file_name(), "me__App");
}

#[test]
fn lists_every_runner_in_json() {
    let machine = machine();
    let outcome = up(&machine, &["--count", "2", "--json"]);
    let result: Value = serde_json::from_str(&outcome.stdout).unwrap();
    assert_eq!(result["repo"], "me/App");
    assert_eq!(result["status"], "online");
    assert_eq!(
        result["runners"],
        json!([
            {"instance": 1, "name": name(1), "status": "online"},
            {"instance": 2, "name": name(2), "status": "online"},
        ])
    );
}

#[test]
fn is_off_until_it_is_finished() {
    let machine = machine();
    let outcome = machine.run(&["up", "me/App", "--count", "2"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("RUNNERPAD_EXPERIMENTAL=scaling"),
        "{}",
        outcome.stderr
    );
    assert!(!machine.folder("me__App").exists());
    assert!(!machine.run(&["up", "--help"]).stdout.contains("--count"));
}

#[test]
fn an_impossible_count_is_wrong_usage() {
    for count in ["0", "33", "-1", "many"] {
        let outcome = up(&machine(), &["--count", count]);
        assert_eq!(outcome.code, Some(2), "{count}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn warns_about_logging_out_only_once() {
    let machine = machine();
    machine.tool("loginctl", "echo Linger=no");
    let outcome = up(&machine, &["--count", "3"]);
    assert_eq!(outcome.stderr.matches("log out").count(), 1);
}
