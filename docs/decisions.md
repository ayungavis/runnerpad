# Decisions

## 2026-12-28: Rewrite in Rust, in stages

Bash cannot cover Windows without a second implementation, so `runnerpad` moves to one Rust program. `bin/runnerpad` stays the supported version until the Rust program matches it on macOS, then it is deleted. JSON fields may be added but never renamed.

## 2026-12-28: No feature-flag server

Unfinished platforms and features will be off unless the `RUNNERPAD_EXPERIMENTAL` variable names them. OpenFeature needs a flag server, which a local command-line tool does not have. Nothing uses the variable yet; until a platform is started, `doctor` reports it as unsupported.

## 2026-12-28: No async runtime

The program makes a few requests one after another, so it uses a blocking HTTP client. Revisit this if checking many runners becomes slow.

## 2026-12-28: Windows CI calls cargo directly

CI normally calls only `make` targets. GitHub's Windows image does not list `make`, so the Linux and Windows jobs run the same two `cargo` commands as `make lint-rust` and `make test-rust`.

## 2026-12-28: Named `runnerpad`

The project was called `actions-runners` and its command `runner`. Both were generic and easy to confuse with GitHub's own `actions/runner`. `runnerpad` is one name for the repo, the command, the default folder and the variables. The internal crates keep the name `runner`, because they describe runners, not the product.
