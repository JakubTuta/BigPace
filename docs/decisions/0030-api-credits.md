# 0030: Paying with API credits

## Context

Agents ran only on the claude.ai plan. API billing was parked for later, and a login check blocked
anything else. I also buy API credits, and want to use either, choosing in Settings. This replaces
"plan only" in [0017](0017-settings-page.md) and [0019](0019-first-run-setup.md).

## Choice

- **Settings > Billing** chooses the claude.ai plan (the default) or API credits. First-run setup
  asks too.
- **The plan's limit:** tasks wait, as before. A tick, off by default, lets them go on with API
  credits until the limit resets. If the credits can't pay then, they wait for the plan after all.
- **No spending limit in the app.** The pre-paid balance and the Console's limits are the limit. The
  app records what each credit run cost, by Claude's estimate, and shows today and this month.
- **The key** is typed in the app and kept in the sandbox (`~/.config/bigpace/api-key`), checked
  with Anthropic when saved. It is never written on the Windows side or put on a command line. Only
  `bigpace-task api-agent` and `api-auth` give it to Claude, as `ANTHROPIC_API_KEY`.
- **Agents can't read it:** managed settings deny their commands the variable and the key's folder,
  and their file tools are confined to the task folder. `verify.sh` checks both, for free, with a
  stand-in for Anthropic.
- **Each run is checked against the choice.** A run that reports another source of payment than the
  one asked for is stopped.
- **A key, not a Console sign-in.** `claude auth login --console` can't be kept beside the claude.ai
  sign-in: signing in without a key signs the plan out, and switching would mean signing in again.

## Why

Switching should be one click and reversible, so both ways to pay have to stay ready side by side.
Spending money is a decision, so the app never does it unless chosen. In an agent's shell the key
would be worth stealing (it could be written into a file that gets committed), and without the deny
rule that shell could read it, from its environment and from `/proc`.

## Consequences

- The sandbox has to be rebuilt once (`bash scripts/sandbox/provision.sh`) before a key can be
  saved.
- Rebuilding the sandbox from nothing loses the key, as it loses the sign-in.
- The `claude` process itself has the key, as it has the plan's sign-in.
- The cost is an estimate, and a run that was cut off (stopped, paused, out of time) isn't counted.
- A step that moves from plan to credits continues its conversation. That has not been tried
  against Anthropic with a real key.
- With credits chosen, running out of them leaves tasks in "Needs you".
- The sandbox is shared by all data folders, so the key is too.
