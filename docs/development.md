# Working on Big Pace

You need what the [README](../README.md) lists. The Rust version and components come from `rust-toolchain.toml`, and `rustup` installs them by itself.

## Run it

```powershell
npm ci                  # once
npm run app             # the app with live reload
npm run app:build       # builds target\release\Big Pace.exe
cargo build --release -p bigpace    # builds the command line
```

Quit the app from its tray menu before building: Windows locks a running program.

To look at the screens without the app, run `npm run dev` and open <http://localhost:1420/preview.html>: made-up data stands in for the Rust side (`ui/preview/`). `?open=Settings|Documentation` presses those buttons for you, which suits a screenshot.

To try something without touching your own tasks, set `BIGPACE_HOME` to an empty folder. Don't run or delete tasks there: the sandbox folders are shared by task number.

## Check a change

```powershell
npm run build           # type-checks and builds the screens; the app needs them to compile
cargo fmt --all
cargo clippy --all-targets
cargo test
```

None of these needs the sandbox or uses your Claude plan: agents, the sandbox and GitHub are replaced by stand-ins (`FakeAgent`, `LocalSandbox`, `FakeForge`). GitHub Actions runs the same on Windows, for every pull request and every push to `main`, and there a clippy warning fails the run.

After changing `scripts/sandbox/`, rebuild the sandbox and check that it still holds. This restarts the `bigpace` distribution, so let running tasks finish first.

```bash
bash scripts/sandbox/provision.sh
wsl.exe -d bigpace --exec bash -s < scripts/sandbox/verify.sh
cargo test -- --ignored
```

The last line runs the tests that need the real thing. One of them runs an agent, which uses a little of your Claude plan, and one needs `gh` signed in.

See [sandbox.md](sandbox.md) for what the check covers.

## Big Pace working on itself

Its own repository can be a project in the app. The sandbox is Linux, where the app shell (`src-tauri`) doesn't build, so give it check commands that leave the shell out:

| Command | Value |
|---|---|
| Setup | `npm ci && cargo fetch` |
| Test | `cargo test --locked --offline -p bigpace-engine -p bigpace` |
| build | `npm run build` |
| format | `cargo fmt --all --check` |
| clippy | `cargo clippy --locked --all-targets --offline -p bigpace-engine -p bigpace -- -D warnings` |

CI on Windows checks the shell once there is a pull request. See [0035](decisions/0035-big-pace-works-on-itself.md).

## Where things are

The layout of the code and the reasons behind it are in [architecture.md](architecture.md). Each important choice has a short record in [decisions/](decisions/).
