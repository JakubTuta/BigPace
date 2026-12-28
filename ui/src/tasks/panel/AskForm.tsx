import type { Action } from '../../api';
import { ErrorLine } from '../../shared/ErrorLine';
import { RememberTick } from './RememberTick';
import { TestsTick } from './TestsTick';

interface Tick {
  on: boolean;
  onChange: (on: boolean) => void;
}

interface Props {
  ask: NonNullable<Action['ask']>;
  text: string;
  onText: (text: string) => void;
  /** "Tests need to change too", where that can be said. */
  tests: Tick | null;
  /** "Remember this for the project", where what is typed can be kept. */
  remember: Tick | null;
  busy: boolean;
  onConfirm: () => void;
  onCancel: () => void;
  error: string | null;
}

/** What a button asks before it acts. It takes the place of the card's buttons. */
export function AskForm(props: Props) {
  const { ask, text, onText, tests, remember, busy, onConfirm, onCancel, error } = props;
  return (
    <div className="question" onKeyDown={(event) => event.key === 'Escape' && onCancel()}>
      <label htmlFor="ask">{ask.question}</label>
      {ask.input !== 'none' && (
        <textarea
          id="ask"
          rows={3}
          autoFocus
          value={text}
          onChange={(event) => onText(event.target.value)}
        />
      )}
      {tests && <TestsTick on={tests.on} onChange={tests.onChange} />}
      {ask.input !== 'none' && remember && (
        <RememberTick on={remember.on} onChange={remember.onChange} />
      )}
      <div className="actions">
        <button
          type="button"
          className="button light"
          data-main
          disabled={busy || (ask.input === 'required' && !text.trim())}
          onClick={onConfirm}
        >
          {ask.confirm}
        </button>
        <button
          type="button"
          className="button quiet layered"
          autoFocus={ask.input === 'none'}
          onClick={onCancel}
        >
          {ask.cancel}
        </button>
      </div>
      <ErrorLine error={error} />
    </div>
  );
}
