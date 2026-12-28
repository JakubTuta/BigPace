import { useState } from 'react';

import { readIssue, readTaskForm, type NewIssue } from '../api';
import type { Seed } from './NewTask';

/** Whether the New task form is open, and what it was opened on. */
export function useNewTaskDialog(onToast: (message: string) => void) {
  const [open, setOpen] = useState(false);
  // what the form is filled in from, while it is: an issue, or a task
  const [seed, setSeed] = useState<Seed | null>(null);

  /** Opens it on what was last typed. */
  const start = () => setOpen(true);
  const startFrom = (from: Seed) => {
    setSeed(from);
    setOpen(true);
  };
  const close = () => {
    setOpen(false);
    setSeed(null);
  };
  const fromIssue = (found: NewIssue) => {
    onToast(`Reading issue #${found.number}`);
    readIssue(found.project, found.number).then(
      (issue) => startFrom({ mode: 'issue', issue }),
      (reason) => onToast(String(reason)),
    );
  };
  const fromTask = (id: number, mode: 'edit' | 'copy') => {
    readTaskForm(id).then(
      (form) => startFrom({ mode, id, form }),
      (reason) => onToast(String(reason)),
    );
  };

  return { open, seed, start, startFrom, close, fromIssue, fromTask };
}
