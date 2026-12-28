// A teammate's pull request that waits for your review, and the draft of one. The draft is for
// you to read: nothing is posted to GitHub.
import { useEffect, useState } from 'react';

import { openPull, readReview, type Finding, type ShownReview, type Waiting } from '../api';
import { ErrorLine } from '../shared/ErrorLine';
import { Icon } from '../shared/Icon';

interface Props {
  review: Waiting;
  /** This one is being drafted. */
  drafting: boolean;
  /** Another one is. */
  busy: boolean;
  /** Why drafting failed. */
  error: string | null;
  onDraft: () => void;
  onDone: (message: string) => void;
}

function Findings({ title, findings }: { title: string; findings: Finding[] }) {
  if (findings.length === 0) return null;
  return (
    <section>
      <h2>{title}</h2>
      {findings.map((finding, index) => (
        <p key={index}>
          {finding.file && (
            <>
              <code>
                {finding.file}
                {finding.line != null && `:${finding.line}`}
              </code>{' '}
            </>
          )}
          {finding.description}
        </p>
      ))}
    </section>
  );
}

export function ReviewPanel(props: Props) {
  const { review, drafting, busy, error, onDraft, onDone } = props;
  const [shown, setShown] = useState<ShownReview | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const { project, number, drafted } = review;

  // read again once drafting is over
  useEffect(() => {
    if (drafting) return;
    let latest = true;
    readReview(project, number).then(
      (found) => latest && setShown(found),
      (reason) => latest && setProblem(String(reason)),
    );
    return () => {
      latest = false;
    };
  }, [project, number, drafted, drafting]);

  const copy = (text: string) =>
    navigator.clipboard.writeText(text).then(
      () => onDone('Review copied'),
      () => onDone("Couldn't copy the review"),
    );

  const draft = shown?.draft;
  return (
    <main className="panel">
      <div className="panel-head">
        <div className="panel-state">
          <span className="panel-label">
            <Icon name="review" />
            Waits for your review
          </span>
          <span>{project}</span>
          <button
            type="button"
            className="issue-link layered"
            title="Open on GitHub"
            onClick={() => void openPull(project, number).catch(() => {})}
          >
            Pull request #{number}
          </button>
        </div>
        <h1>{review.title}</h1>
        <p className="panel-note">
          By {review.author}. An agent reads the pull request and drafts a review for you. None of
          its code is run, and nothing is posted to GitHub.
        </p>
        {review.stale && !drafting && (
          <p className="caution-line">
            <Icon name="caution" size={16} />
            The pull request has changed since this draft was made.
          </p>
        )}
      </div>
      <div className="actions">
        <button
          type="button"
          className={draft && !review.stale ? 'button neutral' : 'button light'}
          disabled={drafting || busy}
          title={busy ? 'Another review is being drafted' : undefined}
          onClick={onDraft}
        >
          {draft ? 'Draft again' : 'Draft a review'}
        </button>
        {draft && (
          <button type="button" className="button neutral" onClick={() => void copy(shown.text)}>
            Copy
          </button>
        )}
      </div>
      {drafting && (
        <p className="panel-note" role="status">
          Reading the pull request. This takes a few minutes; you can do other things meanwhile.
        </p>
      )}
      <ErrorLine error={error ?? problem} />
      {draft && !drafting && (
        <div className="reading">
          <section>
            <h2>Summary</h2>
            <p>{draft.summary}</p>
          </section>
          <Findings title="Should change" findings={draft.findings.filter((f) => f.blocking)} />
          <Findings title="Worth a look" findings={draft.findings.filter((f) => !f.blocking)} />
          {draft.questions.length > 0 && (
            <section>
              <h2>Questions</h2>
              {draft.questions.map((question, index) => (
                <p key={index}>{question}</p>
              ))}
            </section>
          )}
          <p className="hint">
            Drafted {shown.made}. Check it before you use it.
            {draft.cut && ' The change was too long to be given whole.'}
          </p>
        </div>
      )}
    </main>
  );
}
