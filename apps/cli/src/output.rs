use std::{
    error::Error,
    fmt::Display,
    io::{self, Write},
};

use runner::Fix;
use serde::Serialize;

use crate::error::CliError;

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
}

pub fn result(text: impl Display) -> io::Result<()> {
    write(io::stdout().lock(), &text)
}

pub fn message(text: impl Display) -> io::Result<()> {
    write(io::stderr().lock(), &text)
}

pub fn warning(text: impl Display) -> io::Result<()> {
    message(format_args!("warning: {text}"))
}

pub fn json(value: &impl Serialize) -> io::Result<()> {
    result(serde_json::to_string(value)?)
}

pub fn failure(error: &CliError, as_json: bool) -> io::Result<()> {
    if let CliError::ProblemsFound(_) = error {
        return message(error);
    }
    let fix = error.fix();
    let text = with_causes(error);
    message(format_args!("error: {text}\n  fix: {}", fix.text))?;
    if as_json {
        problem(error.code(), text, fix)?;
    }
    Ok(())
}

pub fn wrong_usage(text: &str) -> io::Result<()> {
    let text = text.split("\n\n").next().unwrap_or_default();
    let text = text.trim().trim_start_matches("error: ").to_owned();
    problem("wrong_usage", text, Fix::run("runnerpad --help"))
}

fn problem(code: &str, message: String, fix: Fix) -> io::Result<()> {
    json(&Failure {
        error: Problem { code, message, fix },
    })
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

fn write(mut stream: impl Write, text: &dyn Display) -> io::Result<()> {
    match stream.write_all(format!("{text}\n").as_bytes()) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        written => written,
    }
}
