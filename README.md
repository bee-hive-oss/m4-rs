# m4-rs

[![CI](https://img.shields.io/github/actions/workflow/status/bee-hive-oss/m4-rs/.github/workflows/ci.yml?branch=main&label=CI)](https://github.com/bee-hive-oss/m4-rs/blob/main/.github/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)
[![0/243](https://img.shields.io/badge/official_suite-0%2F243-lightgrey)](SCOREBOARD.md)

Part of [Bee Hive OSS](https://beehive-oss.pages.dev).

A faithful Rust port of [GNU M4](https://www.gnu.org/software/m4/) 1.4.21.
The current official-suite score is 0/243. See [SCOREBOARD.md](SCOREBOARD.md).
The program is meant to match GNU M4: the same messages, exit codes, and
files written. It does not add features beyond that port.

Build and run:

```sh
cargo build
./target/debug/m4 --help
```

## Starter tests

Starter smoke cases live in `tests/cases/` and are scored by
`tests/starter_harness.py`. They cover `--version`, `--help`, and core
behavior. Run them with:

```sh
cargo build
python3 tests/starter_harness.py --cand ./target/debug/m4
```

The script prints `STARTER: passed / total passing`. A still-unfinished
binary is expected to fail core-behavior cases; `--version` and `--help`
should already pass.

## Official GNU test suite

The GNU M4 1.4.21 test files live in `tests/gnu_m4_testsuite/`
(see `ORIGIN.md`). Score this binary with:

```sh
cargo build
tests/run_gnu_testsuite.sh
```

The script prints `passed/total`. A test that fails to start counts as a
failure in that total.

The single entry point for every proof is `./check.sh`. It runs `cargo test`,
`cargo clippy --all-targets -- -D warnings`, the starter harness, and the
official GNU suite. If `cargo` is not on `PATH`, `./check.sh` runs the cargo
steps in a rootless `podman` container built from `Containerfile`.

```sh
./check.sh                 # build and prove the port
./check.sh --self-check    # prove the official harness against real GNU M4 1.4.21
```

## License

GNU General Public License, version 3 or later. See `LICENSE`.

## Credits

Bee, Grok Bot, and Nori.
