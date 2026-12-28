import { useEffect, useLayoutEffect, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';

import { confirmSetup, readSetupForm, type SetupForm } from '../../api';
import { Criteria } from '../../shared/Criteria';
import { Choice } from './Choice';
import { FinishChoice, RoundsChoice } from './EndChoices';
import { ModelsChoice } from './ModelsChoice';
import { PlanChoice } from './PlanChoice';
import { SizeChoice } from './SizeChoice';
import { StartChoice } from './StartChoice';
import { confirmation, filledIn, initial, meaning, summary, type Values } from './values';

interface Props {
  id: number;
  /** The state of the task the form was opened on. */
  seen: string;
  /** Tasks being worked on now. */
  running: number;
  onDone: (message: string) => void;
  /** The card's other buttons, which follow "Confirm and start". */
  others: ReactNode;
  /** Where the choices are shown: the Setup tab. */
  slot: HTMLElement | null;
  /** Brings that tab up, where something in it is missing. */
  onShow: () => void;
}

function Fields(props: Props & { form: SetupForm }) {
  const { id, seen, running, onDone, others, slot, onShow, form } = props;
  const [values, setValues] = useState(() => initial(form));
  const [tried, setTried] = useState(false);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const change = (part: Partial<Values>) => setValues((now) => ({ ...now, ...part }));
  const [first] = useState(() => initial(form));
  /** Counts the presses that something missing has stopped. */
  const [stopped, setStopped] = useState(0);
  useLayoutEffect(() => {
    if (stopped) slot?.querySelector('[role="alert"]')?.scrollIntoView({ block: 'center' });
  }, [stopped]);

  const means = meaning(values, form);
  const { finish, tester, keepFixing, criteria, when, missing } = means;
  const problem = (name: keyof typeof missing) =>
    tried && missing[name] ? (
      <p role="alert" className="field-error">
        {missing[name]}
      </p>
    ) : null;

  const send = async () => {
    setTried(true);
    setError(null);
    if (!finish || Object.values(missing).some(Boolean)) {
      onShow();
      setStopped((count) => count + 1);
      return;
    }
    setSending(true);
    try {
      await confirmSetup(id, confirmation(values, means, finish.value), seen);
      onDone(when.kind === 'now' ? 'Started.' : 'Confirmed.');
    } catch (reason) {
      setError(String(reason));
      setSending(false);
    }
  };

  const choice = { values, first, change };

  return (
    <>
      <div className="actions">
        <button
          type="submit"
          form="setup-form"
          className="button attention"
          data-main
          disabled={sending}
        >
          {when.kind === 'now' ? 'Confirm and start' : 'Confirm'}
        </button>
        {others}
      </div>
      <div className="setup-summary">
        <p>{summary(values, form, means)}</p>
        {running > 3 && <p>Parallel tasks use the 5-hour window faster.</p>}
        {error && (
          <p role="alert" className="field-error">
            {error}
          </p>
        )}
      </div>
      {slot &&
        createPortal(
          <form
            id="setup-form"
            className="form setup-list"
            onSubmit={(event) => {
              event.preventDefault();
              void send();
            }}
          >
            <Choice
              name="Done when"
              changed={JSON.stringify(criteria) !== JSON.stringify(filledIn(first.criteria))}
            >
              <Criteria
                bare
                items={values.criteria}
                onChange={(items) => change({ criteria: items })}
                problem={problem('criteria')}
              />
            </Choice>
            <SizeChoice {...choice} form={form} tester={tester} />
            <PlanChoice {...choice} hasTests={form.has_tests} tester={tester} />
            <ModelsChoice {...choice} form={form} tester={tester} keepFixing={keepFixing} />
            <RoundsChoice {...choice} form={form} />
            <FinishChoice {...choice} finishes={form.finishes} finish={finish} />
            <StartChoice {...choice} form={form} means={means} problem={problem} />
          </form>,
          slot,
        )}
    </>
  );
}

/** What setup suggests, for the person to confirm or change before anything is written. */
export function TaskSetup(props: Props) {
  const [form, setForm] = useState<SetupForm | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let stale = false;
    readSetupForm(props.id).then(
      (read) => !stale && setForm(read),
      (reason) => !stale && setError(String(reason)),
    );
    return () => {
      stale = true;
    };
  }, [props.id]);
  if (form) return <Fields {...props} form={form} />;
  // the other buttons don't wait for the choices to be read
  return (
    <>
      <div className="actions">{props.others}</div>
      {error && (
        <p role="alert" className="action-error">
          {error}
        </p>
      )}
    </>
  );
}
