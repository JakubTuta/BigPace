# 0025: Projects without tests, the scout, risky paths and removing a project

## Context

The design lets a project without tests be added in two ways, has an "Ask scout" button for
unclear commands, a "Risky paths" field, and no page for removing a project or changing its
branches.

## Choice

- A project has a **gate**: its tests (the usual case), tests still to be set up, or none. A test
  command given later turns the gate on.
- **Without a gate** there is no tester, the implementer may change test files, and every task
  carries a warning, so the app never merges it by itself.
- **Setting tests up:** the tester may also change manifests and test configuration (never CI
  files) and names the commands. The task stops at "Needs you" until the person allows them,
  because the setup command runs with network access. Only then are the tests run. The commands
  become the project's own when the pull request is merged.
- **Ask scout** runs Haiku with read-only tools on a fresh copy of the base branch, only when
  pressed. It fills fields; nothing it says is used until the person confirms it.
- **Risky paths** are told to the planner as risky areas, and code adds a warning when a change
  touches one, whatever the planner said.
- **Removing** a project needs all its tasks finished. It forgets them too; the folder and its
  branches stay.

## Why

An agent's command is untrusted text, so a person reads it before it runs. A warning is what
keeps an unproven or risky change from merging by itself: code decides that, not a model.

## Consequences

- A setup task whose branch is kept, not merged on GitHub, leaves the project without a command:
  the person types it on the Projects page after merging.
- A second task started before the first is merged sets tests up again.
- The command line adds projects with a test command only, as before.
