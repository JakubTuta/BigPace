import type { ReactNode } from 'react';

import type { Advance, SetupForm } from '../../api';
import { Choice } from './Choice';
import { NEW_QUEUE, type ChoiceProps, type Meaning, type Start } from './values';

const starts: { value: Start; label: string }[] = [
  { value: 'now', label: 'Now' },
  { value: 'queue', label: 'In a queue' },
  { value: 'reset', label: 'After next reset' },
  { value: 'time', label: 'At a time' },
];

type Props = ChoiceProps & {
  form: SetupForm;
  means: Meaning;
  /** What to say under a field that is missing. */
  problem: (name: 'queue' | 'time') => ReactNode;
};

export function StartChoice({ values, first, change, form, means, problem }: Props) {
  const { existing, byTime } = means;
  return (
    <Choice name="Start" changed={values.start !== first.start}>
      <div role="group" aria-label="Start" className="choices">
        {starts.map((start) => (
          <button
            key={start.value}
            type="button"
            className="chip layered"
            aria-pressed={values.start === start.value}
            onClick={() => change({ start: start.value })}
          >
            {start.label}
          </button>
        ))}
      </div>
      {values.start === 'reset' && !form.reset && (
        <p className="hint">No reset time is known yet. Pick a time.</p>
      )}
      {byTime && (
        <div className="field">
          <label htmlFor="time">Time</label>
          <input
            id="time"
            type="time"
            value={values.time}
            onChange={(event) => change({ time: event.target.value })}
          />
          {problem('time')}
        </div>
      )}
      {values.start === 'queue' && (
        <>
          <div className="field">
            <label htmlFor="queue">Queue</label>
            <select
              id="queue"
              value={existing ? values.queue : NEW_QUEUE}
              onChange={(event) => change({ queue: event.target.value })}
            >
              {form.queues.map((q) => (
                <option key={q.name} value={q.name}>
                  {q.name}
                </option>
              ))}
              <option value={NEW_QUEUE}>New queue</option>
            </select>
          </div>
          {!existing && (
            <>
              <div className="field">
                <label htmlFor="queue-name">Queue name</label>
                <input
                  id="queue-name"
                  maxLength={40}
                  value={values.queueName}
                  onChange={(event) => change({ queueName: event.target.value })}
                />
                {problem('queue')}
              </div>
              <div className="field">
                <label htmlFor="advance">Start the next task</label>
                <select
                  id="advance"
                  value={values.advance}
                  onChange={(event) => change({ advance: event.target.value as Advance })}
                >
                  <option value="after_merge">After merge</option>
                  <option value="after_pr">After the PR is opened</option>
                </select>
                <p className="hint">
                  {values.advance === 'after_merge'
                    ? 'The next task starts from the updated base branch.'
                    : "For unrelated tasks. The next task won't see the changes from this one."}
                </p>
              </div>
            </>
          )}
        </>
      )}
    </Choice>
  );
}
