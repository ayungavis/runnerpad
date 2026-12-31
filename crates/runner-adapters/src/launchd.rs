use std::{fs, io, path::PathBuf};

use runner::InstalledRunner;

const RESTART: &str = "  <key>KeepAlive</key>
    <true/>
    <key>ThrottleInterval</key>
    <integer>60</integer>
  ";

pub fn restart_automatically(runner: &InstalledRunner) -> io::Result<()> {
    let file = fs::read_to_string(runner.folder.join(".service"))?;
    let file = PathBuf::from(file.trim());
    let mut service = fs::read_to_string(&file)?;
    let end = service.rfind("</dict>").ok_or(io::ErrorKind::InvalidData)?;
    service.insert_str(end, RESTART);
    fs::write(file, service)
}
