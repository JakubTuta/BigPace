import { useEffect, useRef, useState } from 'react';

import {
  changeTask,
  createTask,
  openIssue,
  readAutoMergeRefusal,
  readTaskOptions,
  type Advance,
  type Finish,
  type IssueDraft,
  type Size,
  type TaskForm,
  type TaskOptions,
  type When,
} from './api';
import { Dialog } from './Dialog';
import { Icon } from './Icon';
import { Switch } from './Switch';

const sizes: { value: Size; label: string; hint: string }[] = [
  { value: 'small', label: 'Small', hint: 'Sonnet does everything.' },
  {
    value: 'normal',
    label: 'Normal',
    hint: 'Opus plans and reviews. Sonnet writes, with Opus in the last round.',
  },
  { value: 'critical', label: 'Critical', hint: 'Opus does everything except the tests.' },
];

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

interface Draft {
  project: string;
  title: string;
  description: string;
  criteria: string[];
  size: Size;
  /** Null, here and below, for what the project does by itself. */
  planFirst: boolean | null;
  keepFixing: boolean | null;
  rounds: number | null;
  finish: Finish | null;
  start: Start;
  /** An existing queue, or `NEW_QUEUE`. Null for the first there is. */
  queue: string | null;
  queueName: string;
  advance: Advance;
  time: string;
  /** Your own words about an issue. */
  note: string;
}

const empty: Draft = {
  project: '',
  title: '',
  description: '',
  criteria: [''],
  size: 'normal',
  planFirst: null,
  keepFixing: null,
  rounds: null,
  finish: null,
  start: 'now',
  queue: null,
  queueName: '',
  advance: 'after_merge',
  time: '18:00',
  note: '',
};

/** What the form starts from, when not from what was last typed. */
export type Seed =
  | { mode: 'issue'; issue: IssueDraft }
  | { mode: 'edit' | 'copy'; id: number; form: TaskForm };

/** The form as a task fills it in. A duplicate starts now, whenever the first one did. */
function filledFromTask(form: TaskForm, mode: 'edit' | 'copy'): Draft {
  const start: Start =
    mode === 'copy'
      ? 'now'
      : form.queue
        ? 'queue'
        : form.after_reset
          ? 'reset'
          : form.time
            ? 'time'
            : 'now';
  return {
    ...empty,
    project: form.project,
    title: form.title,
    description: form.description,
    criteria: form.done_when,
    size: form.size,
    planFirst: form.plan_first,
    keepFixing: form.max_rounds > 1,
    rounds: form.max_rounds > 1 ? form.max_rounds : null,
    finish: form.finish,
    note: form.note,
    start,
    queue: form.queue,
    time: form.time ?? empty.time,
  };
}

/** The form as an issue fills it in. */
function filledFrom(issue: IssueDraft): Draft {
  return {
    ...empty,
    project: issue.project,
    title: issue.title,
    description: issue.body,
    criteria: issue.done_when.length ? issue.done_when : [''],
  };
}

interface Props {
  open: boolean;
  /** The project the list is filtered to, to start from. */
  project: string | null;
  /** Set to start from an issue or a task; what was typed otherwise is kept apart. */
  seed: Seed | null;
  /** Tasks being worked on now. */
  running: number;
  onClose: () => void;
  onCreated: (task: { id: number; title: string }, project: string, changed: boolean) => void;
}

