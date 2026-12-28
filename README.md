# actions-runners

Run GitHub Actions jobs on your own Mac, with one self-hosted runner per repo.

GitHub's runner app serves one repo per copy on a personal account. `runner` is a single Bash script that downloads the app, verifies it, and registers, starts and removes a separate copy for each repo.

## Requirements

- An Apple Silicon Mac running macOS 12.3 or later
- [GitHub CLI](https://cli.github.com), logged in with `gh auth login`
- Admin access to each repo you connect

## Install

```bash
git clone https://github.com/ayungavis/actions-runners.git ~/actions-runners
echo 'export PATH="$HOME/actions-runners/bin:$PATH"' >> ~/.zshrc
exec zsh
```

Choose the location before adding runners: their services point to this folder, so moving it later breaks them.

## Quick start

```bash
runner add OWNER/REPO
runner start OWNER/REPO
runner list
```

Then use the runner in that repo's workflow. The last label is the repo name in lowercase, and `runner add` prints the exact line:

```yaml
runs-on: [self-hosted, macOS, repo-name]
```

## Commands

| Command | What it does |
| --- | --- |
| `runner add OWNER/REPO` | Register a runner. Public repos are refused unless you pass `--allow-public` |
| `runner start OWNER/REPO` | Install the login service if needed, then start it |
| `runner stop OWNER/REPO` | Stop the service |
| `runner run OWNER/REPO` | Run in this terminal instead of as a service (Ctrl-C to stop) |
| `runner status OWNER/REPO` | Show the service's status |
| `runner remove OWNER/REPO` | Unregister the runner and delete its folder, including its checkouts |
| `runner list` | Show every runner and its state on GitHub |
| `runner update` | Download the newest runner app for future `add`s; existing runners update themselves |

## Security

- **Jobs run as your macOS user, without a sandbox.** Anyone who can run a workflow in a connected repo can read your files and run commands on your Mac.
- **Only connect private repos you trust.** On a public repo, a stranger's pull request may be able to run code on your Mac. `--allow-public` accepts that risk.
- **Separate folders are not a security boundary.** Each runner has its own registration and workspace, but every job has the same access to your Mac.
- **Never publish `repos/`.** It holds runner credentials, logs and checkouts. `.gitignore` ignores everything except the project's own files.
- Keep jobs that import signing certificates on GitHub-hosted runners.

## Troubleshooting

| Problem | What to do |
| --- | --- |
| Jobs stay queued | Wake the Mac, then check `runner list` and the labels in `runs-on` |
| `could not get a registration token` | Check that your `gh` account has admin access to the repo |
| The repo was deleted, or you lost access | Run `runner remove OWNER/REPO --local` to clean up only this Mac |
| `list` says `not registered on GitHub` | Run `runner remove OWNER/REPO`, then `add` and `start` it again |
| A job fails for no clear reason | Read the logs in `repos/OWNER__REPO/_diag/` |

## How it works

```
bin/runner           the script
dist/<version>/      clean copies of GitHub's runner app; dist/current is the newest
repos/OWNER__REPO/   one registered runner: its app, credentials, logs and checkouts
```

`dist/` and `repos/` are created when needed. Downloads are checked against the SHA-256 digest GitHub publishes for each release.

## Development

```bash
make setup
make check
```

`make check` runs the formatter check, ShellCheck and the tests. The tests use a fake `gh` and a temporary folder, so they never touch GitHub or your runners.

## License

[MIT](LICENSE)
