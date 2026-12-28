# Agent guide

`runnerpad` manages self-hosted GitHub Actions runners. It is a Rust program for Macs. `bin/runnerpad` is the original Bash version, which will be removed. Read `README.md` for the commands and layout.

## Safety

- Never read, print or copy `.credentials*`, `.env` or `.runner` files in `repos/`. They belong to live runners.
- Never edit or delete anything in `repos/` by hand.
- Ask the user before using `--allow-public` or `runnerpad remove`. The first lets strangers' pull requests reach this Mac; the second deletes checkouts.
- Never test against real runners. The tests use a fake GitHub and temporary folders. Never run `make test-service` outside CI; it installs a real login service.
- `runnerpad list` and `runnerpad doctor` are read-only and safe to run.

## Changing the code

- Never add interactive prompts; scripts and agents run these commands unattended.
- JSON fields may be added, never renamed or removed.
- Run `make check` before finishing, and report the result.
- Never tag, push or run `make release`. Releases are the maintainer's decision.
- Add a case to `test/install_test.sh` when `install.sh` changes.

### Bash (`bin/runnerpad`)

- Keep it one script that works with macOS's built-in Bash 3.2, with `gh` as its only extra dependency.
- Add a case to `test/runnerpad_test.sh` for every behaviour change.
- Update `usage` and the command table in `README.md` together.

### Rust

- Put rules in `crates/runner` without I/O, I/O in `crates/runner-adapters`, and arguments and output in `apps/cli`.
- Write the failing test first. Test commands through the real program in `apps/cli/tests`, with the fake GitHub in `tests/support`.
- Print results to stdout and everything else to stderr. Exit with 0 for success, 1 for failure and 2 for wrong usage.
- Never print or log a token.
