use std::fs;

use super::{
    Machine, Outcome, host_name, outcome, runner_entry, services::fake_services_per_runner,
};

pub const TOKEN: &str = "POST /repos/me/App/actions/runners/registration-token";
pub const REMOVAL: &str = "POST /repos/me/App/actions/runners/remove-token";

pub fn name(instance: u32) -> String {
    match instance {
        1 => format!("{}-app", host_name()),
        _ => format!("{}-app-{instance}", host_name()),
    }
}

pub fn on_github(machine: &Machine, runners: &[(u32, &str)]) {
    let entries: Vec<_> = runners
        .iter()
        .map(|(instance, status)| runner_entry(&name(*instance), status))
        .collect();
    machine.github_repo("me/App", true, &entries.join(","));
}

pub fn machine() -> Machine {
    let machine = Machine::new();
    machine.install_app(&format!(
        "log=\"{}/log\"\n{}",
        machine.home().display(),
        config()
    ));
    fake_services_per_runner(&machine);
    machine.tool("scutil", "echo My-Mac");
    machine.github(TOKEN, 201, r#"{"token": "one-time-secret"}"#);
    on_github(&machine, &[(1, "online"), (2, "online"), (3, "online")]);
    machine
}

fn config() -> &'static str {
    r#"if [ "$1" = remove ]; then
  read -r name < agent
  [ ! -e .service ] || { echo 'Uninstall service first'; exit 1; }
  echo "unregister $name $ACTIONS_RUNNER_INPUT_TOKEN" >> "$log"
  exit
fi
while [ "$1" != --name ]; do shift; done
case "$2" in *-3) [ ! -e "$log.refuse" ] || { echo refused; exit 1; } ;; esac
echo "{\"agentName\": \"$2\"}" > .runner
echo "$2" > agent
echo "register $2" >> "$log""#
}

pub fn up(machine: &Machine, arguments: &[&str]) -> Outcome {
    let arguments = [&["up", "me/App"], arguments].concat();
    outcome(
        machine
            .command(&arguments)
            .env("RUNNERPAD_EXPERIMENTAL", "scaling"),
    )
}

pub fn steps(machine: &Machine) -> Vec<String> {
    let log = machine.home().join("log");
    let steps = fs::read_to_string(&log).unwrap_or_default();
    let _ = fs::remove_file(log);
    steps.lines().map(str::to_owned).collect()
}

pub fn machine_with_two() -> Machine {
    let machine = machine();
    let outcome = up(&machine, &["--count", "2"]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.stderr);
    machine.github(REMOVAL, 201, r#"{"token": "removal"}"#);
    steps(&machine);
    machine
}

pub fn step(step: &str, instance: u32) -> String {
    format!("{step} {}", name(instance))
}
