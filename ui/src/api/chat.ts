// The Chat page, matching crates/engine/src/chat.rs.
import { invoke } from '@tauri-apps/api/core';
import type { Effort, Model } from './newTask';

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
