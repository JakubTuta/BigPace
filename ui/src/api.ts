// The one place that talks to the Rust side. The shapes match crates/engine/src/overview.rs and
// detail.rs.
import { invoke } from '@tauri-apps/api/core';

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

export type ActionKind =
  | 'set_up'
  | 'change_setup'
  | 'start'
  | 'approve'
  | 'request_changes'
  | 'answer'
  | 'retry'
  | 'skip_tests'
  | 'pause'
  | 'stop'
  | 'open_pr'
  | 'remove'
  | 'move_up'
  | 'move_down'
  | 'continue_queue'
  | 'edit'
  | 'duplicate'
  | 'delete'
  | 'update'
  | 'how_to_fix'
  | 'take_over'
  | 'hand_off'
  | 'check_back'
  | 'open_in_editor'
  | 'send_edits';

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

export type Tone =
  | 'needs'
  | 'failed'
  | 'caution'
  | 'passed'
  | 'working'
  | 'waiting'
  | 'you'
  | 'plain';

export type TabId = 'task' | 'setup' | 'plan' | 'results' | 'pull_request' | 'timeline';
export type PartId =
  | 'plan'
  | 'results'
  | 'pull_request'
  | 'comments'
  | 'done_when'
  | 'description'
  | 'notes'
  | 'settings'
  | 'timeline';

/** A row in the card that goes to a box in one of the tabs. */
export interface Link {
  title: string;
  note: string;
  tab: TabId;
  part: PartId;
}

/** One piece of the card. */
export type Card =
  | { kind: 'agent'; lines: string[] }
  | { kind: 'text'; heading: string; text: string }
  | { kind: 'question'; text: string }
  | { kind: 'files'; heading: string; files: string[] }
  | { kind: 'command'; heading: string; command: string }
  | { kind: 'links'; links: Link[] };

export interface Criterion {
  text: string;
  met: boolean | null;
  evidence: string | null;
  /** The reviewer's pictures of it, by name. */
  pictures: string[];
}

export interface Round {
  result: 'passed' | 'failed' | 'running' | 'held' | 'stopped';
  text: string;
}

export interface Moment {
  when: string;
  text: string;
  tone: Tone;
}

/** What a box in a tab holds. */
export type Block =
  | { kind: 'text'; text: string }
  /** What setup suggests, to confirm or change. The choices are read apart. */
  | { kind: 'setup'; reason: string }
  | { kind: 'heading'; text: string }
  | { kind: 'steps'; steps: string[] }
  | { kind: 'code'; text: string }
  | { kind: 'rounds'; rounds: Round[] }
  | { kind: 'log'; caption: string; text: string }
  | { kind: 'findings'; findings: { file: string | null; text: string }[] }
  | { kind: 'criteria'; criteria: Criterion[] }
  | { kind: 'comments' }
  | { kind: 'description'; text: string }
  | { kind: 'notes'; notes: string[] }
  | { kind: 'facts'; facts: { name: string; value: string }[] }
  | { kind: 'timeline'; moments: Moment[] };

export interface Part {
  id: PartId;
  title: string;
  /** Says the result, for a closed box. */
  summary: string;
  time: string | null;
  /** When it last changed. */
  changed: number;
  new: boolean;
  blocks: Block[];
}

export interface Tab {
  id: TabId;
  title: string;
  new: boolean;
  parts: Part[];
  /** What to say where there are no boxes. */
  empty: { title: string; text: string } | null;
}

export interface Detail {
  /** Setup has a suggestion to confirm: the card shows it. */
  confirm_setup: boolean;
  seen: string;
  /** The state in full, where the page says more than the list does. */
  label: string | null;
  /** How long the task has been in this state. */
  since: string;
  sentence: string;
  cautions: string[];
  card: Card[];
  actions: Action[];
  stage: { finished: number; current: number | null };
  tabs: Tab[];
  /** The tab to open the task on. */
  opens_on: TabId;
  /** The GitHub issue the task came from. */
  issue: number | null;
  /** Comments on its pull request can be sent to the agents. */
  comments: boolean;
  /** A change asked of its pull request can say that the tests have to change too. */
  asks_tests: boolean;
}

/** The person has looked at a tab: what is in it is no longer new. */
export function seeTab(id: number, tab: TabId): Promise<void> {
  return invoke('see_tab', { id, tab });
}

