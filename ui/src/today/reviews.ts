import { useState } from 'react';

import { draftReview } from '../api';

export const reviewKey = (review: { project: string; number: number }) =>
  `${review.project}#${review.number}`;

/**
 * The drafting of a review. Held above the pages, so that a draft carries on while something
 * else is looked at.
 */
export function useDrafting(onDone: (message: string) => void, onDrafted: () => void) {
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
        onDrafted();
      });
  };
  return { drafting, failed, draft };
}
