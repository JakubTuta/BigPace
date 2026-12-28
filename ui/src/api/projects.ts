// The Projects page, matching crates/engine/src/projects.rs.
import { invoke } from '@tauri-apps/api/core';
import type { Finish, FinishOption } from './newTask';

export interface Check {
  name: string;
  command: string;
}

export interface Checks {
  setup: string | null;
  test: string;
  others: Check[];
}

export interface Project {
  /** How agents use its app on screen. */
  screen: Screen | null;
  name: string;
  repo: string;
  base: string;
  github: string | null;
  checks: Checks;
  detected: Checks;
  /** The file each command was found in, by name. */
  sources: Record<string, string>;
  finishes: FinishOption[];
  overrides: Overrides;
  /** What the app's settings give a project that chooses nothing itself. */
  app: { finish: Finish; plan_first: boolean; max_rounds: number };
  missing: boolean;
  /** A file of test values that each task gets a copy of. */
  env_file: string | null;
  gate: Gate;
  /** Its tasks run without confirmations, and their commands may reach the internet. */
  trusted: boolean;
  /** Agents may search the web and read documentation. */
  lookup: boolean;
  /** The connected servers, and whether its agents may use each. */
  servers: { name: string; tools: number; on: boolean }[];
  /** What you wrote for its agents. */
  instructions: string;
  /** The notes the app keeps about it, and when they were last written. */
  memory: string;
  memory_updated: string | null;
  /** Ways to stop a mistake that happened again, waiting for the person. */
  suggestions: Suggestion[];
  branches: string[];
  /** The integration branch. */
  dev_branch: string | null;
}

/** A project's own choices. Null follows the app's settings. */
export interface Overrides {
  finish: Finish | null;
  plan_first: boolean | null;
  max_rounds: number | null;
  risky_paths: string[];
}

/** What a project's changes have to pass: its tests, tests still to be set up, or nothing. */
export type Gate = 'tests' | 'set_up' | 'open';

export interface Scouted {
  checks: Checks;
  /** What the scout went by. */
  why: string;
  screen: Screen | null;
}

/** A check to add as a task, or a rule, for a mistake that happened again. */
export interface Suggestion {
  id: number;
  kind: 'check' | 'rule';
  /** What happened again. */
  mistake: string;
  /** The task's title, or the rule's name. */
  title: string;
  /** The task's description, or what the rule says. */
  text: string;
}

/** How a project's app is started, and where it answers. */
export interface Screen {
  start: string;
  address: string;
}

export interface TriedScreen {
  passed: boolean;
  output: string;
  seconds: number;
  /** The picture, as a data URL. */
  picture: string | null;
}

export interface Found {
  repo: string;
  name: string;
  base: string;
  branches: string[];
  github: string | null;
  checks: Checks;
  /** The file each command was found in, by name. */
  sources: Record<string, string>;
}

export interface Tried {
  passed: boolean;
  output: string;
}

export function readProjects(): Promise<Project[]> {
  return invoke<Project[]>('project_views');
}

export function chooseProjectFolder(): Promise<Found | null> {
  return invoke<Found | null>('choose_project_folder');
}

export function addProject(found: Found, gate: Gate): Promise<string> {
  const { repo, name, base, checks } = found;
  return invoke<string>('add_project', {
    new: { repo, name, base, checks, finish: null, dev_branch: null, gate },
  });
}

export function changeBranches(
  name: string,
  base: string,
  devBranch: string | null,
): Promise<void> {
  return invoke('change_branches', { name, base, devBranch });
}

export function removeProject(name: string): Promise<void> {
  return invoke('remove_project', { name });
}

export function scoutProject(repo: string, base: string): Promise<Scouted> {
  return invoke<Scouted>('scout_project', { repo, base });
}

export function changeChecks(name: string, checks: Checks): Promise<void> {
  return invoke('change_checks', { name, checks });
}

export function changeEnvFile(name: string, path: string | null): Promise<void> {
  return invoke('change_env_file', { name, path });
}

export function changeMemory(name: string, text: string): Promise<void> {
  return invoke('change_memory', { name, text });
}

/** Gives what to tell the person. */
export function acceptSuggestion(name: string, id: number): Promise<string> {
  return invoke('accept_suggestion', { name, id });
}

export function dismissSuggestion(name: string, id: number): Promise<void> {
  return invoke('dismiss_suggestion', { name, id });
}

export function changeTrusted(name: string, on: boolean): Promise<void> {
  return invoke('change_trusted', { name, on });
}

export function changeScreen(name: string, start: string, address: string): Promise<void> {
  return invoke('change_screen', { name, start, address });
}

export function tryScreen(name: string, start: string, address: string): Promise<TriedScreen> {
  return invoke<TriedScreen>('try_screen', { name, start, address });
}

export function changeLookup(name: string, on: boolean): Promise<void> {
  return invoke('change_lookup', { name, on });
}

export function changeOverrides(name: string, overrides: Overrides): Promise<void> {
  return invoke('change_overrides', { name, overrides });
}

export function tryCommand(
  name: string,
  trial: { setup: string | null; command: string | null },
): Promise<Tried> {
  return invoke<Tried>('try_command', { name, trial });
}

export function changeInstructions(name: string, instructions: string): Promise<void> {
  return invoke<void>('change_instructions', { name, instructions });
}

export function changeServer(name: string, server: string, on: boolean): Promise<void> {
  return invoke('change_server', { name, server, on });
}
