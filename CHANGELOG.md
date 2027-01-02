# Changelog

Notable changes to `runnerpad`. To update, run the install command from the [README](README.md) again, then `runnerpad doctor`.

## Unreleased

### Added

- Every command except `run` accepts `--json`.
- Every `--help` has examples.
- Colours for states and results in a terminal. `NO_COLOR=1` turns them off.
- `--verbose` shows each request and everything GitHub's app prints. `--quiet` only shows the result and problems.
- Ctrl-C finishes the current step, then says how to continue. It no longer cuts off a registration halfway, and `clean` always starts its runner again.
- With `--json`, a failed command prints the error's code, message and fix, and the commands that apply it. `ask_user_first` marks fixes that delete something, need `sudo` or a login, or accept a risk. The problems in `doctor --json` have the same fields.

### Changed

- `up` and `remove` show a few short steps instead of everything GitHub's app prints. If a step fails, its output is shown.
- `list` is a table that fits a normal terminal. The labels are now only in `list --json`.
- An empty `list` says how to add a runner, and `list` points to `doctor` if a runner needs attention.
- Downloads show their progress.
- `up` and `add` check your access to the repo before they download anything. On Linux, `up` checks systemd before it registers a runner.
- Errors name the real cause. Reaching GitHub's request limit, being offline and a problem at GitHub each have their own message and fix, and are no longer mistaken for missing admin access.
- Requests and downloads that fail for a moment are tried again.
- Error messages are shorter.

### Fixed

- `remove` no longer suggests `--local` when GitHub is only unavailable for a moment. That would leave the runner behind on GitHub.
- `runnerpad list | head` no longer ends with a "Broken pipe" error, and a closed pipe no longer stops `remove --all` halfway.

## 1.0.0 (2027-01-02)

The first stable version. Commands, options, exit codes and JSON output now stay compatible in every `1.x` update, and runners you already have keep working. The README lists the details.

### Added

- A security policy and a private way to report security problems.

### Changed

- `--help` explains every `OWNER/REPO` and fits every system.

## 0.5.0 (2027-01-02)

Windows support.

### Added

- `runnerpad` runs on x64 and ARM64 PCs with Windows 11 or Windows Server 2025. Each runner is a scheduled task that starts when you log in and needs no administrator rights.
- A one-line installer for PowerShell.
- On Windows, the Mac and Linux installer points to the PowerShell one.

## 0.4.0 (2027-01-01)

Runners restart by themselves.

### Added

- If GitHub's runner app shuts itself down, for example after the machine sleeps, the system starts it again within about a minute.
- `doctor` names runners from an older version that don't restart by themselves yet.

### Changed

- `up` gives those older runners automatic restart. On a Mac this restarts them briefly, and runners that are running a job are skipped.

## 0.3.0 (2026-12-31)

Several runners for one repo.

### Added

- `up --count` sets up several runners for a repo, so its jobs can run at the same time.
- `--instance` chooses one of them in `start`, `stop`, `status`, `run`, `remove` and `clean`. `remove --all` removes every runner of the repo.
- `clean` frees disk space by deleting the checkouts, build files and downloaded tools of idle runners. `clean --dry-run` only shows the sizes.
- `doctor` explains when a sleeping Mac takes its runners offline.

## 0.2.1 (2026-12-29)

### Fixed

- `remove` works on Linux. In `0.2.0` it failed there. If that happened to you, update and run it again.

## 0.2.0 (2026-12-29)

Linux support.

### Added

- `runnerpad` runs on x64 and ARM64 Linux machines with systemd. Each runner is a systemd user service.
- `doctor` checks for missing system libraries, and whether runners keep going after you log out.

### Known problem

- `remove` fails on Linux. Use `0.2.1` instead.

## 0.1.0 (2026-12-29)

First release, for Apple Silicon and Intel Macs.

### Added

- `up` sets up a runner with one command: it downloads and checks GitHub's runner app, registers it, starts it and waits until it is online.
- `doctor` checks the machine and every runner, and prints how to fix problems.
- Public repos are refused unless you accept the risk with `--allow-public`.
- `--json` output for scripts and AI agents.
