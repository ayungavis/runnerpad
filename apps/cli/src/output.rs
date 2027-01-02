use std::{
    error::Error,
    fmt::Display,
    io::{self, IsTerminal, Write},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

use anstyle::{AnsiColor, Style};
use runner::Fix;
use runner_adapters::is_verbose;
use serde::Serialize;

use crate::error::CliError;

static IS_QUIET: AtomicBool = AtomicBool::new(false);
static UNFINISHED_LINE: AtomicUsize = AtomicUsize::new(0);

#[derive(Serialize)]
struct Failure<'a> {
    error: Problem<'a>,
}

#[derive(Serialize)]
struct Problem<'a> {
    code: &'a str,
    message: String,
    #[serde(flatten)]
    fix: Fix,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Caution,
    Bad,
    Heading,
}

pub fn toned(text: impl Display, tone: Tone) -> String {
    let style = match tone {
        Tone::Good => AnsiColor::Green.on_default(),
        Tone::Caution => AnsiColor::Yellow.on_default(),
        Tone::Bad => AnsiColor::Red.on_default(),
        Tone::Heading => Style::new().bold(),
    };
    format!("{style}{text}{style:#}")
}

pub fn be_quiet() {
    IS_QUIET.store(true, Ordering::Relaxed);
}

pub fn result(text: impl Display) -> io::Result<()> {
    write(anstream::stdout().lock(), &text)
}

pub fn message(text: impl Display) -> io::Result<()> {
    if IS_QUIET.load(Ordering::Relaxed) {
        return Ok(());
    }
    problem(text)
}

pub fn warning(text: impl Display) -> io::Result<()> {
    problem(format_args!("{} {text}", toned("warning:", Tone::Caution)))
}

pub fn begin(text: impl Display) -> io::Result<()> {
    if replaces_lines() {
        update(text)
    } else {
        Ok(())
    }
}

pub fn begin_slow(text: impl Display) -> io::Result<()> {
    if replaces_lines() {
        update(text)
    } else {
        message(format_args!("  ..  {text}"))
    }
}

pub fn update(text: impl Display) -> io::Result<()> {
    if !replaces_lines() {
        return Ok(());
    }
    let line = format!("  ..  {text}");
    let length = line.chars().count();
    let previous = UNFINISHED_LINE.swap(length, Ordering::Relaxed);
    let mut stderr = io::stderr().lock();
    ignore_closed_pipe(
        stderr
            .write_all(over(previous, &line).as_bytes())
            .and_then(|()| stderr.flush()),
    )
}

pub fn done(text: impl Display) -> io::Result<()> {
    message(format_args!("  {}  {text}", toned("ok", Tone::Good)))
}

pub fn json(value: &impl Serialize) -> io::Result<()> {
    write(io::stdout().lock(), &serde_json::to_string(value)?)
}

pub fn failure(error: &CliError, as_json: bool) -> io::Result<()> {
    if let CliError::ProblemsFound(_) = error {
        return problem(error);
    }
    let fix = error.fix();
    let text = with_causes(error);
    let output = error.output().map(without_noise);
    let output = output.filter(|output| !output.is_empty());
    let shown = output.as_ref().map_or_else(String::new, |output| {
        format!("\n  output:\n    {}", output.replace('\n', "\n    "))
    });
    problem(format_args!(
        "{} {text}{shown}\n  {} {}",
        toned("error:", Tone::Bad),
        toned("fix:", Tone::Heading),
        fix.text
    ))?;
    if as_json && !matches!(error, CliError::NotCleaned(_)) {
        json_problem(error.code(), text, fix, output)?;
    }
    Ok(())
}

pub fn wrong_usage(text: &str) -> io::Result<()> {
    let text = text.split("\n\n").next().unwrap_or_default();
    let text = text.trim().trim_start_matches("error: ").to_owned();
    json_problem("wrong_usage", text, Fix::run("runnerpad --help"), None)
}

pub fn interrupted(command: &str, as_json: bool) -> io::Result<()> {
    problem(format_args!("Stopped; to continue, run: {command}"))?;
    if as_json {
        json_problem("interrupted", "stopped".to_owned(), Fix::run(command), None)?;
    }
    Ok(())
}

pub fn with_causes(error: &CliError) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        text = format!("{text}: {error}");
        cause = error.source();
    }
    text
}

fn without_noise(output: &str) -> String {
    let lines = output.lines().map(str::trim_end).filter(|line| {
        let is_rule = line.chars().all(|character| character == '-');
        !is_rule && !line.starts_with('|')
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn problem(text: impl Display) -> io::Result<()> {
    write(anstream::stderr().lock(), &text)
}

fn json_problem(code: &str, message: String, fix: Fix, output: Option<String>) -> io::Result<()> {
    json(&Failure {
        error: Problem {
            code,
            message,
            fix,
            output,
        },
    })
}

fn replaces_lines() -> bool {
    !IS_QUIET.load(Ordering::Relaxed) && !is_verbose() && io::stderr().is_terminal()
}

fn over(previous: usize, line: &str) -> String {
    let leftover = previous.saturating_sub(line.chars().count());
    format!(
        "\r{line}{}{}",
        " ".repeat(leftover),
        "\u{8}".repeat(leftover)
    )
}

fn write(mut stream: impl Write, text: &dyn Display) -> io::Result<()> {
    let previous = UNFINISHED_LINE.swap(0, Ordering::Relaxed);
    if previous > 0 {
        ignore_closed_pipe(io::stderr().write_all(format!("{}\r", over(previous, "")).as_bytes()))?;
    }
    ignore_closed_pipe(stream.write_all(format!("{text}\n").as_bytes()))
}

fn ignore_closed_pipe(written: io::Result<()>) -> io::Result<()> {
    match written {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        written => written,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shorter_line_covers_a_longer_one() {
        assert_eq!(over(0, "long line"), "\rlong line");
        assert_eq!(over(9, "short"), "\rshort    \u{8}\u{8}\u{8}\u{8}");
        assert_eq!(over(3, "longer"), "\rlonger");
    }

    #[test]
    fn hides_githubs_logo_but_keeps_its_messages() {
        let output = "\n-----\n|  logo  |\n-----\n\n# Authentication  \nForbidden\n";
        assert_eq!(without_noise(output), "# Authentication\nForbidden");
    }
}
