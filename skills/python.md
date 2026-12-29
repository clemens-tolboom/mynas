# python

- env and deps: pixi only
- Python is for the build, packaging and commit tools in `bin/`
- run `pixi run ruff check bin` and `pixi run ruff format --check bin`
- type hints welcome, `mypy` optional
- prefer stdlib, add a dep only when it earns its place
- one job per module, small files
- never swallow errors, rclone failures must surface
- call rclone via `subprocess` with a list of args, never `shell=True`
- read config from `~/.config/mynas/mynas.conf`
- no bash scripts for logic
