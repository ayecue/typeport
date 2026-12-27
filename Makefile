CARGO ?= cargo
PNPM ?= pnpm
DOTNET ?= dotnet
OP_LINT_ROOT ?= ../op-lint
REMAN_WORKER = --manifest-path apps/reman-worker/Cargo.toml

HISTORIES = libs/duplex/core tests/duplex/fixtures/*/ libs/duplex/ts/duplex-transport-worker/test/support/*/ \
	tests/typedef/fixtures/*/ tests/typecast/fixtures/*/

.PHONY: all
all: lint test

.PHONY: install
install:
	$(PNPM) install
	$(PNPM) --dir libs/duplex/ts/duplex-client-driver-http exec playwright install chromium
	$(DOTNET) tool restore
	$(DOTNET) restore Typeport.slnx

.PHONY: lint
lint: lint-rust lint-reman-worker lint-ts lint-cs lint-histories lint-release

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

.PHONY: lint-release
lint-release:
	reman check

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
test: test-rust test-reman-worker test-ts test-cs test-scripts test-integration

.PHONY: test-rust
test-rust:
	$(CARGO) nextest run --workspace --no-tests=warn
	$(CARGO) test --workspace --doc

.PHONY: test-reman-worker
test-reman-worker:
	$(CARGO) nextest run $(REMAN_WORKER) --workspace

.PHONY: test-ts
test-ts:
	$(PNPM) typecheck
	$(PNPM) -r test

.PHONY: test-cs
test-cs:
	$(DOTNET) test --solution Typeport.slnx

.PHONY: test-npm
test-npm:
	node --test tests/packages/npm.test.mjs

.PHONY: test-nuget
test-nuget:
	node --test tests/packages/nuget.test.mjs

.PHONY: test-cargo
test-cargo:
	node --test tests/packages/cargo.test.mjs

.PHONY: test-scripts
test-scripts:
	node --test scripts/*.test.mjs apps/vscode/test/*.test.mjs

.PHONY: test-packages
test-packages:
	node tests/packages/run.mjs

.PHONY: test-integration
test-integration:
	$(PNPM) exec tsc --noEmit -p tests
	node --test tests/compatibility.test.mjs

.PHONY: generate
generate:
	UPDATE_RS=1 UPDATE_TS=1 UPDATE_CS=1 UPDATE_GREYSCRIPT=1 $(CARGO) nextest run --workspace --exclude typeport-cli --test '*' \
		-E 'test(/^(rs|ts|cs|greyscript)::/)'
