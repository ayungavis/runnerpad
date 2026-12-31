use std::{fs, io, path::PathBuf};

use runner::InstalledRunner;

const RESTART: &str = "  <key>KeepAlive</key>
    <true/>
    <key>ThrottleInterval</key>
    <integer>60</integer>
  ";

pub fn restart_automatically(runner: &InstalledRunner) -> io::Result<()> {
    let file = service_file(runner)?;
    let mut service = fs::read_to_string(&file)?;
    let end = service.rfind("</dict>").ok_or(io::ErrorKind::InvalidData)?;
    service.insert_str(end, RESTART);
    fs::write(file, service)
}

pub fn never_restarts(runner: &InstalledRunner) -> bool {
    service_file(runner)
        .and_then(fs::read_to_string)
        .is_ok_and(|service| !service.contains("<key>KeepAlive</key>"))
}

fn service_file(runner: &InstalledRunner) -> io::Result<PathBuf> {
    let file = fs::read_to_string(runner.folder.join(".service"))?;
    Ok(PathBuf::from(file.trim()))
}
