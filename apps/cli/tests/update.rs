#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used, reason = "test helpers may fail loudly")]

mod support;

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use flate2::{Compression, write::GzEncoder};
use serde_json::json;
use sha2::{Digest, Sha256};
use support::Machine;

const RELEASE: &str = "/repos/actions/runner/releases/latest";
const DOWNLOAD: &str = "/download/app.tar.gz";

fn build_name(version: &str) -> String {
    let build = if cfg!(target_arch = "aarch64") {
        "osx-arm64"
    } else {
        "osx-x64"
    };
    format!("actions-runner-{build}-{version}.tar.gz")
}

fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    for (path, content) in files {
        let mut header = tar::Header::new_gnu();
        header.as_old_mut().name[..path.len()].copy_from_slice(path.as_bytes());
        header.set_size(content.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        archive.append(&header, content.as_bytes()).unwrap();
    }
    archive.into_inner().unwrap().finish().unwrap()
}

fn runner_app() -> Vec<u8> {
    archive(&[("./config.sh", "#!/bin/sh\n"), ("./bin/tool", "tool")])
}

fn digest(content: &[u8]) -> String {
    Sha256::digest(content)
        .iter()
        .fold("sha256:".to_owned(), |hex, byte| {
            hex + &format!("{byte:02x}")
        })
}

fn publish(machine: &Machine, version: &str, url: &str, digest: Option<&str>) {
    let release = json!({
        "tag_name": format!("v{version}"),
        "assets": [
            {"name": "actions-runner-linux-x64.tar.gz", "digest": null, "browser_download_url": "x"},
            {"name": build_name(version), "digest": digest, "browser_download_url": url},
        ],
    });
    machine.github(RELEASE, 200, &release.to_string());
}

fn publish_app(machine: &Machine, version: &str) {
    let app = runner_app();
    let url = machine.download(DOWNLOAD, &app, 0);
    publish(machine, version, &url, Some(&digest(&app)));
}

fn dist(machine: &Machine) -> PathBuf {
    machine.home().join("dist")
}

#[test]
fn installs_the_newest_runner_app() {
    let machine = Machine::new();
    publish_app(&machine, "2.339.1");
    let outcome = machine.run(&["update"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    assert!(outcome.stdout.contains("Runner app 2.339.1 is ready"));
    let current = dist(&machine).join("current");
    assert_eq!(fs::read_link(&current).unwrap(), PathBuf::from("2.339.1"));
    let config = fs::metadata(current.join("config.sh")).unwrap();
    assert_eq!(config.permissions().mode() & 0o777, 0o755);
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
    let current = fs::read_link(dist(&machine).join("current")).unwrap();
    assert_eq!(current, PathBuf::from("2.339.1"));
    assert!(dist(&machine).join("2.338.2/config.sh").is_file());
}

#[test]
fn restores_a_missing_current_link() {
    let machine = Machine::new();
    publish_app(&machine, "2.339.1");
    machine.run(&["update"]);
    fs::remove_file(dist(&machine).join("current")).unwrap();
    machine.run(&["update"]);
    assert!(dist(&machine).join("current/config.sh").is_file());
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
    assert!(dist(&machine).join("current/config.sh").is_file());
    assert!(!dist(&machine).join("current/old").exists());
}

fn update_from(machine: &Machine, app: &[u8]) -> support::Outcome {
    let url = machine.download(DOWNLOAD, app, 0);
    publish(machine, "2.339.1", &url, Some(&digest(app)));
    machine.run(&["update"])
}

#[test]
fn refuses_an_archive_that_writes_outside_its_folder() {
    let machine = Machine::new();
    let app = archive(&[("./config.sh", ""), ("../../escaped", "bad")]);
    let outcome = update_from(&machine, &app);
    assert_eq!(outcome.code, Some(1));
    assert!(outcome.stderr.contains("unsafe path"), "{}", outcome.stderr);
    assert!(!dist(&machine).join("escaped").exists());
    assert_nothing_installed(&machine);
}

#[test]
fn refuses_an_archive_without_the_runner_app() {
    let machine = Machine::new();
    let outcome = update_from(&machine, &archive(&[("./readme", "hello")]));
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
fn explains_a_release_without_a_build_for_this_mac() {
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
