#![cfg(unix)]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
};

use support::{
    Machine, executable, outcome, runner_entry, runners_path,
    services::{FakeServices, fake_services},
};

const TOKEN: &str = "POST /repos/me/App/actions/runners/remove-token";

fn log(machine: &Machine) -> PathBuf {
    machine.home().join("log")
}

fn steps(machine: &Machine) -> Vec<String> {
    let steps = fs::read_to_string(log(machine)).unwrap_or_default();
    steps.lines().map(str::to_owned).collect()
}

fn machine() -> Machine {
    let machine = Machine::new();
    let folder = machine.install("me__App", "mac-app");
    let log = log(&machine);
    let log = log.display();
    let fake = FakeServices {
        log: log.to_string(),
        ..FakeServices::default()
    };
    fake_services(&machine, &fake);
    executable(
        &folder.join("config.sh"),
        &format!(
            "[ ! -e .service ] || {{ echo 'Uninstall service first'; exit 1; }}\n\
             echo \"config $* $ACTIONS_RUNNER_INPUT_TOKEN\" >> '{log}'"
        ),
    );
    fs::create_dir_all(folder.join("_work/App")).unwrap();
    machine.github_repo("me/App", true, &runner_entry("mac-app", "online"));
    machine.github(TOKEN, 201, r#"{"token": "one-time-secret"}"#);
    machine
}

fn with_running_service(machine: Machine) -> Machine {
    machine.install_service("me__App");
    for state in ["loaded", "running"] {
        fs::write(machine.folder("me__App").join(state), "").unwrap();
    }
    machine
}

#[test]
fn unregisters_the_runner_and_deletes_only_its_folder() {
    let machine = machine();
    let other = machine.install("me__Other", "mac-other");
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(outcome.stdout, "Removed the runner for me/App\n");
    assert_eq!(steps(&machine), ["config remove one-time-secret"]);
    assert!(!machine.folder("me__App").exists());
    assert!(other.join(".runner").is_file());
}

#[test]
fn changes_nothing_when_github_refuses() {
    let machine = with_running_service(machine());
    machine.github(TOKEN, 403, "{}");
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("runnerpad remove me/App --local"),
        "{}",
        outcome.stderr
    );
    assert_eq!(steps(&machine), [""; 0]);
    assert!(machine.folder("me__App").join("_work/App").is_dir());
}

#[test]
fn stops_and_uninstalls_the_service_before_unregistering() {
    let machine = with_running_service(machine());
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(
        steps(&machine),
        ["stop", "uninstall", "config remove one-time-secret"]
    );
    assert!(!machine.folder("me__App").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn finishes_a_removal_that_stopped_after_the_service_was_uninstalled() {
    let machine = machine();
    machine.install_service("me__App");
    let unit = ".config/systemd/user/actions.runner.me-App.mac-app.service";
    fs::remove_file(machine.user_home().join(unit)).unwrap();
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(steps(&machine), ["config remove one-time-secret"]);
    assert!(!machine.folder("me__App").exists());
}

fn assert_kept(machine: &Machine) {
    let folder = machine.folder("me__App");
    assert!(folder.join(".runner").is_file());
    assert!(folder.join("_work/App").is_dir());
}

#[test]
fn deletes_nothing_when_the_service_does_not_stop() {
    let machine = with_running_service(machine());
    let fake = FakeServices {
        stop: ":",
        log: "/dev/null".to_owned(),
        ..FakeServices::default()
    };
    fake_services(&machine, &fake);
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("could not stop"),
        "{}",
        outcome.stderr
    );
    assert_eq!(steps(&machine), [""; 0]);
    assert_kept(&machine);
}

#[test]
fn deletes_nothing_when_unregistering_fails() {
    let machine = machine();
    let config = machine.folder("me__App").join("config.sh");
    executable(&config, "echo 'cannot connect'; exit 1");
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(1), "{}", outcome.stdout);
    assert!(
        outcome.stderr.contains("cannot connect"),
        "{}",
        outcome.stderr
    );
    assert!(
        outcome.stderr.contains("could not unregister"),
        "{}",
        outcome.stderr
    );
    assert_kept(&machine);
}

