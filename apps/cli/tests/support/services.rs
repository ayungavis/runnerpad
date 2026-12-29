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

pub struct FakeServices {
    pub install: &'static str,
    pub start: &'static str,
    pub stop: &'static str,
}

impl Default for FakeServices {
    fn default() -> Self {
        Self {
            install: ":",
            start: ": > loaded; : > running",
            stop: "/bin/rm -f loaded running",
        }
    }
}

pub fn fake_services(machine: &Machine, fake: &FakeServices) {
    if cfg!(target_os = "linux") {
        fake_systemd(machine, fake);
    } else {
        let script = format!(
            "echo \"$1\" >> calls\n\
             case \"$1\" in\n\
             install) {}; echo /agents/actions.runner.me-App.mac-app.plist > .service ;;\n\
             start) {} ;;\n\
             stop) {} ;;\n\
             esac\n\
             echo \"service script: $1\"",
            fake.install, fake.start, fake.stop
        );
        executable(&machine.folder("me__App").join("svc.sh"), &script);
        fake_launchctl(machine);
    }
}

fn fake_systemd(machine: &Machine, fake: &FakeServices) {
    let script = format!(
        "[ \"$1\" = --user ] || exit 9\n\
         shift\n\
         [ \"$1\" != show-environment ] || exit 0\n\
         cd '{}' || exit 9\n\
         unit=\"$HOME/.config/systemd/user/actions.runner.me-App.mac-app.service\"\n\
         case \"$1\" in\n\
         show)\n\
           [ -e \"$unit\" ] && echo LoadState=loaded || echo LoadState=not-found\n\
           if [ -e running ]; then echo ActiveState=active\n\
           elif [ -e loaded ]; then echo ActiveState=failed\n\
           else echo ActiveState=inactive; fi ;;\n\
         enable) echo install >> calls; {}; echo 'service script: install' ;;\n\
         start) echo start >> calls; [ -e \"$unit\" ] || exit 5; {} ;;\n\
         stop) echo stop >> calls; [ ! -e running ] || {{\n{}\n}} ;;\n\
         reset-failed) [ -e running ] || /bin/rm -f loaded ;;\n\
         esac",
        machine.folder("me__App").display(),
        fake.install,
        fake.start,
        fake.stop
    );
    machine.tool("systemctl", &script);
    machine.tool("loginctl", "echo Linger=yes");
}
