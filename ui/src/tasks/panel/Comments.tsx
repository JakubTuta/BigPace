// What people wrote on the task's pull request. Nothing goes to an agent until it is ticked
// and sent.
import { useCallback, useEffect, useRef, useState } from 'react';

import { readComments, sendComments, type Comment } from '../../api';
import { ErrorLine } from '../../shared/ErrorLine';
import { TestsTick } from './TestsTick';

/** GitHub is asked this often, and when the window comes back after a while. */
const EVERY = 2 * 60_000;
const STALE = 30_000;

interface Props {
  id: number;
  asksTests: boolean;
  onDone: (message: string) => void;
  /** Told how many there are, once they have been read. */
  onCount: (count: number) => void;
}

export function Comments({ id, asksTests, onDone, onCount }: Props) {
  const [comments, setComments] = useState<Comment[]>([]);
  const [chosen, setChosen] = useState<string[]>([]);
  const [tests, setTests] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const asked = useRef(0);

  const read = useCallback(() => {
    asked.current = Date.now();
    readComments(id).then(
      (found) => {
        setComments(found);
        onCount(found.length);
        setProblem(null);
      },
      (reason) => setProblem(String(reason)),
    );
  }, [id]);

  useEffect(() => {
    read();
    const timer = setInterval(read, EVERY);
    const back = () => Date.now() - asked.current > STALE && read();
    window.addEventListener('focus', back);
    return () => {
      clearInterval(timer);
      window.removeEventListener('focus', back);
    };
  }, [read]);

  const send = async () => {
    setBusy(true);
    setError(null);
    try {
      await sendComments(id, chosen, tests);
      onDone('Sent. The change is being worked on.');
    } catch (reason) {
      setError(String(reason));
      setBusy(false);
      read();
    }
  };

  if (problem) {
    return (
      <p className="hint" title={problem}>
        Couldn't read the pull request's comments from GitHub.
      </p>
    );
  }
  if (comments.length === 0) return null;
  const unsent = comments.some((comment) => !comment.sent);

  return (
    <div className="comments">
      {unsent && (
        <p className="hint">
          Agents see a comment only if you send it, and get it as a quote. Read it first.
        </p>
      )}
      <ul>
        {comments.map((comment) => {
          const tick = `comment-${comment.id}`;
          return (
            <li key={comment.id}>
              {!comment.sent && (
                <input
                  id={tick}
                  type="checkbox"
                  checked={chosen.includes(comment.id)}
                  onChange={(event) =>
                    setChosen((now) =>
                      event.target.checked
                        ? [...now, comment.id]
                        : now.filter((other) => other !== comment.id),
                    )
                  }
                />
              )}
              <div>
                <div className="comment-head">
                  {comment.sent ? (
                    <strong>{comment.author}</strong>
                  ) : (
                    <label htmlFor={tick}>
                      <strong>{comment.author}</strong>
                    </label>
                  )}
                  {comment.place && <code>{comment.place}</code>}
                  {comment.sent && <span className="hint">Sent to the agents</span>}
                </div>
                <div className="comment-body" tabIndex={0}>
                  {comment.body}
                </div>
              </div>
            </li>
          );
        })}
      </ul>
      {unsent && asksTests && <TestsTick on={tests} onChange={setTests} />}
      {unsent && (
        <div className="actions">
          <button
            type="button"
            className="button neutral"
            disabled={busy || chosen.length === 0}
            onClick={() => void send()}
          >
            Send to agent
          </button>
        </div>
      )}
      <ErrorLine error={error} />
    </div>
  );
}