/** Has the plan's limits read again. Does nothing while the window is out of sight. */
export function refreshUsage(): Promise<void> {
  return invoke('refresh_usage');
}

export function readOverview(): Promise<Overview> {
  return invoke<Overview>('overview');
}

export function readDetail(id: number): Promise<Detail> {
  return invoke<Detail>('detail', { id });
}

/** Does what a button says. Resolves to what to tell the person, which may be nothing. */
export interface Press {
  kind: ActionKind;
  text: string;
  /** "Tests need to change too", with a change that is asked for. */
  tests: boolean;
  /** "Remember this for the project", with what was typed. */
  remember: boolean;
  /** Which state of the task the person was looking at. */
  seen: string;
}

export function act(id: number, press: Press): Promise<string> {
  return invoke<string>('act', { id, ...press });
}

/** A task written out to paste into Claude Code, matching crates/engine/src/handoff.rs. */
export interface Handoff {
  text: string;
  /** Where the work is, and what to watch for. */
  said: string;
}

export function handOff(id: number, seen: string): Promise<Handoff> {
  return invoke('hand_off', { id, seen });
}

export function handOffNew(task: NewTask): Promise<Handoff> {
  return invoke('hand_off_new', { new: task });
}

// The New task form, matching crates/engine/src/newtask.rs.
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

