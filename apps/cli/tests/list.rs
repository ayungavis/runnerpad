#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::fs;

use serde_json::{Value, json};
use support::{Machine, outcome, runner_entry, runners_body, runners_path};

fn listed(machine: &Machine) -> Value {
    let outcome = machine.run(&["list", "--json"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    serde_json::from_str(&outcome.stdout).unwrap()
}

#[test]
fn prints_an_empty_array_without_runners() {
    assert_eq!(listed(&Machine::new()), json!([]));
}

#[test]
fn shows_each_runner_with_its_github_state() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.install("me__Lost", "mac-lost");
    fs::create_dir_all(machine.folder("me__Empty")).unwrap();
    fs::create_dir_all(machine.folder("notes")).unwrap();
    fs::write(machine.folder("me__File"), "").unwrap();
    let app = [
        runner_entry("other", "online"),
        runner_entry("mac-app", "offline"),
    ]
    .join(",");
    machine.github_repo("me/App", true, &app);
    machine.github_repo("me/Lost", true, "");

    let runners = listed(&machine);
    let summary: Vec<_> = runners
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["repo"].as_str().unwrap(), r["status"].as_str().unwrap()))
        .collect();
    assert_eq!(
        summary,
        [
            ("me/App", "offline"),
            ("me/Empty", "not_configured"),
            ("me/Lost", "not_registered"),
        ]
    );
    assert_eq!(runners[0]["name"], "mac-app");
    assert_eq!(runners[0]["busy"], false);
    assert_eq!(runners[0]["labels"], json!(["self-hosted", "app"]));
    assert_eq!(runners[0]["service"], "not_installed");
    assert_eq!(runners[2]["busy"], Value::Null);
}

#[test]
fn shows_every_runner_of_a_repo() {
    let machine = Machine::new();
    machine.install("10/me__App", "mac-app-10");
    machine.install("2/me__App", "mac-app-2");
    machine.install("me__App", "mac-app");
    machine.install("me__Other", "mac-other");
    for ignored in [
        "0/me__App",
        "1/me__App",
        "02/me__App",
        "+3/me__App",
        "2/3/me__App",
    ] {
        machine.install(ignored, "ignored");
    }
    fs::write(machine.folder("4"), "").unwrap();
    let app = [
        runner_entry("mac-app", "online"),
        runner_entry("mac-app-2", "offline"),
        runner_entry("mac-app-10", "online"),
    ];
    machine.github_repo("me/App", true, &app.join(","));
    machine.github_repo("me/Other", true, "");

    let runners = listed(&machine);
    let summary: Vec<_> = runners
        .as_array()
        .unwrap()
        .iter()
        .map(|r| json!([r["repo"], r["instance"], r["name"], r["status"]]))
        .collect();
    assert_eq!(
        summary,
        [
            json!(["me/App", 1, "mac-app", "online"]),
            json!(["me/App", 2, "mac-app-2", "offline"]),
            json!(["me/App", 10, "mac-app-10", "online"]),
            json!(["me/Other", 1, "mac-other", "not_registered"]),
        ]
    );
    assert_eq!(machine.requests(&runners_path("me/App", 1)), 1);

    let outcome = machine.run(&["list"]);
    let rows: Vec<_> = outcome.stdout.lines().collect();
    assert!(rows[0].starts_with("me/App  "), "{}", outcome.stdout);
    assert!(rows[1].starts_with("me/App #2  "), "{}", outcome.stdout);
}

#[test]
fn finds_a_runner_beyond_the_first_page() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    let full_page = vec![runner_entry("other", "online"); 100].join(",");
    machine.github(&runners_path("me/App", 1), 200, &runners_body(&full_page));
    let second = runners_body(&runner_entry("mac-app", "online"));
    machine.github(&runners_path("me/App", 2), 200, &second);
    assert_eq!(listed(&machine)[0]["status"], "online");
}

#[test]
fn follows_a_renamed_repo() {
    let machine = Machine::new();
    machine.install("me__Old", "mac-old");
    machine.github(&runners_path("me/Old", 1), 301, "/repositories/1/runners");
    let body = runners_body(&runner_entry("mac-old", "online"));
    machine.github("/repositories/1/runners", 200, &body);
    assert_eq!(listed(&machine)[0]["status"], "online");
}

#[test]
fn reports_disk_use_including_checkouts() {
    let machine = Machine::new();
    let folder = machine.install("me__App", "mac-app");
    machine.github_repo("me/App", true, "");
    let checkout = folder.join("_work/App");
    fs::create_dir_all(&checkout).unwrap();
    fs::write(checkout.join("build"), vec![1; 3_000_000]).unwrap();
    let size = listed(&machine)[0]["size_bytes"].as_u64().unwrap();
    assert!((3_000_000..3_200_000).contains(&size), "{size}");
}

