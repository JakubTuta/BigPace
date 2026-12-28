import { useCallback, useEffect, useState, type DependencyList } from 'react';

interface Poll<T> {
  /** Nothing is read while this is false. */
  on: boolean;
  read: () => Promise<T>;
  /** Takes an answer, and says after how many milliseconds to read again; null to stop. */
  got: (value: T) => number | null;
  /** The same for a reading that failed. */
  failed: (reason: unknown) => number | null;
}

/**
 * Reads something again and again. It starts afresh when `on` or one of `deps` changes, and when
 * the function it returns is called. An answer to a reading from before that is dropped.
 */
export function usePoll<T>({ on, read, got, failed }: Poll<T>, deps: DependencyList) {
  const [asked, setAsked] = useState(0);
  useEffect(() => {
    if (!on) return;
    let timer: number;
    let stopped = false;
    const next = async () => {
      let wait: number | null;
      try {
        const value = await read();
        if (stopped) return;
        wait = got(value);
      } catch (reason) {
        if (stopped) return;
        wait = failed(reason);
      }
      if (wait !== null) timer = window.setTimeout(next, wait);
    };
    void next();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
    // the functions are made anew with each render: what they depend on is in `deps`
  }, [on, asked, ...deps]);
  return useCallback(() => setAsked((times) => times + 1), []);
}