export function reorderQueue(name: string, order: number[]): Promise<void> {
  return invoke('reorder_queue', { name, order });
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

export function continueQueue(name: string): Promise<void> {
  return invoke('continue_queue', { name });
}

export function quit(): Promise<void> {
  return invoke('quit');
}

// The Projects page, matching crates/engine/src/projects.rs.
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

/** A picture the reviewer took of a task's change, as a data URL. */
export function readPicture(id: number, name: string): Promise<string> {
  return invoke<string>('read_picture', { id, name });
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

// The Settings page, matching crates/engine/src/settings.rs and system.rs.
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

/** Something somebody wrote on a task's pull request. */
export interface Comment {
  id: string;
  author: string;
  body: string;
  /** The file and line, for one on the code. */
  place: string | null;
  /** Already given to the agents. */
  sent: boolean;
}

export function readComments(id: number): Promise<Comment[]> {
  return invoke<Comment[]>('read_comments', { id });
}

export function sendComments(id: number, chosen: string[], tests: boolean): Promise<void> {
  return invoke('send_comments', { id, chosen, tests });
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

// The Notes page, matching crates/engine/src/notes.rs.
export type NoteKind = 'daily' | 'weekly' | 'monthly';

export interface NoteEntry {
  kind: NoteKind;
  /** As YYYY-MM-DD. */
  date: string;
}

/** `exists`: there was a note for that day already, and it was left alone. */
export type Written = { wrote: string } | { exists: string };

export function listNotes(): Promise<NoteEntry[]> {
  return invoke<NoteEntry[]>('list_notes');
}

export function readNote(kind: NoteKind, date: string): Promise<string> {
  return invoke<string>('read_note', { kind, date });
}

/** `seen` is the text the person started from: a file changed since is not overwritten. */
export function saveNote(kind: NoteKind, date: string, seen: string, text: string): Promise<void> {
  return invoke('save_note', { kind, date, seen, text });
}

export function writeNote(kind: NoteKind, replace: boolean): Promise<Written> {
  return invoke<Written>('write_note', { kind, replace });
}

export function openNotesFolder(): Promise<void> {
  return invoke('open_notes_folder');
}

export function chooseNotesFolder(): Promise<string | null> {
  return invoke<string | null>('choose_notes_folder');
}

// GitHub issues, matching crates/engine/src/inbox.rs.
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

/** The models a chat can be answered with: those of a task, and Fable. */
export type ChatModel = Model | 'fable';

export interface ChatRow {
  id: number;
  project: string;
  title: string;
  /** How long ago something was last said. */
  time: string;
  running: boolean;
  /** How many tasks were made of it. */
  tasks: number;
  model: ChatModel;
  effort: Effort;
}

export interface Proposal {
  title: string;
  description: string;
  done_when: string[];
  task: number | null;
}

export type Turn =
  | { who: 'you'; text: string }
  | {
      who: 'agent';
      /** Markdown. */
      answer: string;
      tasks: Proposal[];
      looked_up: string[];
      /** Connected servers it had to do without. */
      unreached: string[];
    }
  | { who: 'failed'; why: string };

export interface ChatView {
  id: number;
  project: string;
  title: string;
  model: ChatModel;
  effort: Effort;
  turns: Turn[];
  running: boolean;
  /** What the agent did last, while it answers. */
  doing: string | null;
  /** The tasks made of its proposals that are still there. */
  made: { id: number; title: string; label: string }[];
}

export function readChats(): Promise<ChatRow[]> {
  return invoke<ChatRow[]>('read_chats');
}

export function readChat(id: number): Promise<ChatView> {
  return invoke<ChatView>('read_chat', { id });
}

/** Sends a message; no chat starts a new one. Gives the chat's number. */
export function sendMessage(message: {
  chat: number | null;
  project: string;
  model: ChatModel;
  effort: Effort;
  text: string;
}): Promise<number> {
  return invoke<number>('send_message', { message });
}

export function stopChat(id: number): Promise<void> {
  return invoke('stop_chat', { id });
}

export function deleteChat(id: number): Promise<void> {
  return invoke('delete_chat', { id });
}

export function startProposal(
  chat: number,
  turn: number,
  index: number,
): Promise<{ id: number; title: string }> {
  return invoke('start_proposal', { chat, turn, index });
}

export function startProposals(chat: number, turn: number): Promise<number> {
  return invoke<number>('start_proposals', { chat, turn });
}

export function linkProposal(
  chat: number,
  turn: number,
  index: number,
  task: number,
): Promise<void> {
  return invoke('link_proposal', { chat, turn, index, task });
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

export function changeInstructions(name: string, instructions: string): Promise<void> {
  return invoke<void>('change_instructions', { name, instructions });
}

export function changeServer(name: string, server: string, on: boolean): Promise<void> {
  return invoke('change_server', { name, server, on });
}

/** What you write to begin a new project with. */
export interface NewProjectForm {
  idea: string;
  name: string;
  /** The folder the project's own folder is made in. */
  parent: string;
  /** The project to take the starting point from; null takes the one in Settings. */
  like: string | null;
  github: boolean;
  model: ChatModel;
  effort: Effort;
}

export interface Question {
  question: string;
  /** Suggested ones, the agent's own choice first. */
  answers: string[];
}

/** One of a new project's first tasks. */
export interface Planned {
  title: string;
  description: string;
  done_when: string[];
}

export interface Plan {
  tools: string;
  setup: string;
  test: string;
  claude_md: string;
  tasks: Planned[];
}

export interface NewProjectDraft {
  form: NewProjectForm;
  /** Null until they have been asked; empty where nothing needed asking. */
  questions: Question[] | null;
  answers: string[];
  plan: Plan | null;
  /** Why the last run came to nothing. */
  failed: string | null;
}

export interface NewProjectView {
  draft: NewProjectDraft | null;
  running: boolean;
  /** What the agent did last, while it works. */
  doing: string | null;
  /** Where a new project is made unless you say otherwise. */
  parent: string;
  /** The projects a starting point can be taken from. */
  projects: string[];
  finishes: FinishOption[];
  finish: Finish;
}

/** What you settled on, on the page that shows the plan. */
export interface NewProjectChoices {
  claude_md: string;
  setup: string;
  test: string;
  tasks: Planned[];
  finish: Finish;
  trusted: boolean;
}

export function readNewProject(): Promise<NewProjectView> {
  return invoke<NewProjectView>('read_new_project');
}

export function startNewProject(form: NewProjectForm): Promise<void> {
  return invoke('start_new_project', { form });
}

export function answerNewProject(answers: string[]): Promise<void> {
  return invoke('answer_new_project', { answers });
}

export function stopNewProject(): Promise<void> {
  return invoke('stop_new_project');
}

export function backNewProject(): Promise<void> {
  return invoke('back_new_project');
}

export function discardNewProject(): Promise<void> {
  return invoke('discard_new_project');
}

/** Gives the new project's name. */
export function createNewProject(chosen: NewProjectChoices): Promise<string> {
  return invoke<string>('create_new_project', { chosen });
}

export function chooseParentFolder(): Promise<string | null> {
  return invoke<string | null>('choose_parent_folder');
}
