# Contributing

Thanks for helping. This guide covers building, testing, the code layout and the conventions the code follows. Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) first if you plan to change data collection.

## Requirements

- macOS (Apple Silicon for the power and temperature sensors)
- Rust 1.95 or newer (`rustup update stable`)
- Xcode Command Line Tools (`xcode-select --install`), for `iconutil`, `codesign` and the SDK
- Python 3, only for the pty test scripts and the icon generator

## Build and run

```sh
cargo run --release --bin kestrel          # terminal UI
cargo run --release --bin kestrel-gui      # desktop app, unbundled
scripts/make-app.sh                        # build target/Kestrel.app
scripts/make-app.sh --install              # ...and copy it to ~/Applications
cargo run --release --bin kestrel -- --json | jq '.processes | length'
```

Run either binary with `sudo` to see exact counters for every process.

## Checks before a pull request

```sh
cargo fmt --check
cargo clippy --release --all-targets -- -D warnings
cargo test --release
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --lib
```

For changes to the terminal UI's input or rendering, also run:

```sh
python3 scripts/pty_fuzz.py target/release/kestrel 30 1     # random input; fails if it exits
python3 scripts/pty_smoke.py target/release/kestrel 20      # CPU overhead and clean shutdown
```

To print every terminal screen as text for review:

```sh
KESTREL_DUMP=160 cargo test --release render_all_screens -- --nocapture
```

To time each collector:

```sh
cargo test --release bench_collectors -- --nocapture --ignored
```

[`docs/github-actions-ci.yml`](docs/github-actions-ci.yml) is a ready-made GitHub Actions workflow that runs the same checks. Copy it to `.github/workflows/ci.yml` to enable it. Pushing workflow files needs a token with the `workflow` scope (`gh auth refresh -h github.com -s workflow`).

## Conventions

- **Collection never panics the app.** Sub-collectors run inside `guard()` in `sys/mod.rs`; still, prefer returning `Option`/defaults over `unwrap`. Never `unwrap` data that came from the kernel or a helper process.
- **Unsafe code** is limited to FFI. Every `unsafe` block gets a `// SAFETY:` comment saying why it is sound. Read kernel structures through the bounds-checked readers in `ffi.rs` (`rd_u32`, `rd_cstr`, …) unless the struct layout is declared and verified.
- **New struct layouts or offsets**: verify them against the SDK with a small C program using `sizeof` and `offsetof`, and note the macOS version in a comment.
- **Missing is not zero.** Use `Option` for anything that may be unavailable (permissions, first sample, missing hardware) and render it as `-`.
- **Rates** are computed in the collector from deltas keyed by (pid, start time), never in the UI.
- **Both front ends share the model.** Sorting, filtering, grouping and aggregation belong in `table.rs` with unit tests, not in a UI.
- **Docs**: the library builds with `#![warn(missing_docs)]`. Document units and when a value is `None`.
- **Helper processes** (`nettop`, `ps`) must use absolute paths, have a timeout, and back off on failure.
- **Destructive actions** (signals) always go through a confirmation, and `actions::is_protected` must keep refusing pids 0 and 1.

## Adding a per-process metric

1. Add an `Option<...>` field with a doc comment to `Process` in `src/sys/types.rs`.
2. Fill it in `ProcCollector::sample` (`src/sys/procs.rs`); for rates, add the raw counter to `Counters` and compute the delta.
3. Add a `Col` variant in `src/table.rs` with `title`, `help`, `width`, alignment, and handling in `Agg`, `cmp_rows` and `cell_text`. Add it to `ALL_COLS` and to any preset where it belongs.
4. Mention it in [docs/METRICS.md](docs/METRICS.md).
5. Run the checks above.

## Releasing

1. Bump `version` in `Cargo.toml` and add an entry to [CHANGELOG.md](CHANGELOG.md).
2. `scripts/make-app.sh` builds and ad-hoc signs `target/Kestrel.app`. For distribution to other Macs, sign with a Developer ID and notarize. An ad-hoc signed app downloaded from the internet is blocked by Gatekeeper.
3. Tag the release: `git tag v0.x.y && git push --tags`.
