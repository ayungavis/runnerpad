# Agent guide

`runnerpad` manages self-hosted GitHub Actions runners. It is a Rust program for Mac, Linux and Windows. Read `README.md` for the commands and layout.

## Safety

- Never read, print or copy `.credentials*`, `.env` or `.runner` files in `repos/`. They belong to live runners.
- Never edit or delete anything in `repos/` by hand.
- Ask the user before using `--allow-public`, `runnerpad remove` or `runnerpad clean`. The first lets strangers' pull requests reach this machine; the others delete checkouts.
- Never test against real runners. The tests use a fake GitHub and temporary folders. Never run `make test-service` outside CI; it installs a real service.
- `runnerpad list`, `runnerpad doctor` and `runnerpad clean --dry-run` are read-only and safe to run.

## Changing the code

- Never add interactive prompts; scripts and agents run these commands unattended.
- Commands, options, exit codes, and JSON fields and values may be added, never renamed or removed. `apps/cli/tests/stable.rs` guards this, so never edit it to make a change pass.
- Run `make check` before finishing, and report the result.
- Never tag, push or run `make release`. Releases are the maintainer's decision.
- Add a case to `test/install_test.sh` when `install.sh` changes, and to `test/install_test.ps1` when `install.ps1` changes.
- Add a line under `Unreleased` in `CHANGELOG.md` when users will notice a change.
- Update the command table in `README.md` when a command changes.
- Put rules in `crates/runner` without I/O, I/O in `crates/runner-adapters`, and arguments and output in `apps/cli`.
- Write the failing test first. Test commands through the real program in `apps/cli/tests`, with the fake GitHub in `tests/support`.
- Print only through `apps/cli/src/output.rs`, and run other programs through `crates/runner-adapters/src/program.rs`. They handle `--quiet`, `--verbose`, Ctrl-C and secrets.
- Print results to stdout and everything else to stderr. Exit with 0 for success, 1 for failure and 2 for wrong usage.
- Never print or log a token.