#[test]
fn refuses_while_a_job_is_running() {
    let machine = with_running_service(machine());
    let busy = runner_entry("mac-app", "online").replace("\"busy\": false", "\"busy\": true");
    machine.github_repo("me/App", true, &busy);
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(1), "{}", outcome.stdout);
    assert!(
        outcome.stderr.contains("is running a job"),
        "{}",
        outcome.stderr
    );
    assert_eq!(steps(&machine), [""; 0]);
    assert_eq!(machine.requests(TOKEN), 0);
    assert_kept(&machine);
}

#[test]
fn needs_no_token_when_github_no_longer_knows_the_runner() {
    let machine = with_running_service(machine());
    machine.github_repo("me/App", true, "");
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(steps(&machine), ["stop", "uninstall"]);
    assert_eq!(machine.requests(TOKEN), 0);
    assert!(!machine.folder("me__App").exists());
}

#[test]
fn clears_an_unfinished_folder() {
    let machine = machine();
    fs::remove_file(machine.folder("me__App").join(".runner")).unwrap();
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(steps(&machine), [""; 0]);
    assert!(!machine.folder("me__App").exists());
}

#[test]
fn local_removal_never_contacts_github() {
    let machine = with_running_service(machine());
    let outcome = outcome(
        machine
            .command(&["remove", "me/App", "--local"])
            .env_remove("GH_TOKEN"),
    );
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(steps(&machine), ["stop", "uninstall"]);
    assert_eq!(machine.requests(&runners_path("me/App", 1)), 0);
    assert!(!machine.folder("me__App").exists());
    assert!(
        outcome.stderr.contains("may still list"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn never_follows_links_out_of_the_folder() {
    let machine = machine();
    let precious = machine.home().join("precious");
    fs::create_dir(&precious).unwrap();
    fs::write(precious.join("photo"), "mine").unwrap();
    let work = machine.folder("me__App").join("_work");
    symlink(&precious, work.join("folder-link")).unwrap();
    symlink(precious.join("photo"), work.join("file-link")).unwrap();
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(!machine.folder("me__App").exists());
    assert_eq!(fs::read_to_string(precious.join("photo")).unwrap(), "mine");
}

#[test]
fn deletes_read_only_folders_that_jobs_leave_behind() {
    let machine = machine();
    let cache = machine.folder("me__App").join("_work/App/go/mod");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("file"), "").unwrap();
    for folder in [cache.as_path(), cache.parent().unwrap()] {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o500)).unwrap();
    }
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(!machine.folder("me__App").exists());
}

#[test]
fn a_failed_delete_can_be_repeated() {
    let machine = with_running_service(machine());
    let locked = machine.home().join("repos");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
    let failed = machine.run(&["remove", "me/App"]);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(failed.code, Some(1), "{}", failed.stdout);
    assert!(
        failed.stderr.contains("could not delete"),
        "{}",
        failed.stderr
    );

    let repeated = machine.run(&["remove", "me/App"]);
    assert_eq!(repeated.code, Some(0), "{}", repeated.stderr);
    assert!(!machine.folder("me__App").exists());
}

#[test]
fn stops_while_another_command_is_changing_runners() {
    let machine = with_running_service(machine());
    let lock = fs::File::create(machine.home().join(".lock")).unwrap();
    lock.lock().unwrap();
    for arguments in [&["remove", "me/App"][..], &["remove", "me/App", "--local"]] {
        let outcome = machine.run(arguments);
        assert_eq!(outcome.code, Some(1), "{arguments:?}");
        assert!(
            outcome.stderr.contains("another runnerpad command"),
            "{}",
            outcome.stderr
        );
    }
    assert_eq!(steps(&machine), [""; 0]);
    assert_kept(&machine);
}

#[test]
fn names_a_missing_runner() {
    let outcome = machine().run(&["remove", "me/Gone"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("no runner for me/Gone"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn changes_nothing_when_github_is_unreachable() {
    let machine = with_running_service(machine());
    machine.github(&runners_path("me/App", 1), 503, "{}");
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(1), "{}", outcome.stdout);
    assert_eq!(steps(&machine), [""; 0]);
    assert_kept(&machine);
}

#[test]
fn unregisters_an_offline_runner_too() {
    let machine = machine();
    machine.github_repo("me/App", true, &runner_entry("mac-app", "offline"));
    let outcome = machine.run(&["remove", "me/App"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(steps(&machine), ["config remove one-time-secret"]);
}
