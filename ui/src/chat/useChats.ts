import { useRef, useState } from 'react';

import { readChat, readChats, type ChatRow, type ChatView } from '../api';
import { usePoll } from '../shared/usePoll';

/** How often the page reads again: while an answer is being written, and otherwise. */
const WRITING_MS = 1500;
const IDLE_MS = 5000;

/** The chats and the open one, read again while the page is looked at or an answer is due. */
export function useChats(shown: boolean, open: number | null, onToast: (message: string) => void) {
  const [rows, setRows] = useState<ChatRow[] | null>(null);
  const [view, setView] = useState<ChatView | null>(null);
  const [error, setError] = useState<string | null>(null);
  // those that were being answered at the last look, to say when one is
  const waiting = useRef(new Set<number>());
  const writing = !!rows?.some((row) => row.running) || !!view?.running;
  const looking = useRef({ shown, open });
  looking.current = { shown, open };

  const reload = usePoll(
    {
      on: shown || writing,
      read: () => Promise.all([readChats(), open === null ? null : readChat(open)]),
      got: ([next, chat]) => {
        for (const row of next) {
          const away = !looking.current.shown || looking.current.open !== row.id;
          if (!row.running && waiting.current.has(row.id) && away) {
            onToast(`The chat about ${row.project} has an answer`);
          }
        }
        waiting.current = new Set(next.filter((row) => row.running).map((row) => row.id));
        setRows(next);
        setView(chat);
        setError(null);
        return writing ? WRITING_MS : IDLE_MS;
      },
      failed: (reason) => {
        setError(String(reason));
        return writing ? WRITING_MS : IDLE_MS;
      },
    },
    [shown, open, writing],
  );
  return { rows, view: view?.id === open ? view : null, error, reload };
}
