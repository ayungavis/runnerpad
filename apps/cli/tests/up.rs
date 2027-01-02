#![cfg(unix)]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::{
    fs,
    io::{BufRead, BufReader},
    process::Stdio,
};

use support::{
    Machine, runner_entry, runners_body, runners_path,
    services::{FakeServices, calls, fake_services_in},
    start,
};

const SYSTEM: &str = if cfg!(target_os = "macos") {
    "macOS"
} else {
    "Linux"
};
const TOKEN: &str = "POST /repos/me/App/actions/runners/registration-token";

fn machine() -> Machine {
    let machine = Machine::new();
    machine.install_app(r#"echo "$*" >> registrations; echo '{"agentName": "mac-app"}' > .runner"#);
    let app = machine.home().join("dist/2.339.1");
    fake_services_in(&machine, &FakeServices::default(), &app);
    machine.tool("scutil", "echo My-Mac");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "online"));
    machine.github(TOKEN, 201, r#"{"token": "one-time-secret"}"#);
    machine
}

#[test]
fn adds_starts_and_reports_a_new_runner() {
    let machine = machine();
    let outcome = machine.run(&["up", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(machine.folder("me__App").join("registrations").is_file());
    assert_eq!(calls(&machine), ["install", "start"]);
    assert_eq!(
        outcome.stdout,
        format!("Online. In me/App's workflow use:\n  runs-on: [self-hosted, {SYSTEM}, app]\n")
    );
}

#[test]
fn is_safe_to_repeat() {
    let machine = machine();
    machine.run(&["up", "me/App"]);
    let outcome = machine.run(&["up", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(outcome.stdout.starts_with("Online."));
    let registrations = fs::read_to_string(machine.folder("me__App").join("registrations"));
    assert_eq!(registrations.unwrap().lines().count(), 1);
    assert_eq!(calls(&machine), ["install", "start"]);
}

#[test]
fn refuses_a_public_repo_unless_told_otherwise() {
    let machine = machine();
    machine.github_repo("me/App", false, &runner_entry("mac-app", "online"));
    let refused = machine.run(&["up", "me/App"]);
    assert_eq!(refused.code, Some(1));
    assert!(
        refused.stderr.contains("me/App is public"),
        "{}",
        refused.stderr
    );
    assert!(!machine.folder("me__App").exists());
    let allowed = machine.run(&["up", "--allow-public", "me/App"]);
    assert_eq!(allowed.code, Some(0), "{}", allowed.stderr);
}

#[test]
fn waits_until_github_sees_the_runner_online() {
    let machine = machine();
    machine.github_repo("me/App", true, "");
    let runners = runners_path("me/App", 1);
    let offline = runners_body(&runner_entry("mac-app", "offline"));
    let online = runners_body(&runner_entry("mac-app", "online"));
    machine.github_then(&runners, 503, "{}");
    machine.github_then(&runners, 200, &offline);
    machine.github_then(&runners, 200, &online);
    let outcome = machine.run(&["up", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(machine.requests(&runners), 4);
}

#[test]
fn says_why_it_could_not_see_the_runner_online() {
    for (status, reason) in [(429, "limit"), (503, "GitHub has a problem")] {
        let machine = machine();
        machine.github(&runners_path("me/App", 1), status, "{}");
        let outcome = machine.run(&["up", "me/App", "--timeout", "0"]);
        assert_eq!(outcome.code, Some(1), "{}", outcome.stdout);
        assert!(outcome.stderr.contains(reason), "{}", outcome.stderr);
        assert!(!outcome.stderr.contains("did not come online"));
    }
}

#[test]
fn gives_up_when_the_runner_stays_offline() {
    let machine = machine();
    machine.github_repo("me/App", true, &runner_entry("mac-app", "offline"));
    let outcome = machine.run(&["up", "me/App", "--timeout", "0"]);
    assert_eq!(outcome.code, Some(1), "{}", outcome.stdout);
    assert_eq!(outcome.stdout, "");
    assert_eq!(machine.requests(&runners_path("me/App", 1)), 1);
    assert!(
        outcome.stderr.contains("did not come online"),
        "{}",
        outcome.stderr
    );
    assert!(
        outcome.stderr.contains("runnerpad doctor"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn explains_a_lost_registration_without_deleting_anything() {
    let machine = machine();
    machine.run(&["up", "me/App"]);
    machine.github_repo("me/App", true, "");
    fs::create_dir(machine.folder("me__App").join("_work")).unwrap();
    let outcome = machine.run(&["up", "me/App", "--timeout", "0"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("no longer registered"),
        "{}",
        outcome.stderr
    );
    assert!(outcome.stderr.contains("runnerpad remove me/App --local"));
    assert!(machine.folder("me__App").join("_work").is_dir());
    assert!(machine.folder("me__App").join(".runner").is_file());
}

#[test]
fn finishes_an_interrupted_add() {
    let machine = machine();
    fs::create_dir_all(machine.folder("me__App").join("half-copied")).unwrap();
    let outcome = machine.run(&["up", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(!machine.folder("me__App").join("half-copied").exists());
}

#[test]
fn keeps_checkouts_when_the_registration_file_is_gone() {
    let machine = machine();
    fs::create_dir_all(machine.folder("me__App").join("_work/App")).unwrap();
    let outcome = machine.run(&["up", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("already has a runner"),
        "{}",
        outcome.stderr
    );
    assert!(machine.folder("me__App").join("_work/App").is_dir());
}

#[test]
fn stops_early_when_github_refuses_access() {
    let machine = machine();
    machine.run(&["up", "me/App"]);
    machine.github(&runners_path("me/App", 1), 403, "{}");
    let outcome = machine.run(&["up", "me/App", "--timeout", "2"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("you lack admin access"),
        "{}",
        outcome.stderr
    );
    assert_eq!(machine.requests(&runners_path("me/App", 1)), 2);
}

#[test]
fn uses_the_repo_in_the_current_folder() {
    let machine = machine();
    machine.tool(
        "git",
        r#"[ "$*" = "remote get-url origin" ] && echo git@github.com:me/App.git"#,
    );
    let outcome = machine.run(&["up"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(outcome.stderr.contains("me/App"), "{}", outcome.stderr);
    assert!(machine.folder("me__App").exists());
}

#[test]
fn asks_for_a_repo_when_the_folder_has_none() {
    for git in ["exit 2", "echo https://gitlab.com/me/App.git"] {
        let machine = machine();
        machine.tool("git", git);
        let outcome = machine.run(&["up"]);
        assert_eq!(outcome.code, Some(1));
        assert!(
            outcome.stderr.contains("no GitHub repo"),
            "{}",
            outcome.stderr
        );
        assert!(outcome.stderr.contains("runnerpad up OWNER/REPO"));
    }
    let without_git = machine().run(&["up"]);
    assert!(
        without_git.stderr.contains("no GitHub repo"),
        "{}",
        without_git.stderr
    );
}

#[test]
fn prints_only_json_for_agents() {
    let machine = machine();
    let outcome = machine.run(&["up", "me/App", "--json"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    let result: serde_json::Value = serde_json::from_str(&outcome.stdout).unwrap();
    let expected = serde_json::json!({
        "repo": "me/App",
        "status": "online",
        "runs_on": ["self-hosted", SYSTEM, "app"],
        "runners": [{"instance": 1, "name": "mac-app", "status": "online"}],
    });
    assert_eq!(result, expected);
}

#[test]
fn stops_while_another_command_is_changing_runners() {
    let machine = machine();
    let lock = fs::File::create(machine.home().join(".lock")).unwrap();
    lock.lock().unwrap();
    let outcome = machine.run(&["up", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("another runnerpad command"),
        "{}",
        outcome.stderr
    );
    assert!(!machine.folder("me__App").exists());
}

#[test]
fn does_not_block_other_commands_while_waiting() {
    let machine = machine();
    machine.github_repo("me/App", true, &runner_entry("mac-app", "offline"));
    let mut waiting = start(
        machine
            .command(&["up", "me/App", "--timeout", "60"])
            .stderr(Stdio::piped()),
    );
    let is_waiting = BufReader::new(waiting.stderr.take().unwrap())
        .lines()
        .map_while(Result::ok)
        .any(|line| line.contains("Waiting"));
    let stopped = machine.run(&["stop", "me/App"]);
    waiting.kill().unwrap();
    waiting.wait().unwrap();
    assert!(is_waiting);
    assert_eq!(stopped.code, Some(0), "{}", stopped.stderr);
}
