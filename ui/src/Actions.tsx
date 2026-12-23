import { useEffect, useRef, useState, type KeyboardEvent } from 'react';

import { act, type Action, type Detail, type TaskIcon } from './api';
import { ErrorLine } from './ErrorLine';
import { TestsTick } from './TestsTick';

interface Props {
  id: number;
  detail: Detail;
  icon: TaskIcon;
  /** No button stands out: the panel has a more important one. */
  quiet: boolean;
  onDone: (message: string) => void;
  /** Opens the form on the task. */
  onForm: (mode: 'edit' | 'copy') => void;
  /** Shows what is wrong with the setup. */
  onFix: () => void;
  /** A button chosen somewhere else, in the row's menu. */
  wanted: Action['kind'] | null;
  onTaken: () => void;
}

/** The task's buttons, or the question that takes their place. */
export function Actions({ id, detail, icon, quiet, onDone, onForm, onFix, wanted, onTaken }: Props) {
  // the question keeps the state it was asked about, so a late answer can't hit another one
  const [asked, setAsked] = useState<{ kind: Action['kind']; seen: string } | null>(null);
  const [text, setText] = useState('');
  const [tests, setTests] = useState(false);
  const [sending, setSending] = useState(false);
  const [actedOn, setActedOn] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const question = detail.actions.find((a) => a.kind === asked?.kind && a.ask);
  // until the task is seen to move, its old buttons can't be pressed again
  const busy = sending || actedOn === detail.seen;

  const close = () => {
    setAsked(null);
    setText('');
    setTests(false);
    setError(null);
  };

  // cancelling puts the keyboard back on the button that asked, once
  const back = useRef<Action['kind'] | null>(null);
  const cancel = () => {
    back.current = asked?.kind ?? null;
    close();
  };

  const send = async (action: Action, seen: string) => {
    setSending(true);
    setError(null);
    try {
      const message = await act(id, {
        kind: action.kind,
        text: action.ask ? text : '',
        tests: action.kind === 'request_changes' && tests,
        seen,
      });
      // these leave the task in the state it is in, so its buttons must work again
      const stays = ['open_pr', 'move_up', 'move_down', 'continue_queue'];
      if (!stays.includes(action.kind)) setActedOn(seen);
      close();
      onDone(message);
    } catch (reason) {
      setError(String(reason));
    }
    setSending(false);
  };

  const press = (action: Action) => {
    if (busy) return;
    if (action.kind === 'edit') return onForm('edit');
    if (action.kind === 'duplicate') return onForm('copy');
    if (action.kind === 'how_to_fix') return onFix();
    if (!action.ask) return void send(action, detail.seen);
    setError(null);
    setAsked({ kind: action.kind, seen: detail.seen });
  };

  useEffect(() => {
    if (!wanted) return;
    onTaken();
    const action = detail.actions.find((a) => a.kind === wanted);
    if (action) press(action);
  }, [wanted]);

  const escape = (event: KeyboardEvent) => {
    if (event.key === 'Escape') cancel();
  };

  if (!detail.actions.length) return null;

  const main = icon === 'needs' ? 'attention' : 'neutral';
  return (
    <div className="actions-block">
      {question?.ask && asked ? (
        <div className="question" onKeyDown={escape}>
          <label htmlFor="answer">{question.ask.question}</label>
          {question.ask.input !== 'none' && (
            <textarea
              id="answer"
              rows={3}
              autoFocus
              value={text}
              onChange={(event) => setText(event.target.value)}
            />
          )}
          {question.kind === 'request_changes' && detail.asks_tests && (
            <TestsTick on={tests} onChange={setTests} />
          )}
          <div className="actions">
            <button
              type="button"
              className="button light"
              disabled={busy || (question.ask.input === 'required' && !text.trim())}
              onClick={() => void send(question, asked.seen)}
            >
              {question.ask.confirm}
            </button>
            <button
              type="button"
              className="button quiet layered"
              autoFocus={question.ask.input === 'none'}
              onClick={cancel}
            >
              {question.ask.cancel}
            </button>
          </div>
        </div>
      ) : (
        <div className="actions">
          {detail.actions.map((action, index) => (
            <button
              key={action.kind}
              type="button"
              className={index === 0 && !quiet ? `button ${main}` : 'button quiet layered'}
              disabled={busy}
              ref={(button) => {
                if (!button || back.current !== action.kind) return;
                back.current = null;
                button.focus();
              }}
              onClick={() => press(action)}
            >
              {action.label}
            </button>
          ))}
        </div>
      )}
      <ErrorLine error={error} />
    </div>
  );
}
