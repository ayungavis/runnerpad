#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use runner::{GitHubStatus, Level, ServiceState};
use serde_json::{Value, json};
use support::{Machine, runner_entry};

const COMMANDS: [(&str, &[&str]); 11] = [
    ("add <OWNER/REPO>", &["--allow-public", "--json"]),
    (
        "clean [OWNER/REPO]",
        &["--instance <NUMBER>", "--dry-run", "--json"],
    ),
    ("doctor", &["--json"]),
    ("list", &["--json"]),
    (
        "remove <OWNER/REPO>",
        &["--instance <NUMBER>", "--all", "--local", "--json"],
    ),
    ("run <OWNER/REPO>", &["--instance <NUMBER>"]),
    ("start <OWNER/REPO>", &["--instance <NUMBER>", "--json"]),
    ("status <OWNER/REPO>", &["--instance <NUMBER>", "--json"]),
    ("stop <OWNER/REPO>", &["--instance <NUMBER>", "--json"]),
    (
        "up [OWNER/REPO]",
        &[
            "--allow-public",
            "--count <NUMBER>",
            "--timeout <SECONDS>",
            "--json",
        ],
    ),
    ("update", &["--json"]),
];

const EVERYWHERE: [&str; 2] = ["--verbose", "--quiet"];

fn help(machine: &Machine, arguments: &[&str]) -> String {
    let outcome = machine.run(arguments);
    assert_eq!(outcome.code, Some(0), "{arguments:?}: {}", outcome.stderr);
    outcome.stdout
}

fn json_of(machine: &Machine, arguments: &[&str]) -> Value {
    serde_json::from_str(&machine.run(arguments).stdout).unwrap()
}

fn shape(value: &Value) -> Value {
    match value {
        Value::Null => json!("null"),
        Value::Bool(_) => json!("bool"),
        Value::Number(_) => json!("number"),
        Value::String(_) => json!("string"),
        Value::Array(items) => items.first().map_or(json!([]), |item| json!([shape(item)])),
        Value::Object(fields) => fields
            .iter()
            .map(|(name, field)| (name.clone(), shape(field)))
            .collect(),
    }
}

fn assert_keeps(actual: &Value, promised: &Value) {
    match (actual, promised) {
        (Value::Object(actual), Value::Object(promised)) => {
            for (name, field) in promised {
                assert!(actual.contains_key(name), "lost {name}");
                assert_keeps(&actual[name], field);
            }
        }
        (Value::Array(actual), Value::Array(promised)) => {
            assert_eq!(actual.len(), promised.len());
            for (actual, promised) in actual.iter().zip(promised) {
                assert_keeps(actual, promised);
            }
        }
        _ => assert_eq!(actual, promised),
    }
}

fn machine() -> Machine {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "online"));
    machine
}

#[test]
fn keeps_every_command_and_option() {
    let machine = Machine::new();
    for (usage, options) in COMMANDS {
        let mut words = usage.split(' ');
        let name = words.next().unwrap();
        let help = help(&machine, &[name, "--help"]);
        let usage_line = help.lines().find(|line| line.starts_with("Usage:"));
        let usage_line = usage_line
            .unwrap()
            .replace(" [OPTIONS]", "")
            .replace(".exe", "");
        assert_eq!(usage_line, format!("Usage: runnerpad {usage}"));
        for option in options.iter().chain(&EVERYWHERE) {
            let is_listed = help
                .lines()
                .any(|line| format!(" {line} ").contains(&format!(" {option} ")));
            assert!(is_listed, "{name} lost {option}:\n{help}");
        }
    }
}

#[test]
fn keeps_the_fields_of_list() {
    assert_keeps(
        &shape(&json_of(&machine(), &["list", "--json"])),
        &json!([{
            "repo": "string",
            "instance": "number",
            "name": "string",
            "status": "string",
            "busy": "bool",
            "service": "string",
            "labels": ["string"],
            "size_bytes": "number",
        }]),
    );
}

#[test]
fn keeps_the_fields_of_doctor() {
    assert_keeps(
        &shape(&json_of(&machine(), &["doctor", "--json"])),
        &json!({
            "ok": "bool",
            "checks": [{"level": "string", "message": "string", "fix": "null"}],
        }),
    );
}

#[test]
fn keeps_the_values_of_states() {
    let levels = [Level::Ok, Level::Warn, Level::Fail];
    assert_eq!(json!(levels), json!(["ok", "warn", "fail"]));
    let statuses = [
        GitHubStatus::Online,
        GitHubStatus::Offline,
        GitHubStatus::NotRegistered,
        GitHubStatus::NotConfigured,
        GitHubStatus::Unknown,
    ];
    assert_eq!(
        json!(statuses),
        json!([
            "online",
            "offline",
            "not_registered",
            "not_configured",
            "unknown"
        ])
    );
    let services = [
        ServiceState::Running,
        ServiceState::Exited,
        ServiceState::Stopped,
        ServiceState::NotInstalled,
        ServiceState::Unknown,
    ];
    assert_eq!(
        json!(services),
        json!(["running", "exited", "stopped", "not_installed", "unknown"])
    );
}

#[test]
fn help_fits_every_system_and_several_runners() {
    let machine = Machine::new();
    let all = help(&machine, &["--help"]);
    assert!(!all.contains("one per repo"), "{all}");
    assert!(!all.contains("login service"), "{all}");
}

#[test]
fn help_explains_the_repo_argument() {
    let machine = Machine::new();
    for (usage, _) in COMMANDS.iter().filter(|(usage, _)| usage.contains("REPO")) {
        let (name, argument) = usage.split_once(' ').unwrap();
        let help = help(&machine, &[name, "--help"]);
        let line = help
            .lines()
            .find(|line| line.trim_start().starts_with(argument))
            .unwrap();
        let explanation = line.trim_start().strip_prefix(argument).unwrap();
        assert!(!explanation.trim().is_empty(), "{name}");
    }
}
