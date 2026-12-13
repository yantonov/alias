# Typical development actions for the alias project.
#
# Every target is reachable with a single tool (make) and every target's
# purpose is visible at a glance.

.PHONY: help help-all build release test lint fmt check outdated clean setup tag-release

.DEFAULT_GOAL := help

help:
	@echo "Usage: make [target]"
	@echo ""
	@echo "  check    - Full verification (lint + tests)"
	@echo "  build    - Debug build"
	@echo "  release  - Release build (size-optimized)"
	@echo "  test     - Run all tests"
	@echo ""
	@echo "Run 'make help-all' for the full list, including internal targets."

help-all:
	@echo "Public targets:"
	@echo "  check        - Full verification (lint + tests)"
	@echo "  build        - Debug build"
	@echo "  release      - Release build (size-optimized)"
	@echo "  test         - Run all tests"
	@echo "  coverage     - Line coverage report (requires cargo-llvm-cov)"
	@echo ""
	@echo "Internal targets (typically called via check):"
	@echo "  lint         - Run clippy (deny warnings) and check formatting"
	@echo "  fmt          - Apply rustfmt to the whole workspace"
	@echo "  outdated     - List outdated dependencies (requires cargo-outdated)"
	@echo "  clean        - Remove build artifacts"
	@echo "  setup        - Ensure rustup and stable toolchain are present"
	@echo "  tag-release  - Tag a release (VERSION=...)"

build:
	cargo build

release:
	cargo build --release

test:
	cargo test

# Not a step of check: it needs cargo-llvm-cov installed, and a contributor without it
# can still verify the code.
#
# Piped through `tail` rather than drawn straight from cargo: on a Windows console a
# stream of a few hundred lines is rendered as garbage and the table never appears,
# because the table is the last thing cargo prints. `tail` hands over short writes,
# which render whole. The pipeline status is `tail`'s, as it is for that idiom
# everywhere.
coverage:
	cargo llvm-cov 2>&1 | tail -n 80

lint:
	cargo clippy --all-targets -- -D warnings
	cargo fmt --check

fmt:
	cargo fmt

check: lint test
	@echo "ALL CHECKS PASSED"

outdated:
	cargo outdated -R

clean:
	cargo clean

setup:
	@command -v rustup > /dev/null 2>&1 || { \
		echo "rustup is not installed. Get it from https://rustup.rs/"; \
		exit 1; \
	}
	@rustup default stable

tag-release:
	@if [ -z "$(VERSION)" ]; then \
		echo "Usage: make tag-release VERSION=<version>"; \
		echo "Example: make tag-release VERSION=0.3.1"; \
		exit 1; \
	fi
	@if ! printf '%s' "$(VERSION)" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$$'; then \
		echo "A version looks like 1.2.3, got: $(VERSION)"; \
		exit 1; \
	fi
	@if [ "$$(git rev-parse --abbrev-ref HEAD)" != "master" ]; then \
		echo "Releases are cut from master, this is $$(git rev-parse --abbrev-ref HEAD)"; \
		exit 1; \
	fi
	@if [ -n "$$(git status --porcelain)" ]; then \
		echo "The working tree is not clean:"; \
		git status --short; \
		exit 1; \
	fi
	@if git rev-parse -q --verify "refs/tags/$(VERSION)" > /dev/null 2>&1; then \
		echo "Tag $(VERSION) already exists"; \
		exit 1; \
	fi
	@VERSION_LINES=$$(grep -c '^version = ' Cargo.toml); \
	if [ "$$VERSION_LINES" != "1" ]; then \
		echo "Expected one 'version =' line in Cargo.toml, found $$VERSION_LINES"; \
		exit 1; \
	fi
	@CURRENT=$$(grep '^version = ' Cargo.toml | sed -E 's/^version = "(.*)"$$/\1/'); \
	if [ "$$CURRENT" = "$(VERSION)" ]; then \
		echo "Cargo.toml is already at $(VERSION)"; \
		exit 1; \
	fi; \
	echo "$$CURRENT -> $(VERSION)"; \
	sed -i.bak -E 's/^version = ".*"/version = "$(VERSION)"/' Cargo.toml && rm -f Cargo.toml.bak; \
	cargo check --quiet; \
	git add Cargo.toml Cargo.lock; \
	git commit -m "release $(VERSION)"; \
	git tag -a "$(VERSION)" -m "release $(VERSION)"; \
	echo; \
	echo "Tagged $(VERSION). Nothing pushed yet:"; \
	echo "  git push origin master && git push origin $(VERSION)"; \
	echo "The workflow leaves the release as a draft; publish it, otherwise the"; \
	echo "installer keeps offering the previous one."