export function NewTask({ open, project, seed, running, onClose, onCreated }: Props) {
  // stays when the dialog closes
  const [own, setOwn] = useState(empty);
  const [quoted, setQuoted] = useState(empty);
  const [filled, setFilled] = useState<Seed | null>(null);
  const draft = seed ? quoted : own;
  const setDraft = seed ? setQuoted : setOwn;
  const editing = seed?.mode === 'edit' ? seed : null;
  // the issue the task comes from, and its text, which stays as GitHub had it
  const issue = !seed
    ? null
    : seed.mode === 'issue'
      ? { number: seed.issue.number, body: seed.issue.body, listed: seed.issue.done_when.length }
      : seed.form.issue === null
        ? null
        : { number: seed.form.issue, body: seed.form.description, listed: 1 };
  const [options, setOptions] = useState<TaskOptions>({ projects: [], queues: [], reset: null });
  const { projects, queues, reset } = options;
  const [refusal, setRefusal] = useState<{ project: string; why: string | null } | null>(null);
  const [tried, setTried] = useState(false);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [added, setAdded] = useState<string | null>(null);
  const title = useRef<HTMLInputElement>(null);

  const change = (part: Partial<Draft>) => setDraft((now) => ({ ...now, ...part }));

  // each seed starts the form afresh, before anything is shown
  if (seed !== filled) {
    setFilled(seed);
    setTried(false);
    if (seed) {
      setQuoted(
        seed.mode === 'issue' ? filledFrom(seed.issue) : filledFromTask(seed.form, seed.mode),
      );
    }
  }

  useEffect(() => {
    if (!open) return;
    setAdded(null);
    setError(null);
    if (project) setOwn((now) => (now.title ? now : { ...now, project }));
    readTaskOptions().then(setOptions, (reason) => setError(String(reason)));
  }, [open, project]);

  const chosen = projects.find((p) => p.name === draft.project);
  const critical = draft.size === 'critical';
  const onGitHub = chosen?.finishes.some((f) => f.value === 'auto_merge' && !f.unavailable);

  // GitHub is only asked about the project in hand
  useEffect(() => {
    if (!open || !onGitHub) return;
    let stale = false;
    readAutoMergeRefusal(draft.project).then(
      (why) => !stale && setRefusal({ project: draft.project, why }),
      () => !stale && setRefusal({ project: draft.project, why: 'GitHub could not be asked' }),
    );
    return () => {
      stale = true;
    };
  }, [open, onGitHub, draft.project]);

  const finishes = (chosen?.finishes ?? []).map((finish) => {
    if (finish.value !== 'auto_merge' || finish.unavailable) return finish;
    const why = critical
      ? 'not for critical tasks'
      : refusal?.project === draft.project
        ? refusal.why
        : 'asking GitHub';
    return { ...finish, unavailable: why };
  });
  const wanted = draft.finish ?? chosen?.finish;
  // a choice that doesn't fit, such as after changing the project, gives way to the first that does
  const finish =
    finishes.find((f) => f.value === wanted && !f.unavailable) ??
    finishes.find((f) => !f.unavailable);

  const planFirst = !!issue || critical || (draft.planFirst ?? chosen?.plan_first ?? true);
  const usual = chosen?.max_rounds ?? 3;
  const keepFixing = draft.keepFixing ?? usual > 1;
  const stopAfter = draft.rounds ?? (usual > 1 ? usual : 3);
  const rounds = keepFixing ? stopAfter : 1;
  const criteria = draft.criteria.map((item) => item.trim()).filter(Boolean);
  // a queue that has gone since it was chosen gives way to the first there is
  const queue =
    draft.queue === NEW_QUEUE
      ? NEW_QUEUE
      : (queues.find((q) => q.name === draft.queue)?.name ?? queues[0]?.name ?? NEW_QUEUE);
  const existing = queues.find((q) => q.name === queue);
  // without a known reset there is a time to pick instead
  const byTime = draft.start === 'time' || (draft.start === 'reset' && !reset);
  const when: When = byTime
    ? { kind: 'at', time: draft.time }
    : draft.start === 'reset'
      ? { kind: 'after_reset' }
      : draft.start === 'queue'
        ? {
            kind: 'queue',
            name: existing?.name ?? draft.queueName,
            advance: existing ? null : draft.advance,
          }
        : { kind: 'now' };
  const missing = {
    project: chosen ? null : 'Choose a project',
    title: draft.title.trim() ? null : 'Add a title',
    description: issue || draft.description.trim() ? null : 'Describe the task',
    criteria: criteria.length ? null : 'Add at least one. The tester writes tests from these.',
    queue:
      draft.start === 'queue' && !existing && !draft.queueName.trim() ? 'Name the queue' : null,
    time: byTime && !draft.time ? 'Pick a time' : null,
  };
  const shown = (name: keyof typeof missing) => (tried ? missing[name] : null);
  const invalid = (name: keyof typeof missing) =>
    shown(name) ? { 'aria-invalid': true, 'aria-describedby': `${name}-error` } : {};
  const problem = (name: keyof typeof missing) =>
    shown(name) && (
      <p id={`${name}-error`} role="alert" className="field-error">
        {shown(name)}
      </p>
    );

  const send = async (another: boolean) => {
    setTried(true);
    setError(null);
    setAdded(null);
    if (!chosen || !finish || Object.values(missing).some(Boolean)) return;
    setSending(true);
    try {
      const fields = {
        project: chosen.name,
        title: draft.title,
        description: draft.description,
        done_when: criteria,
        size: draft.size,
        plan_first: planFirst,
        max_rounds: rounds,
        finish: finish.value,
        issue: issue?.number ?? null,
        note: draft.note,
        start: when,
        copy_of: seed?.mode === 'copy' ? seed.id : null,
      };
      const task = await (editing ? changeTask(editing.id, fields) : createTask(fields));
      setTried(false);
      if (!seed) change({ title: '', description: '', criteria: [''] });
      if (another) {
        setAdded(`Created "${task.title}"`);
        title.current?.focus();
        // the next one goes behind this one
        readTaskOptions().then(setOptions, () => {});
        if (when.kind === 'queue') change({ queue: when.name.trim(), queueName: '' });
      } else {
        onClose();
      }
      onCreated(task, chosen.name, !!editing);
    } catch (reason) {
      setError(String(reason));
    }
    setSending(false);
  };

  const startsWhen = byTime
    ? `Starts at ${draft.time}`
    : draft.start === 'reset'
      ? `Starts after the reset at ${reset}`
      : draft.start !== 'queue'
        ? 'Starts now'
        : existing && existing.name === editing?.form.queue
          ? `Keeps its place in “${existing.name}”`
          : existing?.last
          ? `Starts after “${existing.last}”`
          : `Starts now, first in ${existing ? `“${existing.name}”` : 'the new queue'}`;
  const summary = [
    startsWhen,
    planFirst ? 'plans first' : 'no plan step',
    rounds === 1 ? (keepFixing ? '1 round' : 'one attempt') : `up to ${rounds} rounds`,
    finish && outcomes[finish.value],
  ]
    .filter(Boolean)
    .join(' · ');

  return (
    <Dialog open={open} labelledBy="new-task" className="new-task" onClose={onClose}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void send(false);
        }}
      >
        <header>
          <h2 id="new-task">
            {editing
              ? 'Edit task'
              : seed?.mode === 'copy'
                ? 'Duplicate task'
                : issue
                  ? `New task from issue #${issue.number}`
                  : 'New task'}
          </h2>
          <button type="button" className="icon-button layered" aria-label="Close" onClick={onClose}>
            <Icon name="close" />
          </button>
        </header>
        <div className="fields">
          <div className="fields-column">
            <div className="field">
              <label htmlFor="project">Project</label>
              <select
                id="project"
                value={draft.project}
                disabled={!!issue}
                onChange={(event) => change({ project: event.target.value, finish: null })}
                {...invalid('project')}
              >
                <option value="">Choose a project</option>
                {projects.map((p) => (
                  <option key={p.name} value={p.name}>
                    {p.name}
                  </option>
                ))}
              </select>
              {problem('project')}
            </div>
            <div className="field">
              <label htmlFor="title">Title</label>
              <input
                id="title"
                ref={title}
                data-focus
                value={draft.title}
                onChange={(event) => change({ title: event.target.value })}
                {...invalid('title')}
              />
              {problem('title')}
            </div>
            {issue ? (
              <>
                <div className="field">
                  <span className="field-label" id="from-issue">
                    From the issue
                  </span>
                  <div
                    className="issue-text"
                    role="region"
                    aria-labelledby="from-issue"
                    tabIndex={0}
                  >
                    {issue.body.trim() || 'The issue has no description.'}
                  </div>
                  <button
                    type="button"
                    className="button quiet layered open-issue"
                    onClick={() =>
                      void openIssue(draft.project, issue.number).catch((reason) =>
                        setError(String(reason)),
                      )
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
            ) : (
              <div className="field">
                <label htmlFor="description">Description</label>
                <textarea
                  id="description"
                  value={draft.description}
                  onChange={(event) => change({ description: event.target.value })}
                  {...invalid('description')}
                />
                {problem('description')}
              </div>
            )}
            <fieldset className="field">
              <legend>Done when</legend>
              {issue && !issue.listed && (
                <p className="hint">The issue has no "Done when" list. Write what must be true.</p>
              )}
              {draft.criteria.map((item, index) => (
                <div key={index} className="criterion-field">
                  <input
                    aria-label={`Done when, ${index + 1}`}
                    value={item}
                    onChange={(event) =>
                      change({
                        criteria: draft.criteria.map((old, at) =>
                          at === index ? event.target.value : old,
                        ),
                      })
                    }
                    {...(index === 0 ? invalid('criteria') : {})}
                  />
                  {draft.criteria.length > 1 && (
                    <button
                      type="button"
                      className="icon-button layered"
                      aria-label={`Remove "Done when" ${index + 1}`}
                      onClick={() =>
                        change({ criteria: draft.criteria.filter((_, at) => at !== index) })
                      }
                    >
                      <Icon name="close" />
                    </button>
                  )}
                </div>
              ))}
              {problem('criteria')}
              <button
                type="button"
                className="button quiet layered add-another"
                onClick={() => change({ criteria: [...draft.criteria, ''] })}
              >
                <Icon name="plus" size={18} />
                Add another
              </button>
            </fieldset>
          </div>
          <div className="fields-column">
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
                    aria-pressed={draft.size === size.value}
                    onClick={() => change({ size: size.value })}
                  >
                    {size.label}
                  </button>
                ))}
              </div>
              <p className="hint">{sizes.find((size) => size.value === draft.size)?.hint}</p>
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
                    aria-pressed={draft.start === start.value}
                    onClick={() => change({ start: start.value })}
                  >
                    {start.label}
                  </button>
                ))}
              </div>
              {draft.start === 'reset' && !reset && (
                <p className="hint">No reset time is known yet. Pick a time.</p>
              )}
            </div>
            {byTime && (
              <div className="field">
                <label htmlFor="time">Time</label>
                <input
                  id="time"
                  type="time"
                  value={draft.time}
                  onChange={(event) => change({ time: event.target.value })}
                  {...invalid('time')}
                />
                {problem('time')}
              </div>
            )}
            {draft.start === 'queue' && (
              <>
                <div className="field">
                  <label htmlFor="queue">Queue</label>
                  <select
                    id="queue"
                    value={queue}
                    onChange={(event) => change({ queue: event.target.value })}
                  >
                    {queues.map((q) => (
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
                        value={draft.queueName}
                        onChange={(event) => change({ queueName: event.target.value })}
                        {...invalid('queue')}
                      />
                      {problem('queue')}
                    </div>
                    <div className="field">
                      <label htmlFor="advance">Start the next task</label>
                      <select
                        id="advance"
                        value={draft.advance}
                        onChange={(event) => change({ advance: event.target.value as Advance })}
                      >
                        <option value="after_merge">After merge</option>
                        <option value="after_pr">After the PR is opened</option>
                      </select>
                      <p className="hint">
                        {draft.advance === 'after_merge'
                          ? 'The next task starts from the updated base branch.'
                          : "For unrelated tasks. The next task won't see the changes from this one."}
                      </p>
                    </div>
                  </>
                )}
              </>
            )}
            <Switch
              name="Plan first"
              hint={
                issue
                  ? 'Always on for a task from an issue'
                  : critical
                    ? 'Always on for critical tasks'
                    : 'You approve the plan before any code is written'
              }
              on={planFirst}
              locked={!!issue || critical}
              onChange={(on) => change({ planFirst: on })}
            />
            <div className="field">
              <Switch
                name="Keep fixing"
                hint={keepFixing ? 'Until tests and review pass' : 'One attempt only'}
                on={keepFixing}
                onChange={(on) => change({ keepFixing: on })}
              />
              {keepFixing && (
                <label className="stop-after">
                  Stop after
                  <select
                    value={stopAfter}
                    onChange={(event) => change({ rounds: Number(event.target.value) })}
                  >
                    {[1, 2, 3, 4, 5].map((count) => (
                      <option key={count} value={count}>
                        {count === 1 ? '1 round' : `${count} rounds`}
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
                disabled={!chosen}
                onChange={(event) => change({ finish: event.target.value as Finish })}
              >
                {!chosen && <option value="">Choose a project first</option>}
                {finishes.map((f) => (
                  <option key={f.value} value={f.value} disabled={f.unavailable !== null}>
                    {f.unavailable ? `${f.label} (${f.unavailable})` : f.label}
                  </option>
                ))}
              </select>
            </div>
          </div>
        </div>
        <footer>
          <div className="summary">
            <p>{summary}</p>
            {running > 3 && <p>Parallel tasks use the 5-hour window faster.</p>}
            {added && (
              <p role="status" className="added">
                {added}
              </p>
            )}
            {error && (
              <p role="alert" className="field-error">
                {error}
              </p>
            )}
          </div>
          {!seed && (
            <button
              type="button"
              className="button quiet layered"
              disabled={sending}
              onClick={() => void send(true)}
            >
              Create and add another
            </button>
          )}
          <button type="submit" className="button light" disabled={sending}>
            {editing ? 'Save' : 'Create'}
          </button>
        </footer>
      </form>
    </Dialog>
  );
}
