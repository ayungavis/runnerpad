.DEFAULT_GOAL := help
.PHONY: help setup build package release test test-bash test-rust test-service lint lint-bash lint-rust layers deny fmt fmt-check check clean

SCRIPTS := bin/runnerpad install.sh test/install_test.sh test/runnerpad_test.sh

help: ## List the targets
	@awk -F ':.*## ' '/^[a-z-]+:.*## / { printf "%-13s %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

setup: ## Install the development tools
	command -v cargo >/dev/null || brew install rust
	brew install gh shellcheck shfmt cargo-deny

build: ## Build the release program into target/release
	cargo build --release --locked

package: package-aarch64 package-x86_64 ## Pack the release program for both Mac types (needs rustup)

package-%:
	cargo build --release --locked --target $*-apple-darwin
	codesign --force --sign - target/$*-apple-darwin/release/runnerpad
	codesign --verify --strict target/$*-apple-darwin/release/runnerpad
	mkdir -p target/package
	COPYFILE_DISABLE=1 tar czf target/package/runnerpad-$*-apple-darwin.tar.gz -C target/$*-apple-darwin/release runnerpad -C ../../.. LICENSE
	cd target/package && shasum -a 256 runnerpad-$*-apple-darwin.tar.gz > runnerpad-$*-apple-darwin.tar.gz.sha256

release: ## Publish a release from an Apple Silicon Mac: make release VERSION=1.2.3
	@test "$$(uname -m)" = arm64 || { echo "Run this on an Apple Silicon Mac: CI may not have tested one"; exit 1; }
	@grep -qx 'version = "$(VERSION)"' Cargo.toml || { echo 'Set version = "$(VERSION)" in Cargo.toml first'; exit 1; }
	@test -z "$$(git status --porcelain)" || { echo "Commit your changes first"; exit 1; }
	@git fetch --quiet origin main
	@test "$$(git rev-parse HEAD)" = "$$(git rev-parse origin/main)" || { echo "Push main first"; exit 1; }
	@test "$$(gh repo view --json visibility --jq .visibility)" = PUBLIC || { echo "Make the repo public first: the installer needs public downloads"; exit 1; }
	@test "$$(gh run list --workflow check.yml --commit "$$(git rev-parse HEAD)" --status success --json databaseId --jq length)" != 0 || { echo "Wait for CI to pass on this commit first"; exit 1; }
	$(MAKE) check
	git tag "v$(VERSION)"
	git push origin "v$(VERSION)"

test: test-bash test-rust ## Run every test against a fake GitHub

test-bash: ## Test the Bash script and the installer
	./test/runnerpad_test.sh
	./test/install_test.sh

test-rust: ## Test the Rust program
	cargo test --workspace --locked

test-service: ## Test a real Mac service; only for CI machines
	cargo test --locked -p cli --test real_service -- --ignored

lint: lint-bash lint-rust layers deny ## Run every linter

lint-bash: ## Lint the shell scripts
	shellcheck $(SCRIPTS)

lint-rust: ## Lint the Rust code
	cargo clippy --workspace --all-targets --locked -- -D warnings

layers: ## Check that crates/runner stays free of I/O libraries
	! cargo tree --locked -p runner -e normal --prefix none | grep -E '^(ureq|fs4|clap|miette|tokio|runner-adapters) '

deny: ## Check dependency licenses and security advisories
	cargo deny --log-level error check

fmt: ## Format all code
	shfmt -i 2 -ci -w $(SCRIPTS)
	cargo fmt --all

fmt-check: ## Check the formatting
	shfmt -i 2 -ci -d $(SCRIPTS)
	cargo fmt --all --check

check: fmt-check lint test ## Run everything CI runs

clean: ## Remove build output
	cargo clean
