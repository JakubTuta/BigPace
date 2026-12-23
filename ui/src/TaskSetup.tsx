import { useEffect, useState } from 'react';

import {
  confirmSetup,
  readAutoMergeRefusal,
  readSetupForm,
  type Advance,
  type Effort,
  type Efforts,
  type Finish,
  type Model,
  type Models,
  type SetupForm,
  type Size,
  type When,
} from './api';
import { Criteria } from './Criteria';
import { effortNames } from './effort';
import { Switch } from './Switch';

const sizes: { value: Size; label: string }[] = [
  { value: 'small', label: 'Small' },
  { value: 'normal', label: 'Normal' },
  { value: 'critical', label: 'Critical' },
];

const phases: { key: keyof Models; label: string }[] = [
  { key: 'planner', label: 'Plan' },
  { key: 'tester', label: 'Tests' },
  { key: 'implementer', label: 'Implement' },
  { key: 'last_round', label: 'Last round' },
  { key: 'reviewer', label: 'Review' },
];

const models: { value: Model; label: string }[] = [
  { value: 'haiku', label: 'Haiku' },
  { value: 'sonnet', label: 'Sonnet' },
  { value: 'opus', label: 'Opus' },
];

const efforts = Object.entries(effortNames) as [Effort, string][];

const outcomes: Record<Finish, string> = {
  pull_request: 'opens a PR',
  auto_merge: 'merges when checks pass',
  dev_branch: 'merges into your integration branch',
  keep_branch: 'keeps the branch',
};

type Start = 'now' | 'queue' | 'reset' | 'time';

const starts: { value: Start; label: string }[] = [
  { value: 'now', label: 'Now' },
  { value: 'queue', label: 'In a queue' },
  { value: 'reset', label: 'After next reset' },
  { value: 'time', label: 'At a time' },
];

/** Stands for a queue that doesn't exist yet; no queue can be called this. */
const NEW_QUEUE = '';

interface Props {
  id: number;
  project: string;
  /** The state of the task the form was opened on. */
  seen: string;
  /** Tasks being worked on now. */
  running: number;
  onDone: (message: string) => void;
}

interface Values {
  criteria: string[];
  size: Size;
  plan: boolean;
  approve: boolean;
  testsFirst: boolean;
  models: Models;
  efforts: Efforts;
  rounds: number;
  finish: Finish;
  start: Start;
  /** An existing queue, or `NEW_QUEUE`. */
  queue: string;
  queueName: string;
  advance: Advance;
  time: string;
}

function initial(form: SetupForm): Values {
  return {
    criteria: form.done_when.length ? form.done_when : [''],
    size: form.size,
    plan: form.plan,
    approve: form.approve_plan,
    testsFirst: form.tests_first,
    models: form.models,
    efforts: form.efforts,
    rounds: form.max_rounds,
    finish: form.finish,
    start: form.queue ? 'queue' : form.after_reset ? 'reset' : form.time ? 'time' : 'now',
    queue: form.queue ?? form.queues[0]?.name ?? NEW_QUEUE,
    queueName: '',
    advance: 'after_merge',
    time: form.time ?? '18:00',
  };
}

