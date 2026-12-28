.DEFAULT_GOAL := help
.PHONY: help setup test lint fmt fmt-check check

SCRIPTS := bin/runner test/runner_test.sh

help: ## List the targets
	@awk -F ':.*## ' '/^[a-z-]+:.*## / { printf "%-10s %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

setup: ## Install the development tools
	brew install gh shellcheck shfmt

test: ## Run the tests against a fake GitHub
	./test/runner_test.sh

lint: ## Lint the scripts
	shellcheck $(SCRIPTS)

fmt: ## Format the scripts
	shfmt -i 2 -ci -w $(SCRIPTS)

fmt-check: ## Check the formatting
	shfmt -i 2 -ci -d $(SCRIPTS)

check: fmt-check lint test ## Run everything CI runs
