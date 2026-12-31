// The Settings page and first-run setup, matching crates/engine/src/settings.rs, rules.rs
// and system.rs.
import { invoke } from '@tauri-apps/api/core';
import type { Effort, Finish, Model } from './newTask';

export interface Settings {
  plan_first: boolean;
  finish: Finish;
  max_rounds: number;
  parallel: number;
  limit_parallel: boolean;
  pause_queue: boolean;
  risky_areas: string[];
  /** The sites agents may read pages from, where a project lets them look things up. */
  doc_sites: string[];
  /** Servers whose tools agents may use, in the projects that say so. */
  mcp_servers: McpServer[];
  /** What you wrote for the agents of every project. */
  instructions: string;
  /** What a new project starts from: your usual rules, commands and tools. */
  starting_point: string;
  /** The model always used for a step; null goes by the size of the task. */
  models: OwnModels;
  credits_off: boolean;
  billing: Billing;
  /** While the plan is at its limit, go on with API credits instead of waiting. */
  switch_at_limit: boolean;
  notes: NoteSettings;
}

/** What agents are paid with: the claude.ai plan, or pre-paid API credits. */
export type Billing = 'plan' | 'credits';

/** Dollars of API credits, as Claude estimates them. */
export interface Spend {
  today: number;
  month: number;
}

/** When a kind of note is written by itself. */
export interface NoteTime {
  on: boolean;
  /** As HH:MM. */
  time: string;
  /** The weekday of a weekly note (1 is Monday), the day of the month of a monthly one. */
  day: number;
}

export interface NoteSettings {
  automatic: boolean;
  /** Null for `dev-notes` in Documents. */
  folder: string | null;
  daily: NoteTime;
  weekly: NoteTime;
  monthly: NoteTime;
}

export interface ModelChoice {
  model: Model;
  effort: Effort;
}

export interface OwnModels {
  planner: Model | null;
  tester: Model | null;
  implementer: Model | null;
  reviewer: Model | null;
}

export interface ModelRow {
  role: string;
  small: ModelChoice;
  normal: ModelChoice;
  critical: ModelChoice;
}

export interface SettingsPage {
  settings: Settings;
  models: ModelRow[];
  start_at_login: boolean;
  /** Where notes go when no folder is chosen. */
  documents_notes: string;
  spent: Spend;
}

export interface Tool {
  id: 'sandbox' | 'claude' | 'gh' | 'git';
  name: string;
  version: string | null;
  found: boolean;
  needed: boolean;
  ok: boolean;
  status: string;
  /** A command that installs it or signs in to it. */
  fix: string | null;
}

export interface SystemCheck {
  at: string;
  tools: Tool[];
}

export function setupNeeded(): Promise<boolean> {
  return invoke<boolean>('setup_needed');
}

export function finishSetup(): Promise<void> {
  return invoke('finish_setup');
}

export type RuleStep = 'planning' | 'writing' | 'review' | 'chat' | 'claude_code';

/** A rule or a skill kept in the app. */
export interface Rule {
  /** 0 until it is saved. */
  id: number;
  name: string;
  description: string;
  text: string;
  on: boolean;
  /** Whether it is read every time, or opened by an agent where it fits. */
  when: 'always' | 'fits';
  steps: RuleStep[];
  /** None means every project. */
  projects: string[];
  /** The other files of an imported skill. */
  files: Record<string, string>;
  source: string | null;
}

export interface RulesPage {
  rules: Rule[];
  suggestions: Rule[];
  always_length: number;
  always_limit: number;
  projects: string[];
}

export function readRules(): Promise<RulesPage> {
  return invoke<RulesPage>('read_rules');
}

export function saveRule(rule: Rule): Promise<RulesPage> {
  return invoke<RulesPage>('save_rule', { rule });
}

export function removeRule(id: number): Promise<RulesPage> {
  return invoke<RulesPage>('remove_rule', { id });
}

/** A skill from a folder or a GitHub link, not saved yet. */
export function readSkill(from: string): Promise<{ rule: Rule; left_out: string[] }> {
  return invoke('read_skill', { from });
}

export function readSettings(): Promise<SettingsPage> {
  return invoke<SettingsPage>('read_settings');
}

export function saveSettings(settings: Settings): Promise<Settings> {
  return invoke<Settings>('save_settings', { settings });
}

export function setStartAtLogin(on: boolean): Promise<boolean> {
  return invoke<boolean>('set_start_at_login', { on });
}

export function setDesktopShortcut(on: boolean): Promise<void> {
  return invoke('set_desktop_shortcut', { on });
}

export function checkSignIn(): Promise<void> {
  return invoke('check_sign_in');
}

export function apiKeySaved(): Promise<boolean> {
  return invoke<boolean>('api_key_saved');
}

/** False if Anthropic could not be reached to check the key; it is saved all the same. */
export function saveApiKey(key: string): Promise<boolean> {
  return invoke<boolean>('save_api_key', { key });
}

export function removeApiKey(): Promise<Settings> {
  return invoke<Settings>('remove_api_key');
}

export function checkSystem(): Promise<SystemCheck> {
  return invoke<SystemCheck>('system_check');
}

/** A server you connected, spoken to over MCP. */
export interface McpServer {
  name: string;
  url: string;
  /** The environment variable its token is in; the token is never saved. */
  token_env: string | null;
  /** The tools agents may use. */
  tools: string[];
}

export interface RemoteTool {
  name: string;
  description: string;
  /** Whether the server says it only reads; null where it says nothing. */
  reads: boolean | null;
}

export function serverTools(server: McpServer): Promise<RemoteTool[]> {
  return invoke<RemoteTool[]>('server_tools', { server });
}
