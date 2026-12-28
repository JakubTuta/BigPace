// The Notes page, matching crates/engine/src/notes.rs.
import { invoke } from '@tauri-apps/api/core';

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
