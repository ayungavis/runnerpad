#![cfg(windows)]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
};

use support::{Machine, executable, runner_entry};

const TOKEN: &str = "POST /repos/me/App/actions/runners/remove-token";

fn machine() -> Machine {
    let machine = Machine::new();
    let folder = machine.install("me__App", "pc-app");
    let log = machine.home().join("log");
    let script = format!(
        "if exist .service exit 1\necho %* %ACTIONS_RUNNER_INPUT_TOKEN%>>\"{}\"",
        log.display()
    );
    executable(&folder.join("config.cmd"), &script);
    machine.github_repo("me/App", true, &runner_entry("pc-app", "offline"));
    machine.github(TOKEN, 201, r#"{"token": "one-time-secret"}"#);
    machine
}

fn add_files(machine: &Machine) -> (PathBuf, PathBuf) {
    let work = machine.folder("me__App").join("_work");
    let app = work.join("App");
    fs::create_dir_all(&app).unwrap();
    let object = app.join("object");
    fs::write(&object, vec![1; 3_000_000]).unwrap();
    let mut permissions = fs::metadata(&object).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&object, permissions).unwrap();
    let precious = machine.home().join("precious");
    fs::create_dir(&precious).unwrap();
    fs::write(precious.join("photo"), "mine").unwrap();
    link(&app.join("link"), &precious);
    link(&work.join("link"), &precious);
    (work, precious)
}

fn link(from: &Path, to: &Path) {
    let output = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(from)
        .arg(to)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn remove_unregisters_the_runner_and_deletes_only_its_folder() {
    let machine = machine();
    let (_, precious) = add_files(&machine);
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(outcome.stdout, "Removed the runner for me/App\n");
    let log = fs::read_to_string(machine.home().join("log")).unwrap();
    assert_eq!(log.trim(), "remove one-time-secret");
    assert!(!machine.folder("me__App").exists());
    assert_eq!(fs::read_to_string(precious.join("photo")).unwrap(), "mine");
}

#[test]
fn remove_keeps_the_runner_when_unregistering_fails() {
    let machine = machine();
    let (work, _) = add_files(&machine);
    let config = machine.folder("me__App").join("config.cmd");
    executable(&config, "echo cannot connect\nexit 1");
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("could not unregister"),
        "{}",
        outcome.stderr
    );
    assert!(work.join("App/object").is_file());
}

#[test]
fn clean_deletes_read_only_files_but_never_follows_links() {
    let machine = machine();
    let (work, precious) = add_files(&machine);
    let outcome = machine.run(&["clean", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(outcome.stdout.contains("freed 3 MB"), "{}", outcome.stdout);
    assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
    assert_eq!(fs::read_to_string(precious.join("photo")).unwrap(), "mine");
}

#[test]
fn clean_can_be_repeated_after_a_file_was_in_use() {
    let machine = machine();
    let (work, _) = add_files(&machine);
    let in_use = File::open(work.join("App/object")).unwrap();
    let outcome = machine.run(&["clean", "me/App"]);
    assert_eq!(outcome.code, Some(1), "{}", outcome.stdout);
    assert!(
        outcome.stderr.contains("me/App: could not clean"),
        "{}",
        outcome.stderr
    );
    assert!(
        outcome.stderr.contains("close programs that use"),
        "{}",
        outcome.stderr
    );
    drop(in_use);
    let outcome = machine.run(&["clean", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
}
