import { useState } from 'react';

import { draftReview, readReviews, type Reviews } from './api';
import { usePolled } from './polled';

export const reviewKey = (review: { project: string; number: number }) =>
  `${review.project}#${review.number}`;

/**
 * The pull requests that wait for your review, and the drafting of one. Held here, so that a
 * draft carries on while something else is looked at.
 */
export function useReviews(projects: string | undefined, onDone: (message: string) => void) {
  const { found, reload } = usePolled<Reviews>(projects, readReviews, (reason) => ({
    waiting: [],
    problems: [reason],
  }));
  const [drafting, setDrafting] = useState<string | null>(null);
  const [failed, setFailed] = useState<Record<string, string>>({});

  const draft = (project: string, number: number) => {
    const key = reviewKey({ project, number });
    setDrafting(key);
    setFailed(({ [key]: _, ...others }) => others);
    draftReview(project, number)
      .then(
        () => onDone(`The review of #${number} is drafted`),
        (reason) => {
          setFailed((now) => ({ ...now, [key]: String(reason) }));
          onDone(`Couldn't draft the review of #${number}`);
        },
      )
      .finally(() => {
        setDrafting(null);
        reload();
      });
  };
  return { waiting: found?.waiting ?? [], problems: found?.problems ?? [], drafting, failed, draft };
}
