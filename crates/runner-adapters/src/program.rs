use std::{
    fmt::Display,
    io::{self, BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
};

use secrecy::{ExposeSecret, SecretString};

use crate::UnfinishedStep;

const LOGGED_CHARACTERS: usize = 100;

static IS_VERBOSE: AtomicBool = AtomicBool::new(false);

pub fn be_verbose() {
    IS_VERBOSE.store(true, Ordering::Relaxed);
}

#[must_use]
pub fn is_verbose() -> bool {
    IS_VERBOSE.load(Ordering::Relaxed)
}

pub(crate) fn log(text: impl Display) {
    if is_verbose() {
        let _ = writeln!(io::stderr(), "{text}");
    }
}

#[derive(Debug)]
pub(crate) enum Ran {
    Well,
    Failed { output: String },
}

pub(crate) fn run(mut command: Command, secret: Option<&SecretString>) -> io::Result<Ran> {
    let _step = UnfinishedStep::begin();
    log(describe(&command));
    keep_interrupts_away(&mut command);
    let (output, writer) = io::pipe()?;
    command
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer);
    let mut child = command.spawn()?;
    drop(command);
    let mut shown = String::new();
    let mut output = BufReader::new(output);
    let mut line = Vec::new();
    while output.read_until(b'\n', &mut line)? > 0 {
        let mut text = String::from_utf8_lossy(&line).into_owned();
        if let Some(secret) = secret {
            text = text.replace(secret.expose_secret(), "***");
        }
        log(text.trim_end());
        shown.push_str(&text);
        line.clear();
    }
    if child.wait()?.success() {
        Ok(Ran::Well)
    } else {
        Ok(Ran::Failed { output: shown })
    }
}

fn describe(command: &Command) -> String {
    let words = [command.get_program()]
        .into_iter()
        .chain(command.get_args());
    let words: Vec<_> = words.map(|word| word.to_string_lossy()).collect();
    let line = words.join(" ");
    let first_line = line.lines().next().unwrap_or_default();
    format!(
        "run: {}",
        first_line
            .chars()
            .take(LOGGED_CHARACTERS)
            .collect::<String>()
    )
}

#[cfg(unix)]
fn keep_interrupts_away(command: &mut Command) {
    std::os::unix::process::CommandExt::process_group(command, 0);
}

#[cfg(windows)]
fn keep_interrupts_away(command: &mut Command) {
    const NEW_PROCESS_GROUP: u32 = 0x200;
    std::os::windows::process::CommandExt::creation_flags(command, NEW_PROCESS_GROUP);
}
