// A new project from an idea: the agent asks what it has to and plans the start, you read the
// plan, and only then does the app make the folder, the repository and the first tasks.
import { useEffect, useRef, useState, type FormEvent } from 'react';

import {
  answerNewProject,
  backNewProject,
  chooseParentFolder,
  createNewProject,
  discardNewProject,
  readNewProject,
  startNewProject,
  stopNewProject,
  type ChatModel,
  type Effort,
  type Finish,
  type NewProjectChoices,
  type NewProjectForm,
  type NewProjectView,
  type Planned,
} from './api';
import { modelNames } from './Chat';
import { effortNames } from './effort';
import { ErrorLine } from './ErrorLine';
import { Icon } from './Icon';

const WORKING_MS = 1500;

/** What you have typed and not yet sent. It stays while you look at other pages. */
export interface Typed {
  form: Partial<NewProjectForm>;
  answers: string[] | null;
  choices: NewProjectChoices | null;
}

export const nothingTyped: Typed = { form: {}, answers: null, choices: null };

/** The draft, read again while an agent works on it. */
export function useNewProject(shown: boolean, open: boolean, onReady: () => void) {
  const [view, setView] = useState<NewProjectView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [asked, setAsked] = useState(0);
  const worked = useRef(false);
  const running = !!view?.running;

  useEffect(() => {
    if (!(shown && open) && !running) return;
    let timer: number;
    let stopped = false;
    const read = async () => {
      try {
        const next = await readNewProject();
        if (stopped) return;
        if (worked.current && !next.running && !(shown && open)) onReady();
        worked.current = next.running;
        setView(next);
        setError(null);
        if (next.running) timer = window.setTimeout(read, WORKING_MS);
      } catch (reason) {
        if (!stopped) setError(String(reason));
      }
    };
    void read();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
    // onReady is made anew with each render, and reading doesn't depend on it
  }, [shown, open, running, asked]);

  return { view, error, reload: () => setAsked((times) => times + 1) };
}

interface Props {
  view: NewProjectView | null;
  unread: string | null;
  reload: () => void;
  typed: Typed;
  onTyped: (typed: Typed) => void;
  onClose: () => void;
  onCreated: (name: string) => void;
}

/** `folder` in `parent`, as Windows writes it. */
function inside(parent: string, folder: string) {
  return `${parent.replace(/[\\/]+$/, '')}\\${folder}`;
}

export function NewProject(props: Props) {
  const { view, unread, reload, typed, onTyped } = props;
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  if (!view) {
    return (
      <main className="panel project new-project">
        <ErrorLine error={unread} />
      </main>
    );
  }
  const draft = view.draft;
  const step = draft?.plan ? 3 : draft?.questions?.length ? 2 : 1;

  /** Does `work`, then reads the draft again. */
  const act = (work: () => Promise<void>) => {
    setError(null);
    setBusy(true);
    work()
      .catch((reason) => setError(String(reason)))
      .finally(() => {
        setBusy(false);
        reload();
      });
  };

  const form: NewProjectForm = {
    idea: '',
    name: '',
    parent: view.parent,
    like: null,
    github: true,
    model: 'opus',
    effort: 'medium',
    ...draft?.form,
    ...typed.form,
  };
  const change = (part: Partial<NewProjectForm>) =>
    onTyped({ ...typed, form: { ...typed.form, ...part } });
  // the agent's own choice of each is picked to begin with
  const answers =
    typed.answers ??
    draft?.questions?.map((asked, at) => draft.answers[at] || (asked.answers[0] ?? '')) ??
    [];
  const choices: NewProjectChoices | null = draft?.plan
    ? (typed.choices ?? {
        claude_md: draft.plan.claude_md,
        setup: draft.plan.setup,
        test: draft.plan.test,
        tasks: draft.plan.tasks,
        finish: view.finish,
        trusted: true,
      })
    : null;

  const working = view.running && (
    <p role="status" className="working">
      <span className="state-running">
        <Icon name="running" size={16} />
      </span>
      <span className="working-text">{view.doing ?? 'Getting ready'}</span>
      <button type="button" className="button quiet layered" onClick={() => void stopNewProject()}>
        Stop
      </button>
    </p>
  );
  const problem = (
    <ErrorLine error={error ?? unread ?? (!view.running && draft?.failed ? draft.failed : null)} />
  );
  const back = () =>
    act(async () => {
      await backNewProject();
      onTyped({ ...typed, answers: null, choices: null });
    });

  return (
    <main className="panel project new-project">
      <div className="panel-head">
        <h1>{step === 1 ? 'New project' : draft?.form.name}</h1>
        <p className="hint">
          {step === 1 && 'Step 1 of 3 · your idea'}
          {step === 2 &&
            'Step 2 of 3 · it asks only what changes the plan, three questions at most'}
          {step === 3 && 'Step 3 of 3 · nothing is created until you press the button at the end'}
        </p>
      </div>

      {step === 1 && (
        <Idea
          form={form}
          projects={view.projects}
          disabled={busy || view.running}
          onChange={change}
          onChoose={() =>
            act(async () => {
              const parent = await chooseParentFolder();
              if (parent) change({ parent });
            })
          }
          onNext={() =>
            act(async () => {
              await startNewProject(form);
              onTyped({ ...nothingTyped, form: typed.form });
            })
          }
          onCancel={() =>
            act(async () => {
              if (draft) await discardNewProject();
              onTyped(nothingTyped);
              props.onClose();
            })
          }
        />
      )}

      {step === 2 && draft?.questions && (
        <>
          {draft.questions.map((asked, at) => {
            const answer = answers[at] ?? '';
            const say = (text: string) =>
              onTyped({
                ...typed,
                answers: answers.map((old, other) => (other === at ? text : old)),
              });
            return (
              <div key={at} className="field">
                <label htmlFor={`question-${at}`}>{asked.question}</label>
                <div className="chips">
                  {asked.answers.map((suggested) => (
                    <button
                      key={suggested}
                      type="button"
                      className="chip layered"
                      aria-pressed={answer === suggested}
                      onClick={() => say(suggested)}
                    >
                      {suggested}
                    </button>
                  ))}
                </div>
                <input
                  id={`question-${at}`}
                  autoComplete="off"
                  maxLength={2000}
                  placeholder="Or say it your way"
                  value={asked.answers.includes(answer) ? '' : answer}
                  onChange={(event) => say(event.target.value)}
                />
              </div>
            );
          })}
          <div className="actions">
            <button
              type="button"
              className="button light"
              disabled={busy || view.running}
              onClick={() =>
                act(async () => {
                  await answerNewProject(answers);
                  onTyped({ ...typed, answers, choices: null });
                })
              }
            >
              Show the plan
            </button>
            <button
              type="button"
              className="button quiet layered"
              disabled={busy || view.running}
              onClick={back}
            >
              Back
            </button>
          </div>
        </>
      )}

      {step === 3 && draft?.plan && choices && (
        <Plan
          tools={draft.plan.tools}
          form={draft.form}
          choices={choices}
          finishes={view.finishes}
          busy={busy}
          onChange={(part) => onTyped({ ...typed, choices: { ...choices, ...part } })}
          onBack={back}
          onCreate={() =>
            act(async () => {
              const name = await createNewProject(choices);
              onTyped(nothingTyped);
              props.onCreated(name);
            })
          }
        />
      )}

      {working}
      {problem}
    </main>
  );
}

