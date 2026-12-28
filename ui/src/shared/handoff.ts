import type { Handoff } from '../api';

/** Puts the message on the clipboard, and gives what to tell the person. */
export async function copyHandoff({ text, said }: Handoff): Promise<string> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    throw `Couldn't copy the message. ${said}`.trim();
  }
  return `Copied. Paste it into Claude Code. ${said}`.trim();
}
