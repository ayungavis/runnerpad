use serde_json::json;
use sha2::{Digest, Sha256};

use super::{Machine, script_name};

pub const RELEASE: &str = "/repos/actions/runner/releases/latest";
pub const DOWNLOAD: &str = "/download/app.tar.gz";

pub fn build_name(version: &str) -> String {
    let system = if cfg!(target_os = "macos") {
        "osx"
    } else if cfg!(windows) {
        "win"
    } else {
        "linux"
    };
    let processor = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let format = if cfg!(windows) { "zip" } else { "tar.gz" };
    format!("actions-runner-{system}-{processor}-{version}.{format}")
}

#[cfg(windows)]
pub fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    use std::io::{Cursor, Write};
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, content) in files {
        let options = zip::write::SimpleFileOptions::default();
        archive.start_file(*path, options).unwrap();
        archive.write_all(content.as_bytes()).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

#[cfg(unix)]
pub fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    use flate2::{Compression, write::GzEncoder};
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

pub fn runner_app() -> Vec<u8> {
    let folder = if cfg!(windows) { "" } else { "./" };
    let config = format!("{folder}{}", script_name("config"));
    archive(&[
        (
            &config,
            if cfg!(windows) {
                "@echo off\r\n"
            } else {
                "#!/bin/sh\n"
            },
        ),
        (&format!("{folder}bin/tool"), "tool"),
    ])
}

pub fn digest(content: &[u8]) -> String {
    Sha256::digest(content)
        .iter()
        .fold("sha256:".to_owned(), |hex, byte| {
            hex + &format!("{byte:02x}")
        })
}

pub fn publish(machine: &Machine, version: &str, url: &str, digest: Option<&str>) {
    let release = json!({
        "tag_name": format!("v{version}"),
        "assets": [
            {"name": "actions-runner-linux-x64.tar.gz", "digest": null, "browser_download_url": "x"},
            {"name": build_name(version), "digest": digest, "browser_download_url": url},
        ],
    });
    machine.github(RELEASE, 200, &release.to_string());
}

pub fn publish_app(machine: &Machine, version: &str) {
    let app = runner_app();
    let url = machine.download(DOWNLOAD, &app, 0);
    publish(machine, version, &url, Some(&digest(&app)));
}
