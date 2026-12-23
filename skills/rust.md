# Rust

- Use Cargo for crates, dependencies and `Cargo.lock`.
- Prefer the standard library. Add dependencies only when useful.
- Keep modules focused and public APIs small.
- Borrow values when practical. Avoid unnecessary clones.
- Return `Result` for recoverable errors. Preserve the underlying cause.
- Before even considering `unsafe` colsult the user
- Isolate `unsafe` code and document its safety requirements.

## Testing

- Keep unit tests beside the code and integration tests in the crate's `tests/`.
- Run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets`
  and `cargo test --workspace`
