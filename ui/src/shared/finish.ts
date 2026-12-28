// "When it's done": the choices, and how each is worded on the screens.
import { type Finish } from '../api';

export const finishes: { value: Finish; label: string; short: string }[] = [
  { value: 'pull_request', label: 'Open a PR, I merge it', short: 'open a PR' },
  { value: 'auto_merge', label: 'Merge when checks pass', short: 'merge when checks pass' },
  { value: 'dev_branch', label: 'Merge into my integration branch', short: 'integration branch' },
  { value: 'keep_branch', label: 'Keep the branch, no PR', short: 'keep the branch' },
];

/** Said under a choice of "Merge when checks pass". */
export const autoMergeHint =
  "GitHub merges it if the repository allows that. If not, Big Pace does, while it's running.";
