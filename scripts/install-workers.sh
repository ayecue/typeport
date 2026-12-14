#!/usr/bin/env bash
# The duplex and schema ecosystems come from the worker of this commit, so this repository ignores reman.lock.
set -euo pipefail

cd "$(dirname "$0")/.."

worker_folder=target/workers
# A build of this commit gets a version of its own, so it never replaces a released worker in the shared store.
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' apps/reman-worker/Cargo.toml | head -n 1)+dev.$(git rev-parse --short HEAD)"
binary_suffix=""

case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) binary_suffix=".exe" ;;
esac

cargo build --release --quiet --locked --manifest-path apps/reman-worker/Cargo.toml -p reman-typeport
rm -rf "$worker_folder"
reman workers catalog --version "$version" --output "$worker_folder" \
    "apps/reman-worker/target/release/reman-typeport$binary_suffix"
reman workers update --catalog "typeport=$worker_folder/reman-catalog.json"
reman workers install
