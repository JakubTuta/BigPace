// The New project screens, matching crates/engine/src/newproject.rs.
import { invoke } from '@tauri-apps/api/core';
import type { Effort, Finish, FinishOption } from './newTask';
import type { ChatModel } from './chat';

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
