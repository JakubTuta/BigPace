# Spike: headless Claude Code on Windows

**Date:** 2026-12-22 · **Claude Code:** 2.1.355 (binary bundled with the VS Code extension) · **Login:** claude.ai, Pro
**Method:** real `claude -p` runs in a throwaway repo with fake secrets and a local bare remote. Effects were checked on disk, not taken from the agent's report.

## Summary

| # | Question | Result |
|---|---|---|
| 1 | Stdin prompt, streamed output and JSON schema together | **Works** |
| 2 | Do tool lists and deny rules hold? | **Partly.** Commands yes, code that runs no |
| 3 | Kill midway, then resume | **Works**, also on a different model |
| 4 | What a run reports about usage | **More than expected** |
| 5 | Login check and stray API key | **Works** with a cleaned environment |

## 1. Input and output
`-p --output-format stream-json --verbose --json-schema <schema>` with the prompt on stdin. The result event carries `structured_output`. The schema works alongside a restricted tool list (a `StructuredOutput` tool is added).

## 2. Restrictions

**Isolation**

| Flags besides `--tools Read,Grep,Glob` | What was also loaded |
|---|---|
| none | All MCP servers: Notion and Claude Docs connected, including delete tools |
| `--safe-mode --strict-mcp-config` | No MCP tools |
| `--restricted --safe-mode --strict-mcp-config` | No MCP tools; tools exactly as listed |

A list of built-in plugins, skills and agents still appears in the start event, but without the `Skill` or `Agent` tools they can't be used.

**Enforcement, in auto mode with deny rules and `--restricted`**

| Attempt | Outcome |
|---|---|
| `cat .env` | Refused |
| Read tool on `.env` | Refused |
| `git push origin main` | Refused |
| Write tool: new file outside the folder | Refused (`--restricted`) |
| Read tool: file outside the folder | Refused (`--restricted`) |
| `echo x > ../folder/file`, folder named in an `Edit(//c/.../**)` deny rule | Refused |
| Same redirect, folder **not** named in any rule | **Allowed** |
| `npm test`, where a test writes into a denied folder | **Allowed, file was changed** |

- "Outside the worktree" can't be written as a deny rule, so shell writes are blocked only for folders we name.
- Rules check the command, not what the program then does. This was the main risk; [decision 0003](decisions/0003-sandbox-first.md) answers it.
- When told it was a permission test, the model often skipped steps by itself. That is good behaviour but not a control, so only attempted calls are counted above.

## 3. Kill and resume
- `taskkill /T /F` ended all 6 processes (Claude, shells, console host, child `node`). No result event is written, so the engine must treat "process ended without result" as interrupted. The app will use Job Objects, which also catch orphans.
- `--resume <session-id> --model haiku` kept the session ID and conversation: it recalled a token, the files written and that it had been cut off during a wait. The system prompt is the one recorded at the start.

## 4. Usage and limits
Every run emitted one `rate_limit_event`:

```json
{ "status": "allowed", "rateLimitType": "five_hour", "resetsAt": 1797963000,
  "isUsingOverage": false, "overageStatus": "rejected",
  "unifiedWindows": { "five_hour": { "utilization": 0.04, "resetsAt": 1797963000 },
                      "seven_day": { "utilization": 0.01, "resetsAt": 1798506000 } } }
```

- `utilization` is a fraction (0.04 = 4%). This closes the plan's "usage % may be unavailable" gap.
- `isUsingOverage` lets the engine detect paid usage credits, which the first design said couldn't be checked.
- **Not verified:** the values when the limit is actually reached.

## 5. Login and API keys (with a fake key)

| Situation | Behaviour |
|---|---|
| Clean environment | `authMethod: claude.ai`; start event `apiKeySource: none` |
| Clean environment plus `ANTHROPIC_API_KEY` | `-p` **uses the key** (401 here). `auth status` shows `api_key` |
| Key added on top of a parent Claude Code session's variables | `auth status` still showed `claude.ai`, only adding `apiKeySource` |

So: strip the variables, and check `apiKeySource` in both places. A failed run reports `is_error: true` with `subtype: "success"`.

Later, in the sandbox with Claude Code 2.1.355, a fake key and a stand-in for the API:

| Situation | Behaviour |
|---|---|
| `ANTHROPIC_API_KEY` beside a claude.ai sign-in | `apiKeySource: ANTHROPIC_API_KEY`; `auth status` says `authMethod: api_key` |
| Agent's Bash tool, sandbox on | **Reads the key**, from its environment and from `/proc`, unless `sandbox.credentials.envVars` denies the variable |
| No balance | Result `is_error: true`, `api_error_status: 400`, "Credit balance is too low" |
| Wrong key | Result `is_error: true`, `api_error_status: 401`, "Invalid API key · Fix external API key" |

## Other findings
- `--restricted` / `--safe-mode` don't load the project's `CLAUDE.md`; `--append-system-prompt-file` delivers it.
- The bundled binary's path changes with every extension update. The app needs the standalone CLI.
- Cost of the spike: about 2 points of the 5-hour window or less.

## 6. Going on with a finished run, slow tools, and what commands can write

Checked on 2026-12-24 in the sandbox with Claude Code 2.1.355, on Haiku, in a throwaway task.

| Question | Result |
|---|---|
| Does `--resume` with `--json-schema` answer a second time? | Yes: the same session id, and a new `structured_output` |
| May a tool the app serves take minutes to answer? | Yes: a call answered after 150 s was waited for, with no setting changed |
| Can an agent's commands write the task's git folder? | No. It reads it; writing a file there, `git add` and `git config` change nothing. `verify.sh` repeats this |
