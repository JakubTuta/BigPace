import { useState } from 'react';

import { openPull, type MyPull, type NewIssue, type Row, type Waits } from '../api';
import { ReviewPanel } from './ReviewPanel';
import { reviewKey, useDrafting } from './reviews';
import { Today } from './Today';

interface Props {
  /** Stays mounted when hidden, so that a review being drafted and the open one are kept. */
  shown: boolean;
  needs: Row[] | null;
  waits: Waits | null;
  /** Shows a task on the Tasks page, if the list still has it. */
  onTask: (id: number) => boolean;
  onIssue: (issue: NewIssue) => void;
  onToast: (message: string) => void;
  /** What waits on GitHub is to be read again. */
  onGitHubChanged: () => void;
}

/** What waits for you, with a pull request to review open beside it. */
export function TodayPage(props: Props) {
  const { shown, needs, waits, onTask, onIssue, onToast, onGitHubChanged } = props;
  const reviews = useDrafting(onToast, onGitHubChanged);
  // the pull request that is open beside the list
  const [reviewed, setReviewed] = useState<string | null>(null);

  if (!shown) return null;

  // one that has been reviewed leaves the list, and the panel with it
  const review = waits?.reviews.find((found) => reviewKey(found) === reviewed);
  // the task that opened it says more than GitHub's page does
  const fromPull = (pull: MyPull) => {
    if (pull.task !== null && onTask(pull.task)) return;
    openPull(pull.project, pull.number).catch((reason) => onToast(String(reason)));
  };

  return (
    <div className={review ? 'body today split' : 'body today'}>
      <div className="list-column">
        <Today
          needs={needs}
          waits={waits}
          reviewing={review ? reviewKey(review) : null}
          drafting={reviews.drafting}
          onTask={onTask}
          onPull={fromPull}
          onReview={(found) =>
            setReviewed((now) => (now === reviewKey(found) ? null : reviewKey(found)))
          }
          onIssue={onIssue}
        />
      </div>
      {review && (
        <ReviewPanel
          key={reviewKey(review)}
          review={review}
          drafting={reviews.drafting === reviewKey(review)}
          busy={reviews.drafting !== null && reviews.drafting !== reviewKey(review)}
          error={reviews.failed[reviewKey(review)] ?? null}
          onDraft={() => reviews.draft(review.project, review.number)}
          onDone={onToast}
        />
      )}
    </div>
  );
}
