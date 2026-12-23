# 0036: The app merges where GitHub won't

The rule about critical and risky tasks was removed by
[0040](0040-what-you-chose-is-what-happens.md).

## Context

"Merge when checks pass" was left to GitHub's auto-merge, which a private repository on the free
plan doesn't have. There the choice could not be made at all, although on a solo project merging
by itself is often what is wanted.

## Choice

Where GitHub refuses auto-merge, the app merges the pull request itself once CI passes. It does so
only when all of this holds:

- CI ran on the pull request and passed;
- the pull request is at the commit the app pushed after review, and still targets the base branch;
- the task is neither critical nor risky;
- no reviewer has asked for changes.

Anything else stays for the person to merge. The last two commit rules also hold for merging into
the integration branch.

## Why

GitHub stays the first choice, because it works with the app closed. The app's own merge gives the
same result without a paid plan, and GitHub is told which commit to merge, so a push that lands at
the same moment isn't merged along.

## Consequences

- The app has to be running (open or in the tray) to merge.
- Nothing on GitHub requires the checks. The app waits for them, but you or anyone else can still
  merge without.
- The app no longer asks GitHub about auto-merge while you choose; it finds out after the push.
