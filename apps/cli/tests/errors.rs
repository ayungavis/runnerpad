#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::{
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use support::{Machine, Outcome, outcome, runner_entry, runners_path};

type Limit<'a> = (u16, &'a [(&'a str, &'a str)], &'a str, &'a str);

const REMOVAL: &str = "POST /repos/me/App/actions/runners/remove-token";
const REGISTRATION: &str = "POST /repos/me/App/actions/runners/registration-token";

fn machine() -> Machine {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "online"));
    machine
}

fn error(outcome: &Outcome) -> Value {
    let report: Value = serde_json::from_str(&outcome.stdout).unwrap();
    report["error"].clone()
}

fn fails(machine: &Machine, arguments: &[&str]) -> String {
    let outcome = machine.run(arguments);
    assert_eq!(outcome.code, Some(1), "{}", outcome.stdout);
    outcome.stderr
}

fn seconds_from_now(seconds: u64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    (now.as_secs() + seconds).to_string()
}

#[test]
fn names_the_request_limit_and_how_long_to_wait() {
    let reset = seconds_from_now(690);
    let limits: [Limit; 4] = [
        (
            403,
            &[
                ("x-ratelimit-remaining", "0"),
                ("x-ratelimit-reset", &reset),
            ],
            "{}",
            "wait 12 minutes",
        ),
        (429, &[("retry-after", "30")], "{}", "wait 1 minute,"),
        (
            403,
            &[],
            r#"{"message": "You have exceeded a secondary rate limit"}"#,
            "wait a few minutes",
        ),
        (429, &[("retry-after", "soon")], "{}", "wait a few minutes"),
    ];
    for (status, headers, body, wait) in limits {
        let machine = machine();
        machine.github_with_headers("/repos/me/App", status, headers, body);
        let stderr = fails(&machine, &["up", "me/App"]);
        assert!(stderr.contains("limit"), "{stderr}");
        assert!(stderr.contains(wait), "{stderr}");
        assert!(!stderr.contains("admin access"), "{stderr}");
        assert_eq!(machine.requests("/repos/me/App"), 1);
    }
}