#[test]
fn keeps_going_when_one_repo_fails() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.install("me__Broken", "mac-broken");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "online"));
    machine.github(&runners_path("me/Broken", 1), 503, "{}");
    let outcome = machine.run(&["list"]);
    assert_eq!(outcome.code, Some(0));
    let rows: Vec<_> = outcome.stdout.lines().collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].starts_with("me/App ") && rows[0].contains(" online "));
    assert!(rows[0].contains("service: not_installed") && rows[0].ends_with("[self-hosted,app]"));
    assert!(rows[1].contains(" unknown "));
    assert!(outcome.stderr.contains("me/Broken"), "{}", outcome.stderr);
}

#[test]
fn explains_a_missing_login() {
    let machine = Machine::new();
    let outcome = outcome(machine.command(&["list"]).env_remove("GH_TOKEN"));
    assert_eq!(outcome.code, Some(1));
    assert!(outcome.stderr.contains("GH_TOKEN"), "{}", outcome.stderr);
}

#[cfg(unix)]
#[test]
fn uses_the_github_cli_login() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "online"));
    machine.tool("gh", r#"[ "$*" = "auth token" ] && echo good-token"#);
    let outcome = outcome(machine.command(&["list"]).env("GH_TOKEN", ""));
    assert!(outcome.stdout.contains(" online "), "{}", outcome.stderr);
}

#[test]
fn never_sends_the_token_over_plain_http() {
    let machine = Machine::new();
    let outcome = outcome(
        machine
            .command(&["list"])
            .env("GITHUB_API_URL", "http://127.0.0.1.example.com"),
    );
    assert_eq!(outcome.code, Some(1));
    assert!(outcome.stderr.contains("https"), "{}", outcome.stderr);
}

#[test]
fn wrong_usage_exits_with_2() {
    assert_eq!(Machine::new().run(&["list", "--yaml"]).code, Some(2));
}

#[cfg(target_os = "macos")]
#[test]
fn shows_the_launchd_service_state() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    machine.install_service("me__App");
    machine.github_repo("me/App", true, "");
    for (script, expected) in [
        ("echo '\"PID\" = 42;'", "running"),
        ("echo '\"LastExitStatus\" = 0;'", "exited"),
        ("exit 113", "stopped"),
    ] {
        machine.tool(
            "launchctl",
            &format!("[ \"$*\" = 'list actions.runner.me-App.mac-app' ] || exit 9\n{script}"),
        );
        assert_eq!(listed(&machine)[0]["service"], expected);
    }
}

#[test]
fn a_damaged_runner_config_counts_as_not_configured() {
    let machine = Machine::new();
    let folder = machine.install("me__App", "mac-app");
    fs::write(folder.join(".runner"), "{\"agentName\": ").unwrap();
    let runners = listed(&machine);
    assert_eq!(runners[0]["status"], "not_configured");
    assert_eq!(runners[0]["name"], "");
}

#[cfg(unix)]
#[test]
fn counts_a_hard_linked_file_once() {
    let machine = Machine::new();
    let folder = machine.install("me__App", "mac-app");
    machine.github_repo("me/App", true, "");
    fs::write(folder.join("package"), vec![1; 3_000_000]).unwrap();
    fs::hard_link(folder.join("package"), folder.join("same-package")).unwrap();
    let size = listed(&machine)[0]["size_bytes"].as_u64().unwrap();
    assert!((3_000_000..3_200_000).contains(&size), "{size}");
}

#[cfg(unix)]
#[test]
fn still_lists_a_runner_whose_folder_cannot_be_measured() {
    use std::os::unix::fs::PermissionsExt;
    let machine = Machine::new();
    let locked = machine.install("me__App", "mac-app").join("_work");
    machine.github_repo("me/App", true, &runner_entry("mac-app", "online"));
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let runs_as_root = fs::read_dir(&locked).is_ok();
    let outcome = machine.run(&["list", "--json"]);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    if runs_as_root {
        return;
    }
    let runners: Value = serde_json::from_str(&outcome.stdout).unwrap();
    assert_eq!(runners[0]["status"], "online");
    assert_eq!(runners[0]["size_bytes"], Value::Null);
    assert!(outcome.stderr.contains("me/App: could not measure"));
}

#[test]
fn explains_a_repo_it_cannot_access() {
    let machine = Machine::new();
    machine.install("me__App", "mac-app");
    for status in [403, 404] {
        machine.github(&runners_path("me/App", 1), status, "{}");
        let outcome = machine.run(&["list"]);
        assert!(
            outcome.stderr.contains("you lack admin access"),
            "{status}: {}",
            outcome.stderr
        );
    }
}

#[test]
fn uses_a_folder_in_the_home_directory_by_default() {
    let machine = Machine::new();
    let home = machine.home();
    fs::create_dir_all(home.join(".runnerpad/repos/me__App")).unwrap();
    let outcome = outcome(
        machine
            .command(&["list"])
            .env_remove("RUNNERPAD_HOME")
            .env("HOME", &home)
            .env("USERPROFILE", &home),
    );
    assert!(outcome.stdout.starts_with("me/App "), "{}", outcome.stderr);
}
