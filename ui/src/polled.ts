import { useCallback, useEffect, useRef, useState } from 'react';

/** GitHub is asked this often, and when the window comes back after a while. */
const EVERY = 5 * 60_000;
const STALE = 60_000;

/** Something read from GitHub and kept fresh. Read again when the projects change. */
export function usePolled<T>(
  projects: string | undefined,
  read: () => Promise<T>,
  asProblem: (reason: string) => T,
) {
  const [found, setFound] = useState<T | null>(null);
  const asked = useRef(0);
  const latest = useRef(0);
  // the two are the same functions for as long as the app runs
  const reload = useCallback(() => {
    asked.current = Date.now();
    const mine = ++latest.current;
    read().then(
      // an answer that took longer than a later one is out of date
      (answer) => mine === latest.current && setFound(answer),
      (reason) => mine === latest.current && setFound(asProblem(String(reason))),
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
  return { found, reload };
}
