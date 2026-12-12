# Stands in for reman until it moves to its own repository.

CARGO ?= cargo
PNPM ?= pnpm
DOTNET ?= dotnet
OP_LINT_ROOT ?= ../op-lint
# The reman worker and its ecosystems are a Cargo workspace of their own (apps/reman-worker/README.md).
REMAN_WORKER = --manifest-path apps/reman-worker/Cargo.toml

HISTORIES = libs/duplex/core libs/duplex/fixtures/*/ libs/duplex/ts/duplex-driver-worker/test/support/*/ \
	libs/typedef/fixtures/*/ libs/typecast/rs/typecast-termbase/tests/fixtures/*/

.PHONY: all
all: lint test

.PHONY: install
install:
	$(PNPM) install
	$(PNPM) --filter @typeport/duplex-driver-http exec playwright install chromium
	$(DOTNET) tool restore
	$(DOTNET) restore Typeport.slnx

.PHONY: lint
lint: lint-rust lint-reman-worker lint-ts lint-cs lint-histories lint-versions

.PHONY: lint-rust
lint-rust:
	$(CARGO) clippy --workspace --all-targets -- -D warnings
	$(CARGO) +nightly fmt --all --check

.PHONY: lint-reman-worker
lint-reman-worker:
	$(CARGO) clippy $(REMAN_WORKER) --workspace --all-targets -- -D warnings
	$(CARGO) +nightly fmt $(REMAN_WORKER) --all --check

.PHONY: lint-ts
lint-ts:
	$(PNPM) format:check

.PHONY: lint-cs
lint-cs:
	$(DOTNET) csharpier check .

.PHONY: lint-histories
lint-histories:
	$(CARGO) run --quiet -p typeport-cli -- check $(HISTORIES)

.PHONY: lint-versions
lint-versions:
	node scripts/versions.mjs check

# op-lint runs locally from a checkout next to this repository. It finds this repository's settings by the root
# folder's name, which `--root .` doesn't give it.
.PHONY: lint-op
lint-op:
	$(CARGO) run --quiet --manifest-path "$(OP_LINT_ROOT)/Cargo.toml" -p op-lint -- --root "$(CURDIR)"

.PHONY: format
format:
	$(CARGO) +nightly fmt --all
	$(CARGO) +nightly fmt $(REMAN_WORKER) --all
	$(PNPM) format
	$(DOTNET) csharpier format .

.PHONY: test
test: test-rust test-reman-worker test-ts test-cs

.PHONY: test-rust
test-rust:
	$(CARGO) nextest run --workspace --no-tests=warn
	$(CARGO) test --workspace --doc

.PHONY: test-reman-worker
test-reman-worker:
	$(CARGO) nextest run $(REMAN_WORKER) --workspace

.PHONY: test-ts
test-ts:
	$(PNPM) -r typecheck
	$(PNPM) -r test

.PHONY: test-cs
test-cs:
	$(DOTNET) test --solution Typeport.slnx

.PHONY: test-npm
test-npm:
	node apps/cli/npm/scripts/test-local.mjs

.PHONY: test-nuget
test-nuget:
	node apps/cli/nuget/scripts/test-local.mjs

.PHONY: test-cargo
test-cargo:
	node apps/cli/rust/scripts/test-local.mjs

.PHONY: package
package:
	node scripts/release.mjs pack

# `gh run download <run> --dir $(ARTIFACTS)` downloads the artifacts; .env supplies the tokens.
# `make publish PUBLISH_FLAGS=--dry-run` prints the publication plan.
ARTIFACTS ?= target/release-artifacts
.PHONY: publish
publish:
	node scripts/release.mjs publish --artifacts "$(ARTIFACTS)" $(PUBLISH_FLAGS)

.PHONY: test-release-script
test-release-script:
	node --test scripts/release.test.mjs

.PHONY: test-packages
test-packages:
	node scripts/test-packages.mjs

.PHONY: generate
generate:
	UPDATE_RS=1 UPDATE_TS=1 UPDATE_CS=1 $(CARGO) nextest run --workspace --no-tests=pass --test '*' \
		-E 'test(/^(rs|ts|cs)::/)'
