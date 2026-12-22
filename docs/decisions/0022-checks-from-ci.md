# 0022: Check commands from CI files

**Date:** 2026-12-22 · **Status:** accepted

**Context.** What a project's CI runs is what a pull request has to pass. A manifest only hints at it: this repository has no `npm test`, and its CI checks formatting.

**Choices and why**

| Choice | Why |
|---|---|
| GitHub Actions workflows that run on pushes or pull requests, those for pull requests first | They are what gates a change. Release and deploy workflows are not |
| Only lines that are one known command: install, test, lint, types, build, clippy, format check | A wrong guess costs a task. Variables, matrices, pipes, chains and `cd` need more than the line |
| Steps and jobs with a `working-directory` are left | Commands run at the top of the project |
| Linux jobs win over Windows and macOS ones | Checks run on Linux. A plain tool command is still the same elsewhere |
| Python commands only through `uv run` or `poetry run` | A bare `pytest` isn't on the path in the sandbox |
| `--offline` is added to cargo, and `cargo fetch` to the setup | Checks have no network |
| CI wins over the manifest, command by command, and the page says which file each came from | |
| Still only a suggestion | The person confirms the commands, and can try each with **Run once** |

**Consequences.** New dependency: `yaml-rust2`. A project already added keeps its commands; the page shows where the new suggestion differs. Other CI systems are not read.
