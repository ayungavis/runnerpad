#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::{fs, path::PathBuf};

use support::{
    Machine,
    release::{DOWNLOAD, RELEASE, archive, build_name, digest, publish, publish_app, runner_app},
    script_name,
};

fn dist(machine: &Machine) -> PathBuf {
    machine.home().join("dist")
}

fn current_app(machine: &Machine) -> PathBuf {
    let current = dist(machine).join("current");
    let version = if cfg!(windows) {
        fs::read_to_string(current).unwrap().into()
    } else {
        fs::read_link(current).unwrap()
    };
    assert!(version.is_relative());
    dist(machine).join(version)
}

#[test]
fn installs_the_newest_runner_app() {
    let machine = Machine::new();
    publish_app(&machine, "2.339.1");
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(outcome.stdout.contains("Runner app 2.339.1 is ready"));
    let current = current_app(&machine);
    assert_eq!(current, dist(&machine).join("2.339.1"));
    let config = fs::metadata(current.join(script_name("config"))).unwrap();
    assert!(config.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(config.permissions().mode() & 0o777, 0o755);
    }
    assert_eq!(
        fs::read_to_string(current.join("bin/tool")).unwrap(),
        "tool"
    );
}

#[test]
fn does_not_download_an_installed_version_again() {
    let machine = Machine::new();
    publish_app(&machine, "2.339.1");
    assert!(machine.run(&["update"]).stderr.contains("Downloading"));
    machine.github(DOWNLOAD, 500, "");
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.stderr, "");
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(outcome.stdout.contains("Runner app 2.339.1 is ready"));
}

#[test]
fn switches_to_a_newer_version_and_keeps_the_old_one() {
    let machine = Machine::new();
    publish_app(&machine, "2.338.2");
    machine.run(&["update"]);
    publish_app(&machine, "2.339.1");
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert_eq!(current_app(&machine), dist(&machine).join("2.339.1"));
    let old = dist(&machine).join("2.338.2");
    assert!(old.join(script_name("config")).is_file());
}

#[test]
fn restores_a_missing_current_link() {
    let machine = Machine::new();
    publish_app(&machine, "2.339.1");
    machine.run(&["update"]);
    fs::remove_file(dist(&machine).join("current")).unwrap();
    machine.run(&["update"]);
    assert!(current_app(&machine).join(script_name("config")).is_file());
}

fn assert_nothing_installed(machine: &Machine) {
    let left: Vec<_> = fs::read_dir(dist(machine))
        .map(|entries| entries.map(|entry| entry.unwrap().file_name()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn refuses_a_download_with_the_wrong_checksum() {
    let machine = Machine::new();
    let url = machine.download(DOWNLOAD, &runner_app(), 0);
    publish(&machine, "2.339.1", &url, Some(&digest(b"something else")));
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("checksum mismatch"),
        "{}",
        outcome.stderr
    );
    assert_nothing_installed(&machine);
}

#[test]
fn refuses_a_release_without_a_checksum() {
    let machine = Machine::new();
    let url = machine.download(DOWNLOAD, &runner_app(), 0);
    publish(&machine, "2.339.1", &url, None);
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("no published checksum"),
        "{}",
        outcome.stderr
    );
    assert!(!dist(&machine).exists());
}

#[test]
fn repeats_a_download_that_breaks_off() {
    let machine = Machine::new();
    let app = runner_app();
    let url = machine.download(DOWNLOAD, &app[..app.len() / 2], app.len() / 2);
    machine.github_then(DOWNLOAD, 503, "");
    machine.github_then(DOWNLOAD, 200, &app);
    publish(&machine, "2.339.1", &url, Some(&digest(&app)));
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(current_app(&machine).join(script_name("config")).is_file());
}

#[test]
fn recovers_from_an_interrupted_download() {
    let machine = Machine::new();
    let app = runner_app();
    let url = machine.download(DOWNLOAD, &app[..app.len() / 2], app.len() / 2);
    publish(&machine, "2.339.1", &url, Some(&digest(&app)));
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("could not download"),
        "{}",
        outcome.stderr
    );
    assert_nothing_installed(&machine);

    machine.download(DOWNLOAD, &app, 0);
    assert_eq!(machine.run(&["update"]).code, Some(0));
}

#[test]
fn replaces_a_half_unpacked_app() {
    let machine = Machine::new();
    fs::create_dir_all(dist(&machine).join("2.339.1/bin")).unwrap();
    fs::create_dir_all(dist(&machine).join(".download/app/old")).unwrap();
    publish_app(&machine, "2.339.1");
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(current_app(&machine).join(script_name("config")).is_file());
    assert!(!current_app(&machine).join("old").exists());
}

fn update_from(machine: &Machine, app: &[u8]) -> support::Outcome {
    let url = machine.download(DOWNLOAD, app, 0);
    publish(machine, "2.339.1", &url, Some(&digest(app)));
    machine.run(&["update"])
}

#[test]
fn refuses_an_archive_that_writes_outside_its_folder() {
    let machine = Machine::new();
    let app = archive(&[(&script_name("config"), ""), ("../../escaped", "bad")]);
    let outcome = update_from(&machine, &app);
    assert_eq!(outcome.code, Some(1));
    assert!(outcome.stderr.contains("unsafe path"), "{}", outcome.stderr);
    assert!(!dist(&machine).join("escaped").exists());
    assert_nothing_installed(&machine);
}

#[test]
fn refuses_an_archive_without_the_runner_app() {
    let machine = Machine::new();
    let outcome = update_from(&machine, &archive(&[("readme", "hello")]));
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("is not a runner app"),
        "{}",
        outcome.stderr
    );
    assert_nothing_installed(&machine);
}

#[test]
fn refuses_a_version_that_is_not_a_number() {
    let machine = Machine::new();
    for version in ["../../outside", "", "2.x", "2..1"] {
        publish_app(&machine, version);
        let outcome = machine.run(&["update"]);
        assert_eq!(outcome.code, Some(1), "{version:?}");
        assert!(
            outcome.stderr.contains("unexpected version"),
            "{}",
            outcome.stderr
        );
        assert!(!dist(&machine).exists());
    }
}

#[test]
fn refuses_to_download_over_plain_http() {
    let machine = Machine::new();
    let url = "http://127.0.0.1.example.com/app.tar.gz";
    publish(&machine, "2.339.1", url, Some(&digest(b"")));
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("must use https"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn stops_while_another_command_is_changing_runners() {
    let machine = Machine::new();
    publish_app(&machine, "2.339.1");
    fs::create_dir_all(machine.home()).unwrap();
    let lock = fs::File::create(machine.home().join(".lock")).unwrap();
    lock.lock().unwrap();
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("another runnerpad command"),
        "{}",
        outcome.stderr
    );
    assert!(!dist(&machine).exists());

    drop(lock);
    assert_eq!(machine.run(&["update"]).code, Some(0));
}

#[test]
fn explains_a_release_without_a_build_for_this_machine() {
    let machine = Machine::new();
    machine.github(RELEASE, 200, r#"{"tag_name": "v2.339.1", "assets": []}"#);
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains(&build_name("2.339.1")),
        "{}",
        outcome.stderr
    );
}

#[test]
fn explains_a_runner_folder_it_cannot_write_to() {
    let machine = Machine::new();
    fs::write(machine.home(), "a file, not a folder").unwrap();
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.stderr.contains("check that you can write to"),
        "{}",
        outcome.stderr
    );
    assert!(!outcome.stderr.contains("other command"));
}
