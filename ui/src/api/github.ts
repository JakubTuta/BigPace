// What waits on GitHub: issues and reviews, matching crates/engine/src/inbox.rs and
// today.rs.
import { invoke } from '@tauri-apps/api/core';
import type { Row } from './overview';

export interface NewIssue {
  project: string;
  number: number;
  title: string;
}

export interface IssueDraft {
  project: string;
  number: number;
  title: string;
  body: string;
  done_when: string[];
}

/** A teammate's pull request that waits for your review. */
export interface Waiting {
  project: string;
  number: number;
  title: string;
  author: string;
  drafted: boolean;
  /** It has changed since the draft was made. */
  stale: boolean;
}

/** A pull request of your own. */
export interface MyPull {
  project: string;
  number: number;
  title: string;
  draft: boolean;
  /** What stands between it and merging, in a few words each. */
  held: string[];
  /** The task that opened it. */
  task: number | null;
}

/** What waits for you across all projects, matching crates/engine/src/today.rs. */
export interface Waits {
  /** The tasks that need you; the screen takes them from the overview, which is fresher. */
  needs: Row[];
  pulls: MyPull[];
  reviews: Waiting[];
  issues: NewIssue[];
  /** One line per project that couldn't be read. */
  problems: string[];
}

export interface Finding {
  blocking: boolean;
  file: string | null;
  line: number | null;
  description: string;
}

export interface ShownReview {
  draft: {
    summary: string;
    findings: Finding[];
    questions: string[];
    cut: boolean;
  };
  made: string;
  text: string;
}

export function readToday(): Promise<Waits> {
  return invoke<Waits>('read_today');
}

export function readReview(project: string, number: number): Promise<ShownReview | null> {
  return invoke<ShownReview | null>('read_review', { project, number });
}

export function draftReview(project: string, number: number): Promise<ShownReview> {
  return invoke<ShownReview>('draft_review', { project, number });
}

export function openPull(project: string, number: number): Promise<void> {
  return invoke('open_pull', { project, number });
}

export function readIssue(project: string, number: number): Promise<IssueDraft> {
  return invoke<IssueDraft>('read_issue', { project, number });
}

export function openIssue(project: string, number: number): Promise<void> {
  return invoke('open_issue', { project, number });
}
