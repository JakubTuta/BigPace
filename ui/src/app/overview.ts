import { useEffect, useState } from 'react';

import { readOverview, refreshUsage, type Overview } from '../api';
import { usePoll } from '../shared/usePoll';

const REFRESH_MS = 2000;
/** How often the plan's limits are asked for, and how soon again on coming back to the window. */
const USAGE_EVERY_MS = 5 * 60_000;
const USAGE_BACK_MS = 60_000;

/** The latest overview, asked for again every couple of seconds and when `refresh` is called. */
export function useOverview() {
  const [overview, setOverview] = useState<Overview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const refresh = usePoll(
    {
      on: true,
      read: readOverview,
      got: (next) => {
        setOverview(next);
        setError(null);
        return REFRESH_MS;
      },
      failed: (reason) => {
        setError(String(reason));
        return REFRESH_MS;
      },
    },
    [],
  );
  return { overview, error, refresh };
}

/** Keeps the header's limits current. They are the account's, so they move without the app. */
export function useUsage(refresh: () => void) {
  useEffect(() => {
    let asked = 0;
    const read = (after: number) => {
      if (document.hidden || Date.now() - asked < after) return;
      asked = Date.now();
      // without an answer the header keeps the last one, and says how old it is
      refreshUsage().then(refresh, () => {});
    };
    const back = () => read(USAGE_BACK_MS);
    read(0);
    const timer = window.setInterval(() => read(USAGE_EVERY_MS), USAGE_BACK_MS);
    window.addEventListener('focus', back);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener('focus', back);
    };
  }, [refresh]);
}
