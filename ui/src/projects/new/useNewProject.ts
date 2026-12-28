import { useRef, useState } from 'react';

import {
  readNewProject,
  type NewProjectChoices,
  type NewProjectForm,
  type NewProjectView,
} from '../../api';
import { usePoll } from '../../shared/usePoll';

const WORKING_MS = 1500;

/** What you have typed and not yet sent. It stays while you look at other pages. */
export interface Typed {
  form: Partial<NewProjectForm>;
  answers: string[] | null;
  choices: NewProjectChoices | null;
}

export const nothingTyped: Typed = { form: {}, answers: null, choices: null };

/** The draft, read again while an agent works on it. */
export function useNewProject(shown: boolean, open: boolean, onReady: () => void) {
  const [view, setView] = useState<NewProjectView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const worked = useRef(false);
  const running = !!view?.running;

  const reload = usePoll(
    {
      on: (shown && open) || running,
      read: readNewProject,
      got: (next) => {
        if (worked.current && !next.running && !(shown && open)) onReady();
        worked.current = next.running;
        setView(next);
        setError(null);
        return next.running ? WORKING_MS : null;
      },
      failed: (reason) => {
        setError(String(reason));
        return null;
      },
    },
    [shown, open, running],
  );
  return { view, error, reload };
}
