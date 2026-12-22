# 0011: The app is called Big Pace; the desktop shell

**Date:** 2026-12-22 · **Status:** accepted

**Context.** The user named the app and gave it an icon. Milestone 5 starts.

**Choices and why**

| Choice | Why |
|---|---|
| Rename everything: command, crates, sandbox distribution and scripts, data folder | One name to search for and explain. Cheapest now, before real tasks and data |
| Tauri 2, not the 3.0 alpha | Stable |
| `package.json` at the root, screens in `ui/` | The Tauri tool finds `src-tauri/` from there, and `ui/` holds only screens |
| `build.rs` makes an empty `ui/dist` if there is none | `cargo test` works without Node |
| Drafts for what the design doesn't cover come from Claude, in its style | The user corrects them; fixed model presets in the first version (both the user's choices) |

**Consequences.** A sandbox built under the old name has to be copied (`wsl --export` and `--import`) or built again with a new sign-in.
