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

To try something without touching your own tasks, set `BIGPACE_HOME` to an empty folder. Don't run or delete tasks there: the sandbox folders are shared by task number.

## Check a change

```powershell
npm run build           # type-checks and builds the screens; the app needs them to compile
cargo fmt --all
cargo clippy --all-targets
cargo test
```

None of these needs the sandbox or uses your Claude plan: agents, the sandbox and GitHub are replaced by stand-ins (`FakeAgent`, `LocalSandbox`, `FakeForge`). GitHub Actions runs the same on every push to `main`.

After changing `scripts/sandbox/`, rebuild the sandbox and check that it still holds. This restarts the `bigpace` distribution, so let running tasks finish first.

```bash
bash scripts/sandbox/provision.sh
wsl.exe -d bigpace --exec bash -s < scripts/sandbox/verify.sh
cargo test -- --ignored
```

See [sandbox.md](sandbox.md) for what the check covers.

## Where things are

The layout of the code and the reasons behind it are in [architecture.md](architecture.md). Each important choice has a short record in [decisions/](decisions/).
