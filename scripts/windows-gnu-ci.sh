#!/usr/bin/env bash
set -euo pipefail

# Use the same installed Linux-hosted Rust and Windows standard library for
# validation and releases. The container provides the linker and import libs.
root="${RUNNER_TEMP:?}/windows-toolchain"
cd "${GITHUB_WORKSPACE:?}"
cargo=$(rustup which cargo)
test "${cargo#"${RUSTUP_HOME:?}/toolchains/"}" != "$cargo"

docker run --rm --user "$(id -u):$(id -g)" \
  --mount "type=bind,src=$GITHUB_WORKSPACE,dst=$GITHUB_WORKSPACE" \
  --mount "type=bind,src=$root,dst=$root" \
  --workdir "$GITHUB_WORKSPACE" \
  --env "HOME=$root/home" --env CARGO_HOME --env RUSTUP_HOME \
  --env "RUSTC=${cargo%/cargo}/rustc" --env "RUSTFLAGS=-C target-cpu=x86-64" \
  --entrypoint "$cargo" salty-windows-cross "$@" --locked --target x86_64-pc-windows-gnu
