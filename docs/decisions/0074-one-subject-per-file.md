# 0074: One subject per file

**Context.** A few files had grown to hold many unrelated things: `store.rs` (about 100 methods), `pipeline.rs` (every step of a task), `detail.rs`, the command line's `main.rs`, the screens' `api.ts` and `app.css`. Finding anything meant scrolling, and every task touched the same files.

**Choice.** Each is split by subject, into a folder named after it. The parent keeps what the parts share:

| Parent | Split by |
|---|---|
| `store.rs` | what is kept: tasks, projects, chats, settings, marks, times |
| `pipeline.rs` | step: setup, prepare, plan, tester, implement, review, and the agent runs |
| `detail.rs` | part of the page: card, actions, timeline |
| `crates/cli/src/main.rs` | command group |
| `ui/src/api/`, `ui/src/styles/` | page of the app |

**Why.** A change to one step or page now reads and changes one file, which is cheaper for a person and for an agent, and two tasks are less likely to conflict. Nothing changed in behaviour.

**Consequences.**
- New code goes in the file for its subject. A new subject gets a new file.
- `impl Store` and `impl Engine` are spread over several files. A method another file calls is `pub(super)`.
- The order of the imports in `app.css` is the order of the cascade.
- `ui/src/api/index.ts` gives out everything, so screens import from `./api` as before.
