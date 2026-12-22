# 0014: The tray, one running copy, and notifications

**Date:** 2026-12-22 · **Status:** accepted

**Context.** The app does the work (0012), so closing its window ended the running step.

**Choices and why**

| Choice | Why |
|---|---|
| Closing the window hides it; Quit is in the tray menu | Work goes on. The first time, a notification says so |
| Quit asks first when a task isn't finished | It would stand still with nothing saying so |
| One running copy; a second start brings the first one forward | With a hidden window, starting the app again is the natural way back to it |
| The engine decides what the tray shows and what is worth a notification (`notices.rs`) | Testable without a window |
| No notification while the window is in front, and none for what you did yourself (pause, stop) | Interrupt only with news |
| Several of a kind make one notification | A limit hit stops every task at once |
| The app registers its name and icon under `HKCU\Software\Classes\AppUserModelId\app.bigpace.desktop` | Windows shows notifications properly for an app without an installer only with this |

**Drafted where the design has nothing** (for the user to correct): the icon marks (diamond for needs you, hourglass for waiting, triangle for running), the menu, the notification wording and the quit question.

**Consequences.** The running app locks its `.exe`: quit it from the tray before building. It doesn't start with Windows; that belongs to Settings. Clicking a notification while the app runs is meant to show the window, and hasn't been tried by hand.
