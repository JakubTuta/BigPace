// What the New task form holds, where it is filled in from, and what is sent. No screen code.
import type { IssueDraft, NewTask, TaskForm } from '../api';

export interface Draft {
  project: string;
  /** The branch to start from; empty for the project's base branch. */
  from: string;
  title: string;
  description: string;
  criteria: string[];
  /** Your own words about an issue. */
  note: string;
}

export const empty: Draft = {
  project: '',
  from: '',
  title: '',
  description: '',
  criteria: [''],
  note: '',
};

/** A chat's proposed task, to be changed in New task before it is made. */
export interface Proposed {
  chat: number;
  turn: number;
  index: number;
  project: string;
  title: string;
  description: string;
  done_when: string[];
}

/** What the form starts from, when not from what was last typed. */
export type Seed =
  | { mode: 'issue'; issue: IssueDraft }
  | ({ mode: 'chat' } & Proposed)
  | { mode: 'edit' | 'copy'; id: number; form: TaskForm };

/** The form as a task fills it in. */
function filledFromTask(form: TaskForm): Draft {
  return {
    project: form.project,
    from: form.from_branch ?? '',
    title: form.title,
    description: form.description,
    criteria: form.done_when.length ? form.done_when : [''],
    note: form.note,
  };
}

/** The form as an issue fills it in. */
function filledFromIssue(issue: IssueDraft): Draft {
  return {
    ...empty,
    project: issue.project,
    title: issue.title,
    description: issue.body,
    criteria: issue.done_when.length ? issue.done_when : [''],
  };
}

/** What a seed puts into the form. */
export function filled(seed: Seed): Draft {
  if (seed.mode === 'issue') return filledFromIssue(seed.issue);
  if (seed.mode === 'chat') {
    const { project, title, description, done_when } = seed;
    return { ...empty, project, title, description, criteria: done_when };
  }
  return filledFromTask(seed.form);
}

/** The issue a task comes from. Its text stays as GitHub had it. */
export interface FromIssue {
  number: number;
  body: string;
  /** How many "Done when" lines it came with. */
  listed: number;
}

export function issueOf(seed: Seed | null): FromIssue | null {
  if (!seed || seed.mode === 'chat') return null;
  if (seed.mode === 'issue') {
    const { number, body, done_when } = seed.issue;
    return { number, body, listed: done_when.length };
  }
  const { issue, description } = seed.form;
  return issue === null ? null : { number: issue, body: description, listed: 1 };
}

/** What still has to be filled in, by field. */
export function missingFrom(draft: Draft, hasProject: boolean, issue: FromIssue | null) {
  const criteria = draft.criteria.some((item) => item.trim());
  return {
    project: hasProject ? null : 'Choose a project',
    title: draft.title.trim() ? null : 'Add a title',
    description: issue || draft.description.trim() ? null : 'Describe the task',
    // an issue may come without a list: setup suggests one
    criteria: issue || criteria ? null : 'Add at least one. Tests and the review go by these.',
  };
}

/** The task as it is sent. */
export function toTask(
  draft: Draft,
  project: string,
  issue: FromIssue | null,
  seed: Seed | null,
): NewTask {
  return {
    project,
    from_branch: draft.from,
    title: draft.title,
    description: draft.description,
    done_when: draft.criteria.map((item) => item.trim()).filter(Boolean),
    issue: issue?.number ?? null,
    note: draft.note,
    copy_of: seed?.mode === 'copy' ? seed.id : null,
  };
}
