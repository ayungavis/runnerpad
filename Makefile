.DEFAULT_GOAL := help
.PHONY: help setup build test test-bash test-rust test-service lint lint-bash lint-rust layers deny fmt fmt-check check clean

SCRIPTS := bin/runnerpad test/runnerpad_test.sh

help: ## List the targets
	@awk -F ':.*## ' '/^[a-z-]+:.*## / { printf "%-13s %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

setup: ## Install the development tools
	command -v cargo >/dev/null || brew install rust
	brew install gh shellcheck shfmt cargo-deny

build: ## Build the release program into target/release
	cargo build --release --locked

test: test-bash test-rust ## Run every test against a fake GitHub

test-bash: ## Test the Bash script
	./test/runnerpad_test.sh

test-rust: ## Test the Rust program
	cargo test --workspace --locked

test-service: ## Test a real Mac service; only for CI machines
	cargo test --locked -p cli --test real_service -- --ignored

lint: lint-bash lint-rust layers deny ## Run every linter

lint-bash: ## Lint the Bash scripts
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
