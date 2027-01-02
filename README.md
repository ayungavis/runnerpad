# runnerpad

[![check](https://github.com/ayungavis/runnerpad/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/ayungavis/runnerpad/actions/workflows/check.yml)

Set up and manage self-hosted GitHub Actions runners on your own Mac, Linux or Windows machine, with one or more runners per repo.

GitHub's runner app serves one repo per copy on a personal account. `runnerpad` downloads the app, verifies it, and registers, starts and removes a separate copy for each runner.

![Terminal recording: in a project folder, "runnerpad up" registers a runner, starts it and reports it online. "runnerpad doctor" then finds no problems.](.github/demo.gif)

A real setup on a Mac. GitHub's runner app was downloaded beforehand, and the waiting is cut.

## Requirements

- One of these machines:
  - an Apple Silicon or Intel Mac, tested on macOS 26
  - an x64 or ARM64 Linux machine with systemd: Ubuntu 22.04 or newer, Debian 12 or 13, or Fedora 43 or 44
  - an x64 or ARM64 PC with Windows 11 or Windows Server 2025
- [GitHub CLI](https://cli.github.com), logged in with `gh auth login`, or a token in `GH_TOKEN`
- Admin access to each repo you connect

## Quick start

On Windows, follow [the steps for Windows](#on-windows) instead.

1. Install `runnerpad` into `~/.local/bin`. The installer checks the download and doesn't need `sudo`:

   ```bash
   curl -fsSL https://github.com/ayungavis/runnerpad/releases/latest/download/install.sh | sh
   ```

2. If the installer asks for it, add that folder to your PATH and open a new terminal:

   ```bash
   echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
   ```

   This is for zsh, the default on a Mac. The installer prints the right line for your shell.

3. Set up a runner from inside your project:

   ```bash
   cd path/to/your-project
   runnerpad up
   ```

`runnerpad up` registers the runner, starts it, waits until GitHub sees it online, and prints the line to use in your workflow:

```text
Setting up the runner for you/your-project
  ok  Access to the repo
  ok  GitHub's runner app is ready
  ok  Registered on GitHub
  ok  Service installed and started
  ok  Connected to GitHub after 9 seconds
Online. In you/your-project's workflow use:
  runs-on: [self-hosted, macOS, your-project]
```

On Linux, the label is `Linux` instead of `macOS`. On Windows, it is `Windows`.

It is safe to run again. If something goes wrong, `runnerpad doctor` names the problem and the command that fixes it.

### Run several jobs at once

A runner takes one job at a time, so other jobs for the same repo wait. To run two at once:

```bash
runnerpad up OWNER/REPO --count 2
```

Your workflow stays the same, because GitHub gives each job to a free runner. `--count` adds runners but never removes any. Extra runners are numbered: `runnerpad list` shows the second one as `OWNER/REPO #2`, and `--instance 2` chooses it.

- **Jobs share the machine.** Two jobs that use the same port, database, simulator or global cache can disturb each other.
- **More isn't always faster.** The runners share the processor, memory and disk, so start with two.

### On a Linux server

1. Create a separate user for the runners, without `sudo` rights, and log in as that user over SSH. `runnerpad` refuses to run as root.
2. Follow the quick start as that user.
3. If `runnerpad` warns that the runner stops when you log out, run the command it prints, once, as a user with `sudo`:

   ```bash
   sudo loginctl enable-linger your-runner-user
   ```

The runner then keeps going after you log out, and starts again after a restart. If `runnerpad doctor` reports missing system libraries, it prints the command that installs them.

### On Windows

1. Install `runnerpad` in PowerShell, as your normal user. The installer checks the download, adds `runnerpad` to your PATH and doesn't need administrator rights:

   ```powershell
   irm https://github.com/ayungavis/runnerpad/releases/latest/download/install.ps1 | iex
   ```

2. Set up a runner from inside your project:

   ```powershell
   cd path\to\your-project
   runnerpad up
   ```

The runner works while you are logged in, without a window. It stops when you log out and starts again when you log in. Locking the screen doesn't stop it.

Windows 11 blocks PowerShell scripts by default, so `runnerpad` allows local ones for the runner's jobs only. Your own setting doesn't change.

## Set up with an AI agent

Open your project in your coding agent and paste:

```text
Set up a self-hosted GitHub Actions runner for this repo using
https://github.com/ayungavis/runnerpad. Read its README first and
follow the quick start, then run `runnerpad up` and `runnerpad doctor`.
Show me the workflow change before editing. Never use --allow-public,
`runnerpad remove` or `runnerpad clean` without asking me.
```

For scripts, every command except `run` accepts `--json`. No command asks questions. Results go to stdout and messages to stderr. The exit code is 0 for success, 1 for failure and 2 for wrong usage.

With `--json`, a failed command prints the problem and its fix:

```json
{"error": {
  "code": "login_rejected",
  "message": "GitHub rejected the login",
  "fix": "gh auth login, or replace GH_TOKEN if it is set",
  "commands": ["gh auth login"],
  "ask_user_first": true
}}
```

If one of GitHub's own programs failed, `output` holds what it printed. Run `commands` in order. If `ask_user_first` is true, ask the user before you apply the fix: it needs a login or `sudo`, deletes something, or accepts a risk. The problems that `doctor --json` lists have the same fields.

## Commands

| Command | What it does |
| --- | --- |
| `runnerpad up [OWNER/REPO]` | Add a runner if there is none, start the repo's runners and wait until they are online. Defaults to the current folder's repo. `--count 2` makes sure there are at least two. Runners set up by an older version get automatic restart; on a Mac this restarts them briefly and skips any that are running a job |
| `runnerpad doctor` | Check this machine and every runner, and print how to fix problems |
| `runnerpad list` | Show every runner, its state on GitHub, its service and its disk use. `--json` also has its labels |
| `runnerpad add OWNER/REPO` | Only register the first runner. Public repos are refused unless you pass `--allow-public`, here and in `up` |
| `runnerpad start OWNER/REPO` | Install the services if needed, then start them |
| `runnerpad stop OWNER/REPO` | Stop the services |
| `runnerpad run OWNER/REPO` | Run one runner in this terminal instead of as a service (Ctrl-C to stop) |
| `runnerpad status OWNER/REPO` | Show the state of the services |
| `runnerpad remove OWNER/REPO` | Unregister a runner and delete its folder, including its checkouts. With several, choose one with `--instance` or all with `--all`. Refused while a job is running |
| `runnerpad clean [OWNER/REPO]` | Free disk space: delete the checkouts, build files and downloaded tools of idle runners. `--dry-run` only shows the sizes |
| `runnerpad update` | Download the newest runner app for future runners; existing ones update themselves |

`start`, `stop` and `status` act on every runner of the repo, or on one with `--instance`. `runnerpad help COMMAND` shows every option.

Every command accepts `--verbose`, which shows each request and everything GitHub's app prints, and `--quiet`, which only shows the result and problems. If a step fails, you see what GitHub's app printed without either.

Colours are only used in a terminal. Set `NO_COLOR=1` to turn them off.

You can press Ctrl-C at any time. `runnerpad` finishes the current step, then says how to continue. The exit code is then 130.

| Variable | What it does |
| --- | --- |
| `RUNNERPAD_HOME` | Folder that holds the runners. Defaults to `~/.runnerpad` |
| `GH_TOKEN` | GitHub token to use instead of the GitHub CLI's login |

To update `runnerpad` itself, run the install command again, then `runnerpad doctor`, which tells you if your runners need an update too. To uninstall it, remove each runner with `runnerpad remove`, then delete `~/.local/bin/runnerpad` and `~/.runnerpad`. On Windows, delete `%LOCALAPPDATA%\Programs\runnerpad` and `%USERPROFILE%\.runnerpad`, and remove the first from your PATH.

## What stays the same

From `1.0.0` on, updates within `1.x` won't break your scripts or your runners:

- **Commands and options** are not renamed or removed, and `up` stays safe to run again.
- **Exit codes** keep their meaning.
- **JSON output** keeps its fields and their values. New ones may appear, so ignore what you don't know.
- **Runners you already have** keep working. If one needs a change, `runnerpad doctor` says so.
- **`RUNNERPAD_HOME` and `GH_TOKEN`** keep working.

Everything else can change, including the text that commands print for people. Use `--json` in scripts.

## Security

- **Jobs run as your user, without a sandbox.** Anyone who can run a workflow in a connected repo can read your files and run commands on your machine. On Linux, use a separate user without `sudo` rights. On Windows, use one without administrator rights.
- **Only connect private repos you trust.** On a public repo, a stranger's pull request may be able to run code on your machine. `--allow-public` accepts that risk.
- **Separate folders are not a security boundary.** Each runner has its own registration and workspace, but every job has the same access to your machine.
- **Keep `~/.runnerpad` private.** It holds runner credentials, logs and checkouts.
- Keep jobs that import signing certificates on GitHub-hosted runners.

Releases are built by GitHub Actions from this repo. To confirm where a downloaded archive came from:

```bash
gh attestation verify runnerpad-aarch64-apple-darwin.tar.gz --repo ayungavis/runnerpad
```

The Windows program has no paid Microsoft signature, so some antivirus programs may warn about it.

To report a security problem, see [SECURITY.md](SECURITY.md).

## Troubleshooting

| Problem | What to do |
| --- | --- |
| Anything looks wrong | Run `runnerpad doctor` and follow its fixes |
| Jobs stay queued | Check the labels in `runs-on`. On a Mac or Windows PC, also wake it and make sure you are logged in |
| `doctor` says a runner does not restart by itself | An older version set it up. Run `runnerpad up OWNER/REPO` |
| Runners go offline when the Mac is idle | It went to sleep. To keep it awake while plugged in, run `sudo pmset -c sleep 0` |
| Runners go offline when the Windows PC is idle | It went to sleep. To keep it awake while plugged in, run `powercfg /change standby-timeout-ac 0` |
| A Windows runner is offline after a restart | It starts when its user logs in |
| A Windows runner needs a few minutes to come online after you logged out, or stopped it over SSH | Both end the runner without telling GitHub, which then needs up to three minutes to accept it again. It reconnects by itself |
| A runner stays offline and its log says `The token expired` | The clock of the machine is wrong. Correct it, and the runner comes back by itself |
| A Linux runner stops when you log out | Run `sudo loginctl enable-linger your-runner-user` |
| `this session cannot reach systemd` | Log in as that user over SSH instead of using `su` or `sudo -u` |
| Fedora 45, or another system with OpenSSL 4 | GitHub's runner app doesn't work there yet. Use an older version |
| `you lack admin access` | Check that your GitHub login has admin access to the repo |
| `GitHub's limit for requests is reached` | Wait as long as the message says. Other programs that use the same login count too |
| The repo was deleted, or you lost access | Run `runnerpad remove OWNER/REPO --local` to clean up only this machine |
| `list` says `not registered` | Run `runnerpad remove OWNER/REPO`, which deletes its checkouts, then `runnerpad up OWNER/REPO` |
| The disk is filling up | Run `runnerpad clean --dry-run` to see what it would free, then `runnerpad clean`. The next jobs are slower, because they download everything again |
| A job fails for no clear reason | Read the logs in the `_diag` folder of that runner, for example `~/.runnerpad/repos/OWNER__REPO/_diag/` |

## How it works

```
~/.runnerpad/
  dist/<version>/      clean copies of GitHub's runner app; dist/current is the newest
  repos/OWNER__REPO/   one registered runner: its app, credentials, logs and checkouts
  repos/2/OWNER__REPO/ the second runner of the same repo
```

Downloads are checked against the SHA-256 digest GitHub publishes for each release. On a Mac, each runner is a login service, so it starts when you log in. On Linux, it is a systemd user service, so it starts with the machine once linger is on. On Windows, it is a scheduled task in the `runnerpad` folder of Task Scheduler, so it starts when you log in. The services point to `~/.runnerpad`, so moving that folder breaks them.

GitHub's runner app sometimes shuts itself down for good, for example after the machine sleeps. Your system then starts it again within about a minute. A runner you stop with `runnerpad stop` stays stopped until you start it, or until you next log in on a Mac or restart a Linux machine. On Windows, it stays stopped after a restart too.

## Why I built this

I wanted one Mac to run GitHub Actions jobs for several of my private repos. On a personal account, each repo needs its own registered runner, so every new project meant repeating the same download, registration and service setup.

I wanted that to be one command, and I wanted problems to be easy to spot. One of my own runners had lost its GitHub registration without my noticing, which is the kind of failure `runnerpad doctor` now reports.

A few choices shaped it:

- **A separate copy for every runner.** Each has its own registration, workspace and logs, so one can be removed without touching the others.
- **Safe by default.** Public repos are refused unless you explicitly accept the risk, and downloads are verified before use.
- **Safe to retry.** Failed downloads and registrations clean up after themselves, and `runnerpad up` can be run again.
- **One small program.** It started as a Bash script. I moved it to Rust so the same tool could support Linux and Windows.

I left out a config file and interactive prompts to keep it small and easy to automate.

## Development

```bash
make setup
make check
```

`make check` checks the formatting, linting, dependencies and tests. The tests use a fake GitHub and temporary folders, so they never touch GitHub or your runners.

| Path | What it holds |
| --- | --- |
| `crates/runner` | Rules only, without I/O |
| `crates/runner-adapters` | GitHub API, login, files, disk and services |
| `apps/cli` | Commands, output and end-to-end tests |
| `install.sh`, `install.ps1` | The installers for Mac and Linux, and for Windows |
| `scripts/` | Windows packaging and release notes |
| `test/` | Tests for the installers and release notes |
| `CHANGELOG.md` | What changed in each version; also the text of each release page |

CI runs on Linux, Windows and an Intel Mac. A separate `apple silicon` workflow runs the same Mac tests, but it isn't required, because GitHub often has no free Apple Silicon Mac.

To publish a release, set the version in `Cargo.toml`, turn `Unreleased` in `CHANGELOG.md` into that version and date, push both, and wait for CI. Then run `make release VERSION=1.2.3` on an Apple Silicon Mac, which runs every check there before it publishes.

## License

[MIT](LICENSE)
