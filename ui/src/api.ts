// The one place that talks to the Rust side. The shapes match crates/engine/src/overview.rs.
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

export function readOverview(): Promise<Overview> {
  return invoke<Overview>('overview');
}
