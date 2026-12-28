import { useState } from 'react';

/** Does things that can fail, and keeps why the last one did, to show. */
export function useAttempt() {
  const [error, setError] = useState<string | null>(null);
  const attempt = (action: Promise<unknown>) => {
    setError(null);
    action.catch((reason) => setError(String(reason)));
  };
  return { error, attempt };
}
