# Testing
    cargo fmt --all -- --check
    cargo check --workspace
    cargo test --workspace
    cargo clippy --workspace --all-targets -- -D warnings

13 tests in `crates/firmware/src/download/tests.rs`, using local mock servers and synthetic catalogs.

## Results
None. The code has never been compiled and CI has never run.

Not covered: live Apple catalog, real disk-full, stalled connections, Android.
