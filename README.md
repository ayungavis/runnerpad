# runnerpad

[![check](https://github.com/ayungavis/runnerpad/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/ayungavis/runnerpad/actions/workflows/check.yml)

Set up and manage self-hosted GitHub Actions runners on your own Mac, with one runner per repo. Linux and Windows support is planned.

GitHub's runner app serves one repo per copy on a personal account. `runnerpad` downloads the app, verifies it, and registers, starts and removes a separate copy for each repo.

## Requirements

- An Apple Silicon or Intel Mac. It is tested on macOS 26.
- [GitHub CLI](https://cli.github.com), logged in with `gh auth login`, or a token in `GH_TOKEN`
- Admin access to each repo you connect

## Quick start

1. Install `runnerpad` into `~/.local/bin`. The installer checks the download and doesn't need `sudo`:

   ```bash
   curl -fsSL https://github.com/ayungavis/runnerpad/releases/latest/download/install.sh | sh
   ```

2. If the installer asks for it, add that folder to your PATH and open a new terminal:

   ```bash
   echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
   ```

3. Set up a runner from inside your project:

   ```bash
   cd path/to/your-project
   runnerpad up
   ```

`runnerpad up` registers the runner, starts it, waits until GitHub sees it online, and prints the line to use in your workflow:

```yaml
runs-on: [self-hosted, macOS, your-project]
```

It is safe to run again. If something goes wrong, `runnerpad doctor` names the problem and the command that fixes it.

## Set up with an AI agent

Open your project in your coding agent and paste:

```text
Set up a self-hosted GitHub Actions runner for this repo using
https://github.com/ayungavis/runnerpad. Read its README first and
follow the quick start, then run `runnerpad up` and `runnerpad doctor`.
Show me the workflow change before editing. Never use --allow-public or
`runnerpad remove` without asking me.
```

For scripts, `up`, `list` and `doctor` accept `--json`. No command asks questions. Results go to stdout and messages to stderr. The exit code is 0 for success, 1 for failure and 2 for wrong usage.

## Commands

| Command | What it does |
| --- | --- |
| `runnerpad up [OWNER/REPO]` | Add the runner if missing, start it and wait until it is online. Defaults to the current folder's repo |
| `runnerpad doctor` | Check this Mac and every runner, and print how to fix problems |
| `runnerpad list` | Show every runner, its state on GitHub, its service and its disk use |
| `runnerpad add OWNER/REPO` | Only register a runner. Public repos are refused unless you pass `--allow-public`, here and in `up` |
| `runnerpad start OWNER/REPO` | Install the login service if needed, then start it |
| `runnerpad stop OWNER/REPO` | Stop the service |
| `runnerpad run OWNER/REPO` | Run in this terminal instead of as a service (Ctrl-C to stop) |
| `runnerpad status OWNER/REPO` | Show the service's state |
| `runnerpad remove OWNER/REPO` | Unregister the runner and delete its folder, including its checkouts. Refused while a job is running |
| `runnerpad update` | Download the newest runner app for future runners; existing ones update themselves |

`runnerpad help COMMAND` shows every option.

| Variable | What it does |
| --- | --- |
| `RUNNERPAD_HOME` | Folder that holds the runners. Defaults to `~/.runnerpad` |
| `GH_TOKEN` | GitHub token to use instead of the GitHub CLI's login |

To update `runnerpad` itself, run the install command again. To uninstall it, remove each runner with `runnerpad remove`, then delete `~/.local/bin/runnerpad` and `~/.runnerpad`.

## Security

- **Jobs run as your macOS user, without a sandbox.** Anyone who can run a workflow in a connected repo can read your files and run commands on your Mac.
- **Only connect private repos you trust.** On a public repo, a stranger's pull request may be able to run code on your Mac. `--allow-public` accepts that risk.
- **Separate folders are not a security boundary.** Each runner has its own registration and workspace, but every job has the same access to your Mac.
- **Keep `~/.runnerpad` private.** It holds runner credentials, logs and checkouts.
- Keep jobs that import signing certificates on GitHub-hosted runners.

Releases are built by GitHub Actions from this repo. To confirm where a downloaded archive came from:

```bash
gh attestation verify runnerpad-aarch64-apple-darwin.tar.gz --repo ayungavis/runnerpad
```

## Troubleshooting

| Problem | What to do |
| --- | --- |
| Anything looks wrong | Run `runnerpad doctor` and follow its fixes |
| Jobs stay queued | Wake the Mac, make sure you are logged in, then check the labels in `runs-on` |
| `you lack admin access` | Check that your GitHub login has admin access to the repo |
| The repo was deleted, or you lost access | Run `runnerpad remove OWNER/REPO --local` to clean up only this Mac |
| `list` says `not_registered` | Run `runnerpad remove OWNER/REPO`, which deletes its checkouts, then `runnerpad up OWNER/REPO` |
| A job fails for no clear reason | Read the logs in `~/.runnerpad/repos/OWNER__REPO/_diag/` |

## How it works

```
~/.runnerpad/
  dist/<version>/      clean copies of GitHub's runner app; dist/current is the newest
  repos/OWNER__REPO/   one registered runner: its app, credentials, logs and checkouts
```

Downloads are checked against the SHA-256 digest GitHub publishes for each release. Each runner is a login service, so it starts when you log in. The services point to `~/.runnerpad`, so moving that folder breaks them.

## Why I built this

I wanted one Mac to run GitHub Actions jobs for several of my private repos. On a personal account, each repo needs its own registered runner, so every new project meant repeating the same download, registration and service setup.

I wanted that to be one command, and I wanted problems to be easy to spot. One of my own runners had lost its GitHub registration without my noticing, which is the kind of failure `runnerpad doctor` now reports.

A few choices shaped it:

- **One runner per repo.** Each has its own registration, workspace and logs, so one can be removed without touching the others.
- **Safe by default.** Public repos are refused unless you explicitly accept the risk, and downloads are verified before use.
- **Safe to retry.** Failed downloads and registrations clean up after themselves, and `runnerpad up` can be run again.
- **One small program.** It started as a Bash script. I moved it to Rust so the same tool can support Linux and Windows later.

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
| `install.sh` | The installer |
| `bin/runnerpad` | The original Bash version, which will be removed |
| `test/` | Tests for the installer and the Bash version |

CI runs on Linux, Windows and an Intel Mac. A separate `apple silicon` workflow runs the same Mac tests, but it isn't required, because GitHub often has no free Apple Silicon Mac.

To publish a release, set the version in `Cargo.toml`, push it, and wait for CI. Then run `make release VERSION=1.2.3` on an Apple Silicon Mac, which runs every check there before it publishes.

## License

[MIT](LICENSE)
