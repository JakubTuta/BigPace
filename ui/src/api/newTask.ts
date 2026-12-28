// The New task form and setup, matching crates/engine/src/newtask.rs.
import { invoke } from '@tauri-apps/api/core';

export type Size = 'small' | 'normal' | 'critical';

export type Finish = 'pull_request' | 'auto_merge' | 'dev_branch' | 'keep_branch';

export interface FinishOption {
  value: Finish;
  label: string;
  unavailable: string | null;
}

export interface NewTask {
  project: string;
  title: string;
  description: string;
  done_when: string[];
  /** The GitHub issue it comes from; `description` is then the issue's text. */
  issue: number | null;
  /** Your own words about the issue. */
  note: string;
  /** The task this is a duplicate of. */
  copy_of: number | null;
  /** The branch to start from; empty for the project's base branch. */
  from_branch: string;
}

export type Model = 'haiku' | 'sonnet' | 'opus';

export type Effort = 'low' | 'medium' | 'high' | 'xhigh' | 'max';

/** A choice for each phase of a task. */
export interface Phases<T> {
  planner: T;
  tester: T;
  implementer: T;
  last_round: T;
  reviewer: T;
}

export type Models = Phases<Model>;

export type Efforts = Phases<Effort>;

/** What is confirmed before a task starts. */
export interface Confirm {
  done_when: string[];
  size: Size;
  plan: boolean;
  approve_plan: boolean;
  tests_first: boolean;
  models: Models;
  efforts: Efforts;
  max_rounds: number;
  finish: Finish;
  start: When;
}

export interface SetupForm {
  done_when: string[];
  size: Size;
  plan: boolean;
  approve_plan: boolean;
  tests_first: boolean;
  models: Models;
  efforts: Efforts;
  max_rounds: number;
  finish: Finish;
  has_tests: boolean;
  /** The task is to set tests up, which a tester does whatever the size. */
  sets_up_tests: boolean;
  usual: Record<Size, { models: Models; efforts: Efforts }>;
  finishes: FinishOption[];
  queues: { name: string; last: string | null }[];
  /** When the usage limit resets, if that is known. */
  reset: string | null;
  queue: string | null;
  time: string | null;
  after_reset: boolean;
}

export function readSetupForm(id: number): Promise<SetupForm> {
  return invoke<SetupForm>('setup_form', { id });
}

export function confirmSetup(id: number, chosen: Confirm, seen: string): Promise<void> {
  return invoke('confirm_setup', { id, chosen, seen });
}

/** A task as the form shows it, matching crates/engine/src/newtask.rs. */
export interface TaskForm {
  project: string;
  title: string;
  description: string;
  done_when: string[];
  issue: number | null;
  note: string;
  /** null for the project's base branch. */
  from_branch: string | null;
}

export function readTaskForm(id: number): Promise<TaskForm> {
  return invoke<TaskForm>('task_form', { id });
}

export function changeTask(id: number, task: NewTask): Promise<{ id: number; title: string }> {
  return invoke('change_task', { id, new: task });
}

export type Advance = 'after_merge' | 'after_pr';

/** When a new task starts. */
export type When =
  | { kind: 'now' }
  | { kind: 'queue'; name: string; advance: Advance | null }
  | { kind: 'after_reset' }
  | { kind: 'at'; time: string };

export interface TaskOptions {
  /** `branches` has the base branch first. A trusted project's tasks start when they are added. */
  projects: { name: string; branches: string[]; trusted: boolean }[];
}

export function readTaskOptions(): Promise<TaskOptions> {
  return invoke<TaskOptions>('new_task_options');
}

export function createTask(task: NewTask): Promise<{ id: number; title: string }> {
  return invoke('create_task', { new: task });
}
