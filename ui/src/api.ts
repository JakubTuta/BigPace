// The one place that talks to the Rust side. The shapes match crates/engine/src/overview.rs and
// detail.rs.
import { invoke } from '@tauri-apps/api/core';

export type Group = 'needs' | 'running' | 'waiting' | 'queued' | 'done';
export type TaskIcon = 'needs' | 'running' | 'waiting' | 'paused' | 'queued' | 'done' | 'stopped';

export interface Row {
  id: number;
  title: string;
  project: string;
  group: Group;
  icon: TaskIcon;
  short: string;
  label: string;
  time: string;
}

export interface Overview {
  tasks: Row[];
  projects: { name: string; open: number }[];
  counts: { needs: number; running: number; waiting: number };
  usage: { five_hour: number | null; resets: string | null; weekly: number | null };
}

export type ActionKind =
  | 'start'
  | 'approve'
  | 'request_changes'
  | 'answer'
  | 'retry'
  | 'pause'
  | 'stop'
  | 'open_pr';

export interface Action {
  kind: ActionKind;
  label: string;
  ask: {
    question: string;
    confirm: string;
    cancel: string;
    input: 'none' | 'optional' | 'required';
  } | null;
}

export interface Detail {
  seen: string;
  sentence: string;
  cautions: string[];
  actions: Action[];
  stage: { finished: number; current: number | null };
  sections: { title: string; lines: string[]; code: string | null }[];
  done_when: { text: string; met: boolean | null; evidence: string | null }[];
  timeline: { when: string; text: string }[];
}

export function readOverview(): Promise<Overview> {
  return invoke<Overview>('overview');
}

export function readDetail(id: number): Promise<Detail> {
  return invoke<Detail>('detail', { id });
}

/** Does what a button says. Resolves to what to tell the person, which may be nothing. */
export function act(id: number, kind: ActionKind, text: string, seen: string): Promise<string> {
  return invoke<string>('act', { id, kind, text, seen });
}

// The New task form, matching crates/engine/src/newtask.rs.
export type Size = 'small' | 'normal' | 'critical';
export type Finish = 'pull_request' | 'auto_merge' | 'dev_branch' | 'keep_branch';

export interface ProjectOptions {
  name: string;
  finishes: { value: Finish; label: string; unavailable: string | null }[];
  finish: Finish;
}

export interface NewTask {
  project: string;
  title: string;
  description: string;
  done_when: string[];
  size: Size;
  plan_first: boolean;
  max_rounds: number;
  finish: Finish;
}

export function readTaskOptions(): Promise<ProjectOptions[]> {
  return invoke<ProjectOptions[]>('new_task_options');
}

export function readAutoMergeRefusal(project: string): Promise<string | null> {
  return invoke<string | null>('auto_merge_refusal', { project });
}

export function createTask(task: NewTask): Promise<{ id: number; title: string }> {
  return invoke('create_task', { new: task });
}

export function quit(): Promise<void> {
  return invoke('quit');
}
