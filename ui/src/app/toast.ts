import { useEffect, useState } from 'react';

const TOAST_MS = 3500;

/** A short word on what was just done. */
export function useToast() {
  const [toast, setToast] = useState<{ text: string } | null>(null);
  useEffect(() => {
    if (!toast) return;
    // a longer one stays long enough to be read
    const timer = window.setTimeout(
      () => setToast(null),
      Math.max(TOAST_MS, toast.text.length * 60),
    );
    return () => window.clearTimeout(timer);
  }, [toast]);
  const show = (text: string) => setToast(text ? { text } : null);
  return { text: toast?.text, show };
}
