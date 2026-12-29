# Pixi

Run commands from the repository root. Check `[tasks]` in `pixi.toml` first.
For Rust and librclone work, also follow [rust.md](rust.md).

- Use `pixi run check` for routine verification. It runs Rust checks and Ruff on the Python helpers.
- For a focused check, use `pixi run lint`, `pixi run test`, or `pixi run test --test local`.
- Use `pixi run format --check` to inspect Rust formatting. `pixi run format` rewrites Rust files.
- Use `pixi run mynas check` to validate the device config and exclude file.
- For commits, review `scratch/files.json` and follow [git.md](git.md).
  Run `pixi run bin/commit.py`.

If no task fits, use `pixi run <command>`. Avoid direct calls into `.pixi/envs/`
and custom scripts that duplicate existing tasks.
