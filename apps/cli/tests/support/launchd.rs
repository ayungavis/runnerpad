use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use super::Machine;

pub const SERVICE_SCRIPT: &str = r#"
echo "$1" >> calls
case "$1" in
  install) echo "/agents/actions.runner.me-App.mac-app.plist" > .service ;;
  start) : > loaded; : > running ;;
  stop) /bin/rm -f loaded running ;;
  uninstall) /bin/rm -f .service ;;
esac
echo "service script: $1""#;

pub fn executable(path: &Path, script: &str) {
    fs::write(path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

pub fn fake_launchctl(machine: &Machine) {
    let folder = machine.folder("me__App");
    let folder = folder.display();
    machine.tool(
        "launchctl",
        &format!(
            "[ \"$*\" = 'list actions.runner.me-App.mac-app' ] || exit 9\n\
             [ -e '{folder}/loaded' ] || exit 113\n\
             [ ! -e '{folder}/running' ] || echo '\"PID\" = 42;'"
        ),
    );
}

pub fn calls(machine: &Machine) -> Vec<String> {
    fs::read_to_string(machine.folder("me__App").join("calls"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}
