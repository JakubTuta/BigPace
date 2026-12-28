import { useCallback, useEffect, useRef, useState } from 'react';

import { readToday, type Waits } from '../api';

/** GitHub is asked this often, and when the window comes back after a while. */
const EVERY = 5 * 60_000;
const STALE = 60_000;

/** What is shown when nothing could be read. */
const unread = (reason: string): Waits => ({
  needs: [],
  pulls: [],
  reviews: [],
  issues: [],
  problems: [`what waits on GitHub: ${reason}`],
});

/**
 * What GitHub has waiting: asked once for the whole app, kept fresh, and read again when the
 * projects change.
 */
export function useWaits(projects: string | undefined) {
  const [found, setFound] = useState<Waits | null>(null);
  const asked = useRef(0);
  const latest = useRef(0);
  const reload = useCallback(() => {
    asked.current = Date.now();
    const mine = ++latest.current;
    readToday().then(
      // an answer that took longer than a later one is out of date
      (answer) => mine === latest.current && setFound(answer),
      (reason) => mine === latest.current && setFound(unread(String(reason))),
    );
  }, []);
  /** Reads again if what was read is no longer fresh. */
  const freshen = useCallback(() => {
    if (asked.current && Date.now() - asked.current > STALE) reload();
  }, [reload]);
  useEffect(() => {
    if (projects === undefined) return;
    reload();
    const timer = setInterval(reload, EVERY);
    window.addEventListener('focus', freshen);
    return () => {
      clearInterval(timer);
      window.removeEventListener('focus', freshen);
    };
  }, [projects, reload, freshen]);
  return { found, reload, freshen };
}
