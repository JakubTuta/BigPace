// How notes are told apart and named on screen.
import type { NoteEntry, NoteKind } from '../api';

export const kinds: { value: NoteKind; label: string }[] = [
  { value: 'daily', label: 'Daily' },
  { value: 'weekly', label: 'Weekly' },
  { value: 'monthly', label: 'Monthly' },
];

export const label = (kind: NoteKind) => kinds.find((one) => one.value === kind)?.label ?? kind;
export const keyOf = (note: NoteEntry) => `${note.date}-${note.kind}`;

/** `2026-12-23` as it is read in a list. */
export function dayName(date: string) {
  const [year, month, day] = date.split('-').map(Number);
  return new Date(year, month - 1, day).toLocaleDateString('en-GB', {
    weekday: 'short',
    day: 'numeric',
    month: 'short',
  });
}

/** Today, the way notes are named. */
export function today() {
  const now = new Date();
  const two = (value: number) => String(value).padStart(2, '0');
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}
