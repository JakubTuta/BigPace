import { openIssue } from '../api';
import type { Draft, FromIssue } from './draft';

interface Props {
  draft: Draft;
  issue: FromIssue;
  change: (part: Partial<Draft>) => void;
  onError: (reason: string) => void;
}

/** The issue's text, which is read and not written, and what you add to it. */
export function IssueFields({ draft, issue, change, onError }: Props) {
  return (
    <>
      <div className="field">
        <span className="field-label" id="from-issue">
          From the issue
        </span>
        <div className="issue-text" role="region" aria-labelledby="from-issue" tabIndex={0}>
          {issue.body.trim() || 'The issue has no description.'}
        </div>
        <button
          type="button"
          className="button quiet layered open-issue"
          onClick={() =>
            void openIssue(draft.project, issue.number).catch((reason) => onError(String(reason)))
          }
        >
          Open on GitHub
        </button>
      </div>
      <div className="field">
        <label htmlFor="note">Anything to add (optional)</label>
        <textarea
          id="note"
          className="note"
          value={draft.note}
          onChange={(event) => change({ note: event.target.value })}
        />
      </div>
    </>
  );
}