function Fields({ id, project, seen, running, onDone, form }: Props & { form: SetupForm }) {
  const [values, setValues] = useState(() => initial(form));
  const [refusal, setRefusal] = useState<{ why: string | null } | null>(null);
  const [tried, setTried] = useState(false);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const change = (part: Partial<Values>) => setValues((now) => ({ ...now, ...part }));

  const critical = values.size === 'critical';
  const onGitHub = form.finishes.some((f) => f.value === 'auto_merge' && !f.unavailable);
  useEffect(() => {
    if (!onGitHub) return;
    let stale = false;
    readAutoMergeRefusal(project).then(
      (why) => !stale && setRefusal({ why }),
      () => !stale && setRefusal({ why: 'GitHub could not be asked' }),
    );
    return () => {
      stale = true;
    };
  }, [onGitHub, project]);

  const finishes = form.finishes.map((finish) => {
    if (finish.value !== 'auto_merge' || finish.unavailable) return finish;
    const why = critical ? 'not for critical tasks' : refusal ? refusal.why : 'asking GitHub';
    return { ...finish, unavailable: why };
  });
  // a choice that no longer fits gives way to the first that does
  const finish =
    finishes.find((f) => f.value === values.finish && !f.unavailable) ??
    finishes.find((f) => !f.unavailable);

  const locked = form.locked ?? (critical ? 'Always on for critical tasks' : null);
  const plan = !!locked || values.plan;
  const approve = !!locked || (values.plan && values.approve);
  const keepFixing = values.rounds > 1;
  const criteria = values.criteria.map((item) => item.trim()).filter(Boolean);
  const existing = form.queues.find((q) => q.name === values.queue);
  // without a known reset there is a time to pick instead
  const byTime = values.start === 'time' || (values.start === 'reset' && !form.reset);
  const when: When = byTime
    ? { kind: 'at', time: values.time }
    : values.start === 'reset'
      ? { kind: 'after_reset' }
      : values.start === 'queue'
        ? {
            kind: 'queue',
            name: existing?.name ?? values.queueName,
            advance: existing ? null : values.advance,
          }
        : { kind: 'now' };
  const missing = {
    criteria: criteria.length ? null : 'Add at least one. The tester writes tests from these.',
    queue:
      values.start === 'queue' && !existing && !values.queueName.trim() ? 'Name the queue' : null,
    time: byTime && !values.time ? 'Pick a time' : null,
  };
  const problem = (name: keyof typeof missing) =>
    tried && missing[name] ? (
      <p role="alert" className="field-error">
        {missing[name]}
      </p>
    ) : null;

  const send = async () => {
    setTried(true);
    setError(null);
    if (!finish || Object.values(missing).some(Boolean)) return;
    setSending(true);
    try {
      await confirmSetup(
        id,
        {
          done_when: criteria,
          size: values.size,
          plan,
          approve_plan: approve,
          tests_first: values.testsFirst,
          // one attempt is made with the model chosen for implementing
          models: keepFixing
            ? values.models
            : { ...values.models, last_round: values.models.implementer },
          efforts: keepFixing
            ? values.efforts
            : { ...values.efforts, last_round: values.efforts.implementer },
          max_rounds: values.rounds,
          finish: finish.value,
          start: when,
        },
        seen,
      );
      onDone(when.kind === 'now' ? 'Started.' : 'Confirmed.');
    } catch (reason) {
      setError(String(reason));
      setSending(false);
    }
  };

  const startsWhen = byTime
    ? `Starts at ${values.time}`
    : values.start === 'reset'
      ? `Starts after the reset at ${form.reset}`
      : values.start !== 'queue'
        ? 'Starts now'
        : existing?.last
          ? `Starts after “${existing.last}”`
          : `Starts now, first in ${existing ? `“${existing.name}”` : 'the new queue'}`;
  const summary = [
    startsWhen,
    !plan ? 'no plan step' : approve ? 'you approve the plan' : 'plans first',
    keepFixing ? `up to ${values.rounds} rounds` : 'one attempt',
    finish && outcomes[finish.value],
  ]
    .filter(Boolean)
    .join(' · ');

  return (
    <form
      className="form task-setup"
      onSubmit={(event) => {
        event.preventDefault();
        void send();
      }}
    >
      <Criteria
        items={values.criteria}
        onChange={(items) => change({ criteria: items })}
        problem={problem('criteria')}
      />
      <div className="field">
        <span className="field-label" id="size">
          Size
        </span>
        <div role="group" aria-labelledby="size" className="choices">
          {sizes.map((size) => (
            <button
              key={size.value}
              type="button"
              className="chip layered"
              aria-pressed={values.size === size.value}
              // each size has its usual models and effort; the suggested one keeps what the
              // form opened with
              onClick={() => {
                const usual = size.value === form.size ? form : form.usual[size.value];
                change({ size: size.value, models: usual.models, efforts: usual.efforts });
              }}
            >
              {size.label}
            </button>
          ))}
        </div>
      </div>
      <div className="setup-pairs">
        <Switch
          name="Write a plan"
          hint={
            locked ??
            (plan ? 'A planner reads the code first' : 'Straight to the change, from what setup saw')
          }
          on={plan}
          locked={!!locked}
          onChange={(on) => change({ plan: on })}
        />
        {plan ? (
          <Switch
            name="Approve the plan"
            hint={locked ?? 'Nothing is written until you do'}
            on={approve}
            locked={!!locked}
            onChange={(on) => change({ approve: on })}
          />
        ) : (
          form.has_tests && (
            <Switch
              name="Write tests first"
              hint="Failing tests before the change"
              on={values.testsFirst}
              onChange={(testsFirst) => change({ testsFirst })}
            />
          )
        )}
      </div>
      <fieldset className="field">
        <legend>Model and effort</legend>
        <p className="hint">Higher effort thinks longer and uses more of your plan.</p>
        <div className="setup-models">
          {phases
            .filter((phase) => plan || phase.key !== 'planner')
            .filter((phase) => keepFixing || phase.key !== 'last_round')
            .map((phase) => (
              <div key={phase.key}>
                <span>{phase.label}</span>
                <select
                  aria-label={`${phase.label}: model`}
                  value={values.models[phase.key]}
                  onChange={(event) =>
                    change({
                      models: { ...values.models, [phase.key]: event.target.value as Model },
                    })
                  }
                >
                  {models.map((model) => (
                    <option key={model.value} value={model.value}>
                      {model.label}
                    </option>
                  ))}
                </select>
                <select
                  aria-label={`${phase.label}: effort`}
                  value={values.efforts[phase.key]}
                  onChange={(event) =>
                    change({
                      efforts: { ...values.efforts, [phase.key]: event.target.value as Effort },
                    })
                  }
                >
                  {efforts.map(([value, name]) => (
                    <option key={value} value={value}>
                      {name}
                    </option>
                  ))}
                </select>
              </div>
            ))}
        </div>
      </fieldset>
      <div className="setup-pairs">
        <div className="field">
          <Switch
            name="Keep fixing"
            hint={keepFixing ? 'Until tests and review pass' : 'One attempt only'}
            on={keepFixing}
            onChange={(on) => change({ rounds: on ? Math.max(form.max_rounds, 3) : 1 })}
          />
          {keepFixing && (
            <label className="stop-after">
              Stop after
              <select
                value={values.rounds}
                onChange={(event) => change({ rounds: Number(event.target.value) })}
              >
                {[2, 3, 4, 5].map((count) => (
                  <option key={count} value={count}>
                    {count} rounds
                  </option>
                ))}
              </select>
            </label>
          )}
        </div>
        <div className="field">
          <label htmlFor="finish">When it's done</label>
          <select
            id="finish"
            value={finish?.value ?? ''}
            onChange={(event) => change({ finish: event.target.value as Finish })}
          >
            {finishes.map((f) => (
              <option key={f.value} value={f.value} disabled={f.unavailable !== null}>
                {f.unavailable ? `${f.label} (${f.unavailable})` : f.label}
              </option>
            ))}
          </select>
        </div>
      </div>
      <div className="field">
        <span className="field-label" id="start">
          Start
        </span>
        <div role="group" aria-labelledby="start" className="choices">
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
      </div>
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
        <div className="setup-pairs">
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
        </div>
      )}
      <div className="setup-confirm">
        <button type="submit" className="button attention" disabled={sending}>
          {when.kind === 'now' ? 'Confirm and start' : 'Confirm'}
        </button>
        <div className="summary">
          <p className="hint">{summary}</p>
          {running > 3 && <p className="hint">Parallel tasks use the 5-hour window faster.</p>}
          {error && (
            <p role="alert" className="field-error">
              {error}
            </p>
          )}
        </div>
      </div>
    </form>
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
  if (error) {
    return (
      <p role="alert" className="action-error">
        {error}
      </p>
    );
  }
  return form && <Fields {...props} form={form} />;
}
