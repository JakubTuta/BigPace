// The task list and the header, matching crates/engine/src/overview.rs.
import { invoke } from '@tauri-apps/api/core';
import type { Spend } from './settings';

export type Group = 'needs' | 'new' | 'running' | 'waiting' | 'queued' | 'done';

export type TaskIcon = 'needs' | 'running' | 'waiting' | 'paused' | 'queued' | 'done' | 'stopped';

export interface Row {
  id: number;
  title: string;
  project: string;
  group: Group;
  icon: TaskIcon;
  short: string;
  label: string;
  /** The queue it waits in, while it hasn't started. */
  queue: string | null;
  time: string;
}

/** A queue with tasks waiting in it. */
export interface QueueRow {
  name: string;
  /** When its next task starts, in a few words. */
  rule: string;
  paused: boolean;
}

export interface Overview {
  tasks: Row[];
  projects: { name: string; open: number }[];
  queues: QueueRow[];
  counts: { needs: number; running: number; waiting: number };
  /** Set while API credits are what an agent run would be paid with. */
  credits: (Spend & { chosen: boolean; until: string | null }) | null;
  usage: {
    five_hour: number | null;
    resets: string | null;
    weekly: number | null;
    /** When they were read, if that was a while ago. */
    as_of: string | null;
  };
  /** Why agents are blocked, while a task waits for that to be fixed. */
  blocked: string | null;
}

/** Has the plan's limits read again. Does nothing while the window is out of sight. */
export function refreshUsage(): Promise<void> {
  return invoke('refresh_usage');
}

export function readOverview(): Promise<Overview> {
  return invoke<Overview>('overview');
}

export function reorderQueue(name: string, order: number[]): Promise<void> {
  return invoke('reorder_queue', { name, order });
}

export function continueQueue(name: string): Promise<void> {
  return invoke('continue_queue', { name });
}

export function quit(): Promise<void> {
  return invoke('quit');
}
