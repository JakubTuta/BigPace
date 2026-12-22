# 0024: Changing, duplicating, deleting and finding tasks

**Date:** 2026-12-23 · **Status:** accepted

**Context.** The spec lists edit, remove, delete, duplicate, reorder, search and a right-click menu. The design draws none of them.

**Choices and why**

| Choice | Why |
|---|---|
| **Edit** and **Remove** only before a task starts | After that, agents have worked from the old text |
| **Delete** only a stopped task, after a question that says its work is thrown away | Its work lives in the sandbox folder. A pushed branch or pull request stays |
| A duplicate or an edit of an issue task keeps the issue's text as the app has it, and still plans first | It is someone else's text. A copy must not turn it into your own words |
| Reorder by dragging, with **Move up** and **Move down** buttons too | Everything has to work from the keyboard |
| The right-click menu presses the panel's buttons | One set of actions, and questions are asked in one place |
| Search filters the list by title, project, queue, state and issue number, and doesn't close the open task | |

**Drafted, not in the design.** The search field, the menu and the new buttons.

**Also drafted.** The panel shows a task's settings and the models it used. One banner for the whole app: agents blocked, else GitHub CLI not signed in. The spec's banner about an old Claude Code is left out: the app continues tasks itself, and no minimum version is known.