interface IdeaProps {
  form: NewProjectForm;
  projects: string[];
  disabled: boolean;
  onChange: (part: Partial<NewProjectForm>) => void;
  onChoose: () => void;
  onNext: () => void;
  onCancel: () => void;
}

function Idea({ form, projects, disabled, onChange, onChoose, onNext, onCancel }: IdeaProps) {
  const submit = (event: FormEvent) => {
    event.preventDefault();
    onNext();
  };
  return (
    <form className="fields-column" onSubmit={submit}>
      <div className="field">
        <label htmlFor="new-idea">What should it be?</label>
        <textarea
          id="new-idea"
          rows={5}
          maxLength={10000}
          value={form.idea}
          onChange={(event) => onChange({ idea: event.target.value })}
        />
      </div>
      <div className="field">
        <label htmlFor="new-name">Name</label>
        <input
          id="new-name"
          spellCheck={false}
          autoComplete="off"
          maxLength={60}
          value={form.name}
          onChange={(event) => onChange({ name: event.target.value })}
        />
        <div className="goes-in">
          <p className="hint">
            Goes in <code>{inside(form.parent, form.name || '…')}</code>
          </p>
          <button type="button" className="button quiet layered" onClick={onChoose}>
            Change
          </button>
        </div>
      </div>
      <div className="field">
        <label htmlFor="new-like">Start from</label>
        <select
          id="new-like"
          value={form.like ?? ''}
          onChange={(event) => onChange({ like: event.target.value || null })}
        >
          <option value="">Your starting point (from Settings)</option>
          {projects.map((name) => (
            <option key={name} value={name}>
              The same as {name}
            </option>
          ))}
        </select>
      </div>
      <label className="tick">
        <input
          type="checkbox"
          checked={form.github}
          onChange={(event) => onChange({ github: event.target.checked })}
        />
        <span>Also make a private repository on GitHub</span>
      </label>
      <div className="actions">
        <button
          type="submit"
          className="button light"
          disabled={disabled || !form.idea.trim() || !form.name.trim()}
        >
          Next
        </button>
        <select
          aria-label="Model"
          value={form.model}
          onChange={(event) => onChange({ model: event.target.value as ChatModel })}
        >
          {Object.entries(modelNames).map(([value, name]) => (
            <option key={value} value={value}>
              {name}
            </option>
          ))}
        </select>
        <select
          aria-label="Effort"
          value={form.effort}
          onChange={(event) => onChange({ effort: event.target.value as Effort })}
        >
          {Object.entries(effortNames).map(([value, name]) => (
            <option key={value} value={value}>
              {name} effort
            </option>
          ))}
        </select>
        <button
          type="button"
          className="button quiet layered"
          disabled={disabled}
          onClick={onCancel}
        >
          Cancel
        </button>
      </div>
    </form>
  );
}

