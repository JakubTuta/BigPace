import { useCallback, useEffect, useRef, useState } from 'react';

import { readInbox, type Inbox } from './api';

/** GitHub is asked this often, and when the window comes back after a while. */
const EVERY = 5 * 60_000;
const STALE = 60_000;

/** The issues waiting to be made into tasks. Read again when the projects change. */
export function useInbox(projects: string | undefined) {
  const [inbox, setInbox] = useState<Inbox>({ issues: [], problems: [] });
  const asked = useRef(0);
  const latest = useRef(0);
  const reload = useCallback(() => {
    asked.current = Date.now();
    const mine = ++latest.current;
    readInbox().then(
      // an answer that took longer than a later one is out of date
      (found) => mine === latest.current && setInbox(found),
      (reason) => mine === latest.current && setInbox({ issues: [], problems: [String(reason)] }),
    );
  }, []);
  useEffect(() => {
    if (projects === undefined) return;
    reload();
    const timer = setInterval(reload, EVERY);
    const back = () => Date.now() - asked.current > STALE && reload();
    window.addEventListener('focus', back);
    return () => {
      clearInterval(timer);
      window.removeEventListener('focus', back);
    };
  }, [projects, reload]);
  return { ...inbox, reload };
}
