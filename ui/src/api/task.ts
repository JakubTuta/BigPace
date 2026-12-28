// One task's page: its card, buttons and tabs, matching crates/engine/src/detail.rs.
import { invoke } from '@tauri-apps/api/core';
import type { NewTask } from './newTask';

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

/** A picture the reviewer took of a task's change, as a data URL. */
export function readPicture(id: number, name: string): Promise<string> {
  return invoke<string>('read_picture', { id, name });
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