#[test]
fn a_short_outage_does_not_stop_a_command() {
    let machine = machine();
    machine.github("/repos/me/App", 503, "{}");
    machine.github_then("/repos/me/App", 502, "{}");
    machine.github_then("/repos/me/App", 200, r#"{"private": false}"#);
    let stderr = fails(&machine, &["up", "me/App"]);
    assert!(stderr.contains("me/App is public"), "{stderr}");
    assert_eq!(machine.requests("/repos/me/App"), 3);
}

#[test]
fn a_short_outage_does_not_stop_a_registration() {
    let machine = Machine::new();
    machine.github_repo("me/App", true, "");
    machine.install_app("exit 0");
    machine.github(REGISTRATION, 503, "{}");
    machine.github_then(REGISTRATION, 201, r#"{"token": "one-time-secret"}"#);
    #[cfg(target_os = "macos")]
    machine.tool("scutil", "echo My-Mac");
    let outcome = machine.run(&["add", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(machine.requests(REGISTRATION), 2);
}

#[test]
fn gives_up_after_a_long_outage_and_then_asks_only_once() {
    let machine = machine();
    machine.install("me__Other", "mac-other");
    machine.github(&runners_path("me/App", 1), 503, "{}");
    machine.github(&runners_path("me/Other", 1), 503, "{}");
    let outcome = machine.run(&["list"]);
    assert_eq!(outcome.code, Some(0));
    assert!(
        outcome.stderr.contains("GitHub has a problem"),
        "{}",
        outcome.stderr
    );
    assert_eq!(machine.requests(&runners_path("me/App", 1)), 3);
    assert_eq!(machine.requests(&runners_path("me/Other", 1)), 1);
}

#[test]
fn does_not_repeat_a_refused_request() {
    for status in [403, 404] {
        let machine = machine();
        machine.github("/repos/me/App", status, "{}");
        let stderr = fails(&machine, &["up", "me/App"]);
        assert!(stderr.contains("you lack admin access"), "{stderr}");
        assert_eq!(machine.requests("/repos/me/App"), 1, "{status}");
    }
}

#[test]
fn says_when_github_cannot_be_reached() {
    let machine = machine();
    let outcome = outcome(
        machine
            .command(&["up", "me/App", "--json"])
            .env("GITHUB_API_URL", "http://127.0.0.1:9"),
    );
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("could not reach GitHub")
            && outcome.stderr.contains("internet connection"),
        "{}",
        outcome.stderr
    );
    assert_eq!(error(&outcome)["code"], "github_unreachable");
}

#[test]
fn only_suggests_a_local_removal_when_the_repo_is_out_of_reach() {
    for (status, is_gone) in [(403, true), (404, true), (429, false), (503, false)] {
        for path in [REMOVAL.to_owned(), runners_path("me/App", 1)] {
            let machine = machine();
            machine.github(REMOVAL, 201, r#"{"token": "one-time-secret"}"#);
            machine.github(&path, status, "{}");
            let stderr = fails(&machine, &["remove", "me/App"]);
            assert_eq!(stderr.contains("--local"), is_gone, "{status}: {stderr}");
            assert!(machine.folder("me__App").join(".runner").is_file());
        }
    }
}

#[test]
fn gives_agents_an_error_they_can_act_on() {
    let machine = machine();
    machine.github("/repos/me/App", 200, r#"{"private": false}"#);
    let refused = machine.run(&["up", "me/App", "--json"]);
    assert_eq!(refused.code, Some(1));
    assert_eq!(
        error(&refused),
        json!({
            "code": "public_repo",
            "message": "me/App is public, so a stranger's pull request could run code on this machine",
            "fix": "make the repo private, or accept the risk with --allow-public",
            "commands": [],
            "ask_user_first": true,
        })
    );
    assert!(
        refused.stderr.contains("me/App is public"),
        "{}",
        refused.stderr
    );

    let logged_out = outcome(machine.command(&["list", "--json"]).env_remove("GH_TOKEN"));
    assert_eq!(error(&logged_out)["code"], "github_cli_missing");
    let rejected = outcome(
        machine
            .command(&["up", "me/App", "--json"])
            .env("GH_TOKEN", "expired"),
    );
    assert_eq!(error(&rejected)["code"], "login_rejected");
    assert_eq!(error(&rejected)["commands"], json!(["gh auth login"]));
    assert_eq!(error(&rejected)["ask_user_first"], true);
}

#[cfg(unix)]
#[test]
fn tells_a_logged_out_github_cli_from_a_missing_one() {
    let machine = machine();
    machine.tool("gh", "exit 1");
    let outcome = outcome(machine.command(&["list", "--json"]).env_remove("GH_TOKEN"));
    assert_eq!(error(&outcome)["code"], "not_logged_in");
    assert_eq!(error(&outcome)["commands"], json!(["gh auth login"]));
}

#[test]
fn a_lost_registration_comes_with_the_commands_to_fix_it() {
    let machine = machine();
    machine.github_repo("me/App", true, "");
    let commands = json!(["runnerpad remove me/App --local", "runnerpad up me/App",]);
    let up = error(&machine.run(&["up", "me/App", "--json"]));
    assert_eq!(up["code"], "not_registered");
    assert_eq!(up["commands"], commands);
    assert_eq!(up["ask_user_first"], true);

    let doctor: Value = serde_json::from_str(&machine.run(&["doctor", "--json"]).stdout).unwrap();
    let check = doctor["checks"].as_array().unwrap().last().unwrap();
    assert_eq!(check["level"], "fail");
    assert_eq!(check["commands"], commands);
    assert_eq!(check["ask_user_first"], true);
    assert_eq!(doctor["error"], Value::Null);
}

#[test]
fn harmless_fixes_need_no_permission() {
    let machine = machine();
    machine.github_repo("me/App", true, &runner_entry("mac-app", "offline"));
    let doctor: Value = serde_json::from_str(&machine.run(&["doctor", "--json"]).stdout).unwrap();
    let checks = doctor["checks"].as_array().unwrap();
    let offline = checks.last().unwrap();
    assert_eq!(offline["commands"], json!(["runnerpad start me/App"]));
    assert_eq!(offline["ask_user_first"], false);
    assert_eq!(checks[0]["commands"], json!([]));
}

#[test]
fn wrong_usage_is_json_too() {
    let machine = Machine::new();
    for arguments in [
        &["up", "wrong", "--json"][..],
        &["list", "--json", "--yaml"],
        &["lst", "--json"],
    ] {
        let outcome = machine.run(arguments);
        assert_eq!(outcome.code, Some(2), "{arguments:?}");
        let error = error(&outcome);
        assert_eq!(error["code"], "wrong_usage", "{arguments:?}");
        let message = error["message"].as_str().unwrap();
        assert!(!message.is_empty() && !message.starts_with("error:"));
        assert!(outcome.stderr.contains(message), "{}", outcome.stderr);
    }
    assert_eq!(machine.run(&["list", "--yaml"]).stdout, "");
    let help = machine.run(&["list", "--json", "--help"]);
    assert_eq!(help.code, Some(0));
    assert!(help.stdout.contains("Usage:"));
}

#[test]
fn text_errors_are_short_and_end_with_the_fix() {
    let machine = Machine::new();
    assert_eq!(
        fails(&machine, &["remove", "me/Gone"]),
        "error: there is no runner for me/Gone\n  \
         fix: see your runners with: runnerpad list, or add one with: runnerpad up me/Gone\n"
    );
}

fn with_a_closed_pipe(mut command: Command) -> Outcome {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = support::start(&mut command);
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    Outcome {
        code: output.status.code(),
        stdout: String::new(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

#[test]
fn a_closed_pipe_is_not_an_error() {
    let machine = machine();
    for arguments in [&["list"][..], &["list", "--json"], &["doctor"]] {
        let outcome = with_a_closed_pipe(machine.command(arguments));
        assert_eq!(outcome.code, Some(0), "{arguments:?}: {}", outcome.stderr);
        assert!(!outcome.stderr.contains("pipe"), "{}", outcome.stderr);
    }
}

#[test]
fn a_closed_pipe_does_not_stop_a_removal_halfway() {
    let machine = machine();
    machine.install("2/me__App", "mac-app-2");
    let outcome = with_a_closed_pipe(machine.command(&["remove", "me/App", "--all", "--local"]));
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(!machine.folder("me__App").exists());
    assert!(!machine.folder("2/me__App").exists());
}
