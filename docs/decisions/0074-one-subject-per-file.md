# 0074: One subject per file

**Context.** A few files had grown to hold many unrelated things: `store.rs` (about 100 methods), `pipeline.rs` (every step of a task), `detail.rs`, the command line's `main.rs`, the screens' `api.ts` and `app.css`. Some screens were one component of several hundred lines, in one flat folder. Finding anything meant scrolling, and every task touched the same files.

**Choice.** Each is split by subject, into a folder named after it. The parent keeps what the parts share:

| Parent | Split by |
|---|---|
| `store.rs` | what is kept: tasks, projects, chats, settings, marks, times |
| `pipeline.rs` | step: setup, prepare, plan, tester, implement, review, and the agent runs |
| `detail.rs` | part of the page: card, actions, timeline |
| `github.rs` | the real `gh` and `git`, reading its answers, the lists, text |
| `prompts.rs` | system prompts, the task written out, the message of each step, answer shapes |
| `notes.rs` | files, facts, writing, schedule |
| `projects.rs` | adding, showing, changing, trying a command, the scout |
| `crates/cli/src/main.rs` | command group |
| `ui/src/api/`, `ui/src/styles/` | page of the app |
| the screens' components | a folder per page, with a file per section, step or part; `shared/` for what several use |

**Why.** A change to one step or page now reads and changes one file, which is cheaper for a person and for an agent, and two tasks are less likely to conflict. Nothing changed in behaviour.

**Consequences.**
- New code goes in the file for its subject. A new subject gets a new file.
- `impl Store` and `impl Engine` are spread over several files. A method another file calls is `pub(super)`.
- The order of the imports in `app.css` is the order of the cascade.
- `ui/src/api/index.ts` gives out everything, so screens import from the `api` folder as a whole.
- A page is taken off the screen when another is shown. What has to outlive that is held by a component that stays (those with a `shown` prop) or by a hook in `App`.
- Reading again and again goes through `shared/usePoll.ts`.
