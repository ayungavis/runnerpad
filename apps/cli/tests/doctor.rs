mod support;

use serde_json::Value;
use support::{Machine, Outcome, outcome, runner_entry, runners_path};

const SUPPORTED: bool = cfg!(target_os = "macos");

fn assert_healthy(outcome: &Outcome) {
    if SUPPORTED {
        assert_eq!(outcome.code, Some(0), "{}", outcome.stdout);
    } else {
        assert_eq!(outcome.code, Some(1));
        assert!(outcome.stderr.contains("problems found: 1"));
        assert!(
            outcome
                .stdout
                .contains("FAIL  this system is not supported yet")
        );
    }
}

fn assert_problem(outcome: &Outcome, message: &str, fix: &str) {
    assert_eq!(outcome.code, Some(1), "{}", outcome.stdout);
    let lines: Vec<_> = outcome.stdout.lines().collect();
    let fix_line = lines
        .iter()
        .position(|line| *line == format!("FAIL  {message}"))
        .and_then(|line| lines.get(line + 1));
    assert!(
        fix_line.is_some_and(|line| line.starts_with(&format!("      fix: {fix}"))),
        "{}",
        outcome.stdout
    );
}

#[test]
fn passes_without_runners() {
    let outcome = Machine::new().run(&["doctor"]);
    assert_healthy(&outcome);
    assert_eq!(outcome.stdout.contains("ok    supported Mac"), SUPPORTED);
    assert!(outcome.stdout.contains("no runners yet"));
    assert!(outcome.stdout.contains(" GB of disk space free"));
}

#[test]
fn passes_when_a_runner_is_online() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "online"));
    let outcome = machine.run(&["doctor"]);
    assert_healthy(&outcome);
    assert!(outcome.stdout.contains("ok    me/App is online"));
    assert!(!outcome.stdout.contains("warn  me/App"));
}

#[test]
fn warns_about_a_public_repo_without_failing() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.github_repo("me/App", false, &runner_entry("mac-app", "online"));
    let outcome = machine.run(&["doctor"]);
    assert_healthy(&outcome);
    assert!(outcome.stdout.contains("warn  me/App is public"));
}

#[test]
fn reports_a_lost_registration_and_keeps_checking() {
    let machine = Machine::new();
    machine.install("me__Lost", "mac-lost");
    machine.install("me__Ok", "mac-ok");
    machine.github_repo("me/Lost", true, "");
    machine.github_repo("me/Ok", true, &runner_entry("mac-ok", "online"));
    let outcome = machine.run(&["doctor"]);
    assert_problem(
        &outcome,
        "me/Lost is not registered on GitHub",
        "runnerpad remove me/Lost --local (this deletes its checkouts), then: runnerpad up me/Lost",
    );
    assert!(outcome.stdout.contains("ok    me/Ok is online"));
}

#[test]
fn reports_an_offline_runner_without_a_service() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "offline"));
    assert_problem(
        &machine.run(&["doctor"]),
        "me/App is offline and its service is not_installed",
        "runnerpad start me/App",
    );
}

#[cfg(target_os = "macos")]
#[test]
fn points_to_the_logs_when_a_running_runner_is_offline() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.install_service("me__App");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "offline"));
    machine.tool("launchctl", "echo '\"PID\" = 42;'");
    let outcome = machine.run(&["doctor"]);
    assert_problem(
        &outcome,
        "me/App is running but GitHub sees it offline",
        "check your connection, then the newest log in ",
    );
    assert!(outcome.stdout.contains("me__App/_diag"));
}

#[test]
fn reports_an_unreachable_repo() {
    let machine = Machine::new();
    machine.install("me__Gone", "mac-gone");
    machine.github(&runners_path("me/Gone", 1), 404, "{}");
    assert_problem(
        &machine.run(&["doctor"]),
        "me/Gone could not be read on GitHub",
        "check your connection and admin access; if the repo is gone: runnerpad remove me/Gone --local",
    );
}

#[test]
fn an_expired_login_is_not_blamed_on_the_repo() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    let outcome = outcome(machine.command(&["doctor"]).env("GH_TOKEN", "expired"));
    assert_problem(
        &outcome,
        "GitHub rejected the login while reading me/App",
        "gh auth login",
    );
    assert!(!outcome.stdout.contains("runnerpad remove"));
}

#[test]
fn explains_a_missing_login() {
    let outcome = outcome(Machine::new().command(&["doctor"]).env_remove("GH_TOKEN"));
    assert_problem(&outcome, "GitHub CLI not found", "install the GitHub CLI");
}

#[test]
fn prints_json_for_agents() {
    let machine = Machine::new();
    machine.install("me__Lost", "mac-lost");
    machine.github_repo("me/Lost", true, "");
    let outcome = machine.run(&["doctor", "--json"]);
    assert_eq!(outcome.code, Some(1));
    let report: Value = serde_json::from_str(&outcome.stdout).unwrap();
    assert_eq!(report["ok"], false);
    let checks = report["checks"].as_array().unwrap();
    let lost = checks.last().unwrap();
    assert_eq!(lost["level"], "fail");
    assert_eq!(lost["message"], "me/Lost is not registered on GitHub");
    assert!(
        lost["fix"]
            .as_str()
            .unwrap()
            .contains("runnerpad up me/Lost")
    );
}

#[cfg(unix)]
#[test]
fn tells_a_logged_out_github_cli_from_a_missing_one() {
    let machine = Machine::new();
    machine.tool("gh", "exit 1");
    let outcome = outcome(machine.command(&["doctor"]).env_remove("GH_TOKEN"));
    assert_problem(
        &outcome,
        "GitHub CLI is not logged in",
        "install the GitHub CLI",
    );
}
