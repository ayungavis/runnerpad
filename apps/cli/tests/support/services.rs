use std::{
    fs,
    path::{Path, PathBuf},
};

use super::{Machine, executable};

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

fn write_plist(service: &str) -> String {
    format!(
        "agents=\"$HOME/Library/LaunchAgents\"; /bin/mkdir -p \"$agents\"\n\
         echo '<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\">\n\
           <dict>\n\
             <key>EnvironmentVariables</key>\n\
             <dict>\n\
               <key>ACTIONS_RUNNER_SVC</key>\n\
               <string>1</string>\n\
             </dict>\n\
           </dict>\n\
         </plist>' > \"$agents/{service}.plist\"\n\
         echo \"$agents/{service}.plist\" > .service"
    )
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
    pub log: String,
}

impl Default for FakeServices {
    fn default() -> Self {
        Self {
            install: ":",
            start: ": > loaded; : > running",
            stop: "/bin/rm -f loaded running",
            log: "calls".to_owned(),
        }
    }
}

pub fn fake_services(machine: &Machine, fake: &FakeServices) {
    fake_services_in(machine, fake, &machine.folder("me__App"));
}

pub fn fake_services_in(machine: &Machine, fake: &FakeServices, app: &Path) {
    if cfg!(target_os = "linux") {
        fake_systemd(machine, fake);
        return;
    }
    let script = format!(
        "echo \"$1\" >> '{}'\n\
         case \"$1\" in\n\
         install) {}; {} ;;\n\
         start) {} ;;\n\
         stop) {} ;;\n\
         uninstall) /bin/rm -f .service ;;\n\
         esac\n\
         echo \"service script: $1\"",
        fake.log,
        fake.install,
        write_plist("actions.runner.me-App.mac-app"),
        fake.start,
        fake.stop
    );
    executable(&app.join("svc.sh"), &script);
    fake_launchctl(machine);
}

pub fn fake_services_per_runner(machine: &Machine) {
    let home = machine.home();
    let running = home.join("running");
    fs::create_dir_all(&running).unwrap();
    let (home, running) = (home.display(), running.display());
    if cfg!(target_os = "macos") {
        let script = format!(
            "read -r name < agent\n\
             echo \"$1 $name\" >> '{home}/log'\n\
             case \"$1\" in\n\
             install) {} ;;\n\
             start) : > '{running}'/\"$name\"; [ ! -e '{home}/on-start' ] || '{home}/on-start' ;;\n\
             stop) /bin/rm -f '{running}'/\"$name\" ;;\n\
             uninstall) /bin/rm -f .service ;;\n\
             esac",
            write_plist("$name")
        );
        executable(&machine.home().join("dist/2.339.1/svc.sh"), &script);
        machine.tool(
            "launchctl",
            &format!("[ -e '{running}'/\"$2\" ] || exit 113\necho '\"PID\" = 42;'"),
        );
        return;
    }
    let script = format!(
        "shift\n\
         unit=\"$HOME/.config/systemd/user/$2\"\n\
         name=${{2#actions.runner.me-App.}}\n\
         name=${{name%.service}}\n\
         case \"$1\" in\n\
         show)\n\
           [ -e \"$unit\" ] && echo LoadState=loaded || echo LoadState=not-found\n\
           [ -e '{running}'/\"$name\" ] && echo ActiveState=active || echo ActiveState=inactive\n\
           /bin/grep -qs Restart=always \"$unit.loaded\" && echo Restart=always || echo Restart=no ;;\n\
         enable) echo \"install $name\" >> '{home}/log'; /bin/cp \"$unit\" \"$unit.loaded\" ;;\n\
         daemon-reload)\n\
           for unit in \"$HOME\"/.config/systemd/user/*.service; do\n\
             [ ! -e \"$unit\" ] || /bin/cp \"$unit\" \"$unit.loaded\"\n\
           done ;;\n\
         start) echo \"start $name\" >> '{home}/log'; : > '{running}'/\"$name\"
           [ ! -e '{home}/on-start' ] || '{home}/on-start' ;;\n\
         stop) echo \"stop $name\" >> '{home}/log'; /bin/rm -f '{running}'/\"$name\" ;;\n\
         disable) echo \"uninstall $name\" >> '{home}/log' ;;\n\
         esac"
    );
    machine.tool("systemctl", &script);
    machine.tool("loginctl", "echo Linger=yes");
}

pub fn service_file(machine: &Machine, agent_name: &str) -> PathBuf {
    if cfg!(target_os = "macos") {
        let agents = machine.user_home().join("Library/LaunchAgents");
        return agents.join(format!("{agent_name}.plist"));
    }
    let unit = format!("actions.runner.me-App.{agent_name}.service");
    machine.units().join(unit)
}

fn loaded_file(machine: &Machine, agent_name: &str) -> PathBuf {
    let file = service_file(machine, agent_name);
    if cfg!(target_os = "macos") {
        file
    } else {
        file.with_extension("service.loaded")
    }
}

pub fn made_by_an_older_version(machine: &Machine, agent_name: &str) {
    let file = service_file(machine, agent_name);
    let service = fs::read_to_string(&file).unwrap();
    let old = if cfg!(target_os = "macos") {
        let (before, rest) = service.split_once("<key>KeepAlive</key>").unwrap();
        let (_, after) = rest.split_once("</integer>").unwrap();
        format!("{before}{after}")
    } else {
        service.replace("Restart=always\nRestartSec=60\n", "")
    };
    assert_ne!(old, service);
    fs::write(&file, &old).unwrap();
    fs::write(loaded_file(machine, agent_name), old).unwrap();
}

pub fn restarts_by_itself(machine: &Machine, agent_name: &str) -> bool {
    let service = fs::read_to_string(loaded_file(machine, agent_name)).unwrap();
    service.contains("<key>KeepAlive</key>") || service.contains("Restart=always")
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
         enable) echo install >> '{log}'; {}; echo 'service script: install' ;;\n\
         start) echo start >> '{log}'; [ -e \"$unit\" ] || exit 5; {} ;;\n\
         stop) echo stop >> '{log}'; [ ! -e running ] || {{\n{}\n}} ;;\n\
         reset-failed) [ -e running ] || /bin/rm -f loaded ;;\n\
         disable) echo uninstall >> '{log}'; [ -e \"$unit\" ] || exit 1 ;;\n\
         esac",
        machine.folder("me__App").display(),
        fake.install,
        fake.start,
        fake.stop,
        log = fake.log
    );
    machine.tool("systemctl", &script);
    machine.tool("loginctl", "echo Linger=yes");
}

#[cfg(target_os = "linux")]
pub fn healthy_linux(machine: &Machine) {
    machine.tool(
        "systemctl",
        "echo LoadState=not-found; echo ActiveState=inactive",
    );
    machine.tool("loginctl", "echo Linger=yes");
    machine.tool(
        "ldconfig",
        "echo '\tlibicuuc.so.74 => /lib/x'; echo '\tlibssl.so.3 => /lib/y'",
    );
}

#[cfg(target_os = "linux")]
pub fn user_id() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").unwrap().uid()
}