interface PlanProps {
  tools: string;
  form: NewProjectForm;
  choices: NewProjectChoices;
  finishes: NewProjectView['finishes'];
  busy: boolean;
  onChange: (part: Partial<NewProjectChoices>) => void;
  onBack: () => void;
  onCreate: () => void;
}

function Plan(props: PlanProps) {
  const { tools, form, choices, finishes, busy, onChange } = props;
  const [editing, setEditing] = useState<number | null>(null);
  const changeTask = (at: number, part: Partial<Planned>) =>
    onChange({
      tasks: choices.tasks.map((task, other) => (other === at ? { ...task, ...part } : task)),
    });
  return (
    <>
      <section className="commands">
        <div>
          <h2>Tools</h2>
          <p>{tools}</p>
        </div>
        <div className="field">
          <label htmlFor="new-setup">Setup</label>
          <input
            id="new-setup"
            spellCheck={false}
            autoComplete="off"
            placeholder="None"
            value={choices.setup}
            onChange={(event) => onChange({ setup: event.target.value })}
          />
        </div>
        <div className="field">
          <label htmlFor="new-test">Test</label>
          <input
            id="new-test"
            spellCheck={false}
            autoComplete="off"
            value={choices.test}
            onChange={(event) => onChange({ test: event.target.value })}
          />
        </div>
      </section>
      <section className="commands">
        <div>
          <h2>CLAUDE.md</h2>
          <p>The rules every agent reads, from your starting point and your answers.</p>
        </div>
        <textarea
          aria-label="CLAUDE.md"
          rows={10}
          maxLength={20000}
          spellCheck={false}
          value={choices.claude_md}
          onChange={(event) => onChange({ claude_md: event.target.value })}
        />
      </section>
      <section className="commands">
        <div>
          <h2>First tasks</h2>
          <p>They run in this order, each on the work of the one before.</p>
        </div>
        {choices.tasks.map((task, at) => (
          <article key={at} className="proposal">
            {editing === at ? (
              <>
                <div className="field">
                  <label htmlFor="new-task-title">Title</label>
                  <input
                    id="new-task-title"
                    value={task.title}
                    onChange={(event) => changeTask(at, { title: event.target.value })}
                  />
                </div>
                <div className="field">
                  <label htmlFor="new-task-description">Description</label>
                  <textarea
                    id="new-task-description"
                    rows={4}
                    value={task.description}
                    onChange={(event) => changeTask(at, { description: event.target.value })}
                  />
                </div>
                <div className="field">
                  <label htmlFor="new-task-done">Done when, one to a line</label>
                  <textarea
                    id="new-task-done"
                    rows={4}
                    value={task.done_when.join('\n')}
                    onChange={(event) =>
                      changeTask(at, { done_when: event.target.value.split('\n') })
                    }
                  />
                </div>
              </>
            ) : (
              <>
                <div className="proposal-head">
                  <span className="hint">{at + 1}</span>
                  <h3>{task.title}</h3>
                </div>
                <p>{task.description}</p>
                <h4>Done when</h4>
                <ul>
                  {task.done_when.map((item, index) => (
                    <li key={index}>{item}</li>
                  ))}
                </ul>
              </>
            )}
            <div className="actions">
              <button
                type="button"
                className="button quiet layered"
                onClick={() => setEditing(editing === at ? null : at)}
              >
                {editing === at ? 'Done' : 'Edit'}
              </button>
              <button
                type="button"
                className="button quiet layered"
                onClick={() => {
                  setEditing(null);
                  onChange({ tasks: choices.tasks.filter((_, other) => other !== at) });
                }}
              >
                Remove
              </button>
            </div>
          </article>
        ))}
      </section>
      <section className="commands">
        <div className="field">
          <label htmlFor="new-finish">When a task is done</label>
          <select
            id="new-finish"
            value={choices.finish}
            onChange={(event) => onChange({ finish: event.target.value as Finish })}
          >
            {finishes.map((finish) => (
              <option key={finish.value} value={finish.value} disabled={!!finish.unavailable}>
                {finish.label}
                {finish.unavailable && ` (${finish.unavailable})`}
              </option>
            ))}
          </select>
        </div>
        <label className="tick">
          <input
            type="checkbox"
            checked={choices.trusted}
            onChange={(event) => onChange({ trusted: event.target.checked })}
          />
          <span>
            Trust this project: its tasks run without confirmations, and their commands can reach
            the internet
          </span>
        </label>
        <p>
          Creates <code>{inside(form.parent, form.name)}</code> with a first commit
          {form.github && ' and a private repository on GitHub'}
          {choices.tasks.length > 0 && ', then starts the first task'}.
        </p>
        <div className="actions">
          <button type="button" className="button light" disabled={busy} onClick={props.onCreate}>
            {busy ? 'Creating…' : 'Create project'}
          </button>
          <button
            type="button"
            className="button quiet layered"
            disabled={busy}
            onClick={props.onBack}
          >
            Back
          </button>
        </div>
      </section>
    </>
  );
}
