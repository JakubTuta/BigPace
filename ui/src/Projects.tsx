import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
} from 'react';

import {
  addProject,
  changeBranches,
  changeChecks,
  changeEnvFile,
  changeOverrides,
  chooseProjectFolder,
  readAutoMergeRefusal,
  readProjects,
  removeProject,
  scoutProject,
  tryCommand,
  type Checks,
  type Finish,
  type Found,
  type Gate,
  type Overrides,
  type Overview,
  type Project,
  type Scouted,
} from './api';
import { Icon } from './Icon';
import { moveFocus } from './TaskList';

/** The app's "When it's done", as the "App default" choice words it. */
const appFinish: Record<Finish, string> = {
  pull_request: 'open a PR',
  auto_merge: 'merge when checks pass',
  dev_branch: 'integration branch',
  keep_branch: 'keep the branch',
};

const gateLabel: Record<Gate, string> = {
  tests: 'Tests confirmed',
  set_up: 'No tests yet',
  open: 'No test gate',
};

/** The commands as the engine would keep them, to tell whether anything changed. */
function tidy(checks: Checks): string {
  return JSON.stringify([
    checks.setup?.trim() || '',
    checks.test.trim(),
    checks.others.map((check) => check.command.trim()).filter(Boolean),
  ]);
}

interface Command {
  slot: string;
  /** The check's name, by which its source is kept. */
  name: string;
  label: string;
  hint?: string;
  value: string;
  /** Whether the project's files still suggest exactly this. */
  found: boolean;
  change: (value: string) => Checks;
}

/** Setup, test and the other checks, one field each. */
function commands(checks: Checks, detected: Checks): Command[] {
  return [
    {
      slot: 'setup',
      name: 'setup',
      label: 'Setup',
      hint: 'Installs dependencies. The only command with network access.',
      value: checks.setup ?? '',
      found: checks.setup !== null && checks.setup === detected.setup,
      change: (value) => ({ ...checks, setup: value }),
    },
    {
      slot: 'test',
      name: 'test',
      label: 'Test',
      value: checks.test,
      found: checks.test !== '' && checks.test === detected.test,
      change: (value) => ({ ...checks, test: value }),
    },
    ...checks.others.map((check, index) => ({
      slot: `other-${index}`,
      name: check.name,
      label: check.name.charAt(0).toUpperCase() + check.name.slice(1),
      value: check.command,
      found: detected.others.some((d) => d.name === check.name && d.command === check.command),
      change: (value: string) => ({
        ...checks,
        others: checks.others.map((old, at) => (at === index ? { ...old, command: value } : old)),
      }),
    })),
  ];
}

/** The scout's commands over the ones there; what it didn't find stays. */
function merged(current: Checks, scouted: Checks): Checks {
  const found = new Map(scouted.others.map((check) => [check.name, check]));
  const others = current.others.map((check) => found.get(check.name) ?? check);
  return {
    setup: scouted.setup ?? current.setup,
    test: scouted.test || current.test,
    others: [
      ...others,
      ...scouted.others.filter((check) => !current.others.some((c) => c.name === check.name)),
    ],
  };
}

/** How one "Ask scout" went. */
interface Scout {
  busy: boolean;
  why?: string;
  error?: string;
}

function ScoutButton({ scout, onAsk }: { scout: Scout | undefined; onAsk: () => void }) {
  return (
    <button
      type="button"
      className="button quiet layered"
      title="An agent reads the project and suggests the commands. It uses a little of your plan."
      disabled={scout?.busy}
      onClick={onAsk}
    >
      {scout?.busy ? 'Scout is reading' : 'Ask scout'}
    </button>
  );
}

function ScoutSaid({ scout }: { scout: Scout | undefined }) {
  if (scout?.error) {
    return (
      <p role="alert" className="action-error">
        {scout.error}
      </p>
    );
  }
  return (
    <p role="status" className="hint">
      {scout?.why &&
        `Suggested by the scout. Read each command before you confirm it. ${scout.why}`}
    </p>
  );
}

/** Errors are at the end of what a command prints, so it opens there. */
function toEnd(box: HTMLPreElement | null) {
  if (box) box.scrollTop = box.scrollHeight;
}

/** One "Run once", with what was run, so that a result doesn't outlive an edit. */
interface Run {
  command: string;
  state: 'running' | 'passed' | 'failed';
  output: string;
}

interface FieldProps {
  command: Command;
  source: string | undefined;
  onChange: (checks: Checks) => void;
  children?: ReactNode;
  run?: Run;
}

function CommandField({ command, source, onChange, children, run }: FieldProps) {
  const id = `command-${command.slot}`;
  const result = run && run.command === command.value ? run : undefined;
  return (
    <div className="field">
      <label htmlFor={id}>{command.label}</label>
      {command.hint && <p className="hint">{command.hint}</p>}
      <div className="command-line">
        <input
          id={id}
          spellCheck={false}
          autoComplete="off"
          value={command.value}
          onChange={(event) => onChange(command.change(event.target.value))}
        />
        {children}
      </div>
      <div className="command-status">
        <p className="hint">
          {command.found && source && (
            <>
              Found in <code>{source}</code>
            </>
          )}
        </p>
        <p role="status" className={`run-state ${result?.state ?? ''}`}>
          {result?.state === 'running' && 'Running'}
          {result?.state === 'passed' && (
            <>
              <Icon name="done" size={16} />
              Passed
            </>
          )}
          {result?.state === 'failed' && (
            <>
              <Icon name="close" size={16} />
              Failed
            </>
          )}
        </p>
      </div>
      {result?.state === 'failed' && (
        <pre
          ref={toEnd}
          className="output"
          tabIndex={0}
          aria-label={`What "${command.label}" printed`}
        >
          {result.output}
        </pre>
      )}
    </div>
  );
}

interface AddProps {
  /** Without it there is nothing to go back to, and no Cancel. */
  onCancel?: () => void;
  onAdded: (name: string, found: Found) => void;
  /** A folder is chosen and waits to be added. */
  onPending?: (pending: boolean) => void;
}

const gates: { value: Gate; label: string; hint: string }[] = [
  {
    value: 'set_up',
    label: 'Let the tester set up tests',
    hint: 'The first task starts by adding a test setup.',
  },
  {
    value: 'open',
    label: 'Run without a test gate',
    hint: 'Tasks in this project get a warning badge.',
  },
];

/** A folder, what was found in it, and the buttons that add it. */
export function AddProjectForm({ onCancel, onAdded, onPending }: AddProps) {
  const [found, setFound] = useState<Found | null>(null);
  // the commands as found, to tell them from what has been typed since
  const [detected, setDetected] = useState<Checks | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // what to do where no test command is found
  const [gate, setGate] = useState<Gate | null>(null);
  const [scout, setScout] = useState<Scout>();

  const ask = async () => {
    if (!found) return;
    const { repo, base } = found;
    setScout({ busy: true });
    let said: Scouted;
    try {
      said = await scoutProject(repo, base);
    } catch (reason) {
      return setScout({ busy: false, error: String(reason) });
    }
    setScout({ busy: false, why: said.why });
    // another folder may have been chosen meanwhile
    setFound(
      (now) => now && (now.repo === repo ? { ...now, checks: merged(now.checks, said.checks) } : now),
    );
  };

  const choose = async () => {
    setBusy(true);
    setError(null);
    try {
      const chosen = await chooseProjectFolder();
      if (chosen) {
        setFound(chosen);
        setDetected(chosen.checks);
        setGate(null);
        setScout(undefined);
        onPending?.(true);
      }
    } catch (reason) {
      setFound(null);
      onPending?.(false);
      setError(String(reason));
    }
    setBusy(false);
  };

  const add = async () => {
    if (!found) return;
    setBusy(true);
    setError(null);
    try {
      onAdded(await addProject(found, gate ?? 'tests'), found);
    } catch (reason) {
      setError(String(reason));
      setBusy(false);
    }
  };

  const change = (part: Partial<Found>) => setFound((now) => now && { ...now, ...part });
  const fields = found ? commands(found.checks, detected ?? found.checks) : [];
  const typed = Boolean(found?.checks.test.trim());

  return (
    <>
      {found && (
        <>
          <div className="facts">
            <span>Folder</span>
            <code>{found.repo}</code>
            <span>GitHub repo</span>
            {found.github ? (
              <code>{found.github}</code>
            ) : (
              <span>None, so tasks end as a branch in your repository</span>
            )}
            <label htmlFor="project-name">Name</label>
            <input
              id="project-name"
              value={found.name}
              onChange={(event) => change({ name: event.target.value })}
            />
            <label htmlFor="project-base">Tasks start from</label>
            <select
              id="project-base"
              value={found.base}
              onChange={(event) => change({ base: event.target.value })}
            >
              {found.branches.map((branch) => (
                <option key={branch}>{branch}</option>
              ))}
            </select>
          </div>
          <section className="commands">
            {!detected?.test ? (
              <>
                <h2 className="with-caution">
                  <Icon name="caution" />
                  No tests found
                </h2>
                <div className="radio-boxes" role="radiogroup" aria-label="Without tests">
                  {gates.map((choice) => (
                    <label key={choice.value} className="radio-box">
                      <input
                        type="radio"
                        name="gate"
                        disabled={typed}
                        checked={!typed && gate === choice.value}
                        onChange={() => setGate(choice.value)}
                      />
                      <span>
                        <strong>{choice.label}</strong>
                        <span>{choice.hint}</span>
                      </span>
                    </label>
                  ))}
                </div>
                <p>Or type the command that runs the tests. Adding the project confirms it.</p>
              </>
            ) : (
              <>
                <h2>Test commands</h2>
                <p>Agents run these after every round. Adding the project confirms them.</p>
              </>
            )}
            {fields.map((command) => (
              <CommandField
                key={command.slot}
                command={command}
                source={found.sources[command.name]}
                onChange={(checks) => change({ checks })}
              />
            ))}
            <div className="actions">
              <ScoutButton scout={scout} onAsk={() => void ask()} />
            </div>
            <ScoutSaid scout={scout} />
          </section>
        </>
      )}
      {error && (
        <p role="alert" className="action-error">
          {error}
        </p>
      )}
      <div className="actions">
        {found && (
          <button
            type="button"
            className="button light"
            disabled={busy || !found.name.trim() || !(typed || gate)}
            onClick={() => void add()}
          >
            Add project
          </button>
        )}
        <button
          type="button"
          className={
            found ? 'button quiet layered' : onCancel ? 'button light' : 'button outline layered'
          }
          disabled={busy}
          onClick={() => void choose()}
        >
          {found ? 'Choose another folder' : 'Choose folder'}
        </button>
        {onCancel && (
          <button type="button" className="button quiet layered" onClick={onCancel}>
            Cancel
          </button>
        )}
      </div>
    </>
  );
}

function AddProject(props: AddProps) {
  return (
    <main className="panel project">
      <div className="panel-head">
        <h1>Add project</h1>
        <p className="panel-note">
          Pick the folder. The app finds the GitHub repo and the test commands.
        </p>
      </div>
      <AddProjectForm {...props} />
    </main>
  );
}

/** A file of test values that tasks are given a copy of. */
function EnvFile({ project, onSaved }: { project: Project; onSaved: () => Promise<void> }) {
  const [path, setPath] = useState(project.env_file ?? '');
  const [error, setError] = useState<string | null>(null);
  const changed = path.trim() !== (project.env_file ?? '');
  const save = (event: FormEvent) => {
    event.preventDefault();
    setError(null);
    changeEnvFile(project.name, path.trim() || null)
      .then(onSaved)
      .catch((reason) => setError(String(reason)));
  };
  return (
    <section className="commands">
      <div>
        <h2>Test environment file</h2>
        <p>
          A file that git ignores, with test values only. Each task gets a copy, so that tests can
          read it. Agents can read it too: never name one that holds real secrets.
        </p>
      </div>
      <form className="field" onSubmit={save}>
        <label htmlFor="project-env">File in the project folder</label>
        <div className="command-line">
          <input
            id="project-env"
            spellCheck={false}
            autoComplete="off"
            placeholder="None"
            value={path}
            onChange={(event) => setPath(event.target.value)}
          />
          <button type="submit" className="button outline layered" disabled={!changed}>
            Save
          </button>
        </div>
        {error && (
          <p role="alert" className="action-error">
            {error}
          </p>
        )}
      </form>
    </section>
  );
}

interface BranchProps {
  project: Project;
  onSaved: () => Promise<void>;
}

/** Where tasks start from, and the branch they can be merged into. */
function Branches({ project, onSaved }: BranchProps) {
  const [dev, setDev] = useState(project.dev_branch ?? '');
  const [error, setError] = useState<string | null>(null);
  const changed = dev.trim() !== (project.dev_branch ?? '');
  const save = (base: string, devBranch: string | null) => {
    setError(null);
    changeBranches(project.name, base, devBranch)
      .then(onSaved)
      .catch((reason) => setError(String(reason)));
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    save(project.base, dev.trim() || null);
  };
  return (
    <section className="commands">
      <div>
        <h2>Branches</h2>
        <p>A change here counts for tasks that have not started.</p>
      </div>
      <div className="field">
        <label htmlFor="project-base">Tasks start from</label>
        <select
          id="project-base"
          value={project.base}
          onChange={(event) => save(event.target.value, project.dev_branch)}
        >
          {!project.branches.includes(project.base) && <option>{project.base}</option>}
          {project.branches.map((branch) => (
            <option key={branch}>{branch}</option>
          ))}
        </select>
      </div>
      {project.github && (
        <form className="field" onSubmit={submit}>
          <label htmlFor="project-dev">Integration branch</label>
          <div className="command-line">
            <input
              id="project-dev"
              spellCheck={false}
              autoComplete="off"
              placeholder="None"
              value={dev}
              onChange={(event) => setDev(event.target.value)}
            />
            <button type="submit" className="button outline layered" disabled={!changed}>
              Save
            </button>
          </div>
        </form>
      )}
      {error && (
        <p role="alert" className="action-error">
          {error}
        </p>
      )}
    </section>
  );
}

/** One field for the paths, separated by commas, saved on Enter or on leaving it. */
function RiskyPaths({ paths, onSave }: { paths: string[]; onSave: (paths: string[]) => void }) {
  const kept = paths.join(', ');
  const [text, setText] = useState(kept);
  useEffect(() => setText(kept), [kept]);
  const save = () => {
    const written = text
      .split(',')
      .map((path) => path.trim())
      .filter(Boolean);
    if (written.join(', ') !== kept) onSave(written);
  };
  return (
    <div className="field">
      <label htmlFor="project-risky">Risky paths</label>
      <input
        id="project-risky"
        type="text"
        spellCheck={false}
        autoComplete="off"
        placeholder="src/auth, db/migrations"
        value={text}
        onChange={(event) => setText(event.target.value)}
        onBlur={save}
        onKeyDown={(event) => event.key === 'Enter' && save()}
      />
    </div>
  );
}

/** "Remove project", and the question that takes its place. */
function Remove({ name, onRemove }: { name: string; onRemove: () => Promise<void> }) {
  const [asked, setAsked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // cancelling puts the keyboard back on the button that asked
  const back = useRef(false);
  const cancel = () => {
    back.current = true;
    setAsked(false);
    setError(null);
  };
  const remove = () => {
    setBusy(true);
    setError(null);
    onRemove().catch((reason) => {
      setError(String(reason));
      setBusy(false);
    });
  };
  return (
    <section className="commands">
      {asked ? (
        <div className="question" onKeyDown={(event) => event.key === 'Escape' && cancel()}>
          <p>
            Remove {name} from Big Pace? Its finished tasks go from the list. The folder and its
            branches stay.
          </p>
          <div className="actions">
            <button type="button" className="button light" disabled={busy} onClick={remove}>
              Remove project
            </button>
            <button type="button" className="button quiet layered" autoFocus onClick={cancel}>
              Cancel
            </button>
          </div>
        </div>
      ) : (
        <div className="actions">
          <button
            type="button"
            className="button quiet layered"
            ref={(button) => {
              if (!button || !back.current) return;
              back.current = false;
              button.focus();
            }}
            onClick={() => setAsked(true)}
          >
            Remove project
          </button>
        </div>
      )}
      {error && (
        <p role="alert" className="action-error">
          {error}
        </p>
      )}
    </section>
  );
}

interface PanelProps {
  project: Project;
  draft: Checks;
  runs: Record<string, Run>;
  /** Some command, of any project, is being tried. */
  trying: boolean;
  onDraft: (checks: Checks) => void;
  onRun: (slot: string, command: string) => void;
  onConfirm: () => Promise<void>;
  onUndo: () => void;
  onOverrides: (overrides: Overrides) => Promise<void>;
  /** Something was saved by a part of the page itself. */
  onSaved: () => Promise<void>;
  onRemove: () => Promise<void>;
  scout: Scout | undefined;
  onScout: () => void;
}

function ProjectPanel(props: PanelProps) {
  const { project, draft, runs, trying, onDraft, onRun, onConfirm, onUndo, onOverrides } =
    props;
  const [error, setError] = useState<string | null>(null);
  const [refusal, setRefusal] = useState<string | null>(null);
  const changed = tidy(draft) !== tidy(project.checks);
  const gated = project.gate === 'tests';

  // GitHub is asked whether it would merge by itself
  useEffect(() => {
    if (!project.github) return;
    let stale = false;
    readAutoMergeRefusal(project.name).then(
      (why) => !stale && setRefusal(why),
      () => !stale && setRefusal('GitHub could not be asked'),
    );
    return () => {
      stale = true;
    };
  }, [project.name, project.github]);

  const attempt = (action: Promise<void>) => {
    setError(null);
    action.catch((reason) => setError(String(reason)));
  };
  const override = (part: Partial<Overrides>) =>
    attempt(onOverrides({ ...project.overrides, ...part }));

  return (
    <main className="panel project">
      <div className="panel-head">
        <h1>{project.name}</h1>
        <p className="project-where">
          <code>{project.repo}</code>
          {project.github && <code>{project.github}</code>}
          <span>
            Tasks start from <code>{project.base}</code>
          </span>
        </p>
        {project.missing && (
          <p className="caution-line">
            <Icon name="caution" size={18} />
            The folder isn't there.
          </p>
        )}
      </div>

      <section className="commands">
        <div className="section-head">
          <h2>Test commands</h2>
          {!changed && gated && (
            <span className="state-done confirmed">
              <Icon name="done" size={16} />
              Confirmed
            </span>
          )}
        </div>
        {!gated && (
          <p className="caution-line">
            <Icon name="caution" size={18} />
            {project.gate === 'set_up'
              ? 'No tests yet. The next task sets them up. Its test command becomes the project’s when its pull request is merged. If you keep the branch instead, give the command here.'
              : 'No test gate. Tasks get a warning badge. A test command turns the gate on.'}
          </p>
        )}
        <p>
          {changed
            ? 'Tasks keep using the confirmed commands until you confirm these.'
            : 'Agents run these after every round. An empty field means no such command.'}
        </p>
        {commands(draft, project.detected).map((command) => (
          <CommandField
            key={command.slot}
            command={command}
            source={project.sources[command.name]}
            run={runs[`${project.name}/${command.slot}`]}
            onChange={onDraft}
          >
            <button
              type="button"
              className="button outline layered"
              aria-label={`Run "${command.label}" once`}
              disabled={trying || project.missing || !command.value.trim()}
              onClick={() => onRun(command.slot, command.value)}
            >
              Run once
            </button>
          </CommandField>
        ))}
        <div className="actions">
          {changed && (
            <>
              <button
                type="button"
                className="button light"
                disabled={gated && !draft.test.trim()}
                onClick={() => attempt(onConfirm())}
              >
                Confirm commands
              </button>
              <button type="button" className="button quiet layered" onClick={onUndo}>
                Undo changes
              </button>
            </>
          )}
          {!project.missing && <ScoutButton scout={props.scout} onAsk={props.onScout} />}
        </div>
        <ScoutSaid scout={props.scout} />
        {error && (
          <p role="alert" className="action-error">
            {error}
          </p>
        )}
      </section>

      <Branches
        key={`${project.base} ${project.dev_branch}`}
        project={project}
        onSaved={props.onSaved}
      />

      <EnvFile project={project} onSaved={props.onSaved} />

      <section className="commands">
        <div>
          <h2>Only for this project</h2>
          <p>"App default" follows Settings.</p>
        </div>
        <div className="overrides">
          <div className="field">
            <label htmlFor="project-plan">Approve the plan</label>
            <select
              id="project-plan"
              value={String(project.overrides.plan_first)}
              onChange={(event) =>
                override({ plan_first: JSON.parse(event.target.value) as boolean | null })
              }
            >
              <option value="null">App default ({project.app.plan_first ? 'on' : 'off'})</option>
              <option value="true">On</option>
              <option value="false">Off</option>
            </select>
          </div>
          <div className="field">
            <label htmlFor="project-rounds">Fix rounds</label>
            <select
              id="project-rounds"
              value={String(project.overrides.max_rounds)}
              onChange={(event) =>
                override({ max_rounds: JSON.parse(event.target.value) as number | null })
              }
            >
              <option value="null">App default ({project.app.max_rounds})</option>
              {[1, 2, 3, 4, 5].map((count) => (
                <option key={count} value={count}>
                  {count}
                </option>
              ))}
            </select>
          </div>
          <div className="field">
            <label htmlFor="project-finish">When a task is done</label>
            <select
              id="project-finish"
              value={project.overrides.finish ?? ''}
              onChange={(event) =>
                override({ finish: (event.target.value || null) as Finish | null })
              }
            >
              <option value="">App default ({appFinish[project.app.finish]})</option>
              {project.finishes.map((finish) => {
                const why = finish.unavailable ?? (finish.value === 'auto_merge' ? refusal : null);
                return (
                  <option key={finish.value} value={finish.value} disabled={why !== null}>
                    {why ? `${finish.label} (${why})` : finish.label}
                  </option>
                );
              })}
            </select>
          </div>
          <RiskyPaths
            paths={project.overrides.risky_paths}
            onSave={(risky_paths) => override({ risky_paths })}
          />
        </div>
      </section>

      <Remove name={project.name} onRemove={props.onRemove} />
    </main>
  );
}

interface Props {
  /** Stays mounted when hidden, so that typed commands and running ones are kept. */
  shown: boolean;
  overview: Overview | null;
  onToast: (message: string) => void;
  onChanged: () => void;
}

export function Projects({ shown, overview, onToast, onChanged }: Props) {
  const [projects, setProjects] = useState<Project[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [drafts, setDrafts] = useState<Record<string, Checks>>({});
  const [runs, setRuns] = useState<Record<string, Run>>({});
  const [scouts, setScouts] = useState<Record<string, Scout>>({});

  const reload = useCallback(async () => {
    try {
      setProjects(await readProjects());
      setError(null);
    } catch (reason) {
      setError(String(reason));
    }
  }, []);

  // the command line can add projects too
  const names = overview?.projects.map((p) => p.name).join('\n');
  useEffect(() => {
    if (shown) void reload();
  }, [shown, names, reload]);

  if (!shown) return null;

  const open = projects?.find((p) => p.name === picked) ?? projects?.[0];
  const trying = Object.values(runs).some((run) => run.state === 'running');
  const running = (name: string) =>
    overview?.tasks.filter((task) => task.project === name && task.group === 'running').length ?? 0;

  const forget = (name: string) =>
    setDrafts((now) => Object.fromEntries(Object.entries(now).filter(([key]) => key !== name)));

  const runOnce = async (project: Project, slot: string, command: string) => {
    const key = `${project.name}/${slot}`;
    const set = (state: Run['state'], output = '') =>
      setRuns((now) => ({ ...now, [key]: { command, state, output } }));
    set('running');
    const setup = (drafts[project.name] ?? project.checks).setup;
    try {
      const tried = await tryCommand(project.name, {
        setup,
        command: slot === 'setup' ? null : command,
      });
      set(tried.passed ? 'passed' : 'failed', tried.output);
    } catch (reason) {
      set('failed', String(reason));
    }
  };

  const askScout = async (project: Project) => {
    const set = (scout: Scout) => setScouts((now) => ({ ...now, [project.name]: scout }));
    set({ busy: true });
    try {
      const said = await scoutProject(project.repo, project.base);
      // suggestions only fill the fields: the person still confirms them
      setDrafts((now) => ({
        ...now,
        [project.name]: merged(now[project.name] ?? project.checks, said.checks),
      }));
      set({ busy: false, why: said.why });
    } catch (reason) {
      set({ busy: false, error: String(reason) });
    }
  };

  return (
    <div className="body">
      <div className="list-column">
        <div className="task-list project-list" onKeyDown={moveFocus}>
          {projects?.map((project) => (
            <button
              key={project.name}
              type="button"
              className="row layered"
              aria-current={!adding && open?.name === project.name ? 'true' : undefined}
              onClick={() => {
                setAdding(false);
                setPicked(project.name);
              }}
            >
              <span className={project.missing ? 'row-icon caution-icon' : 'row-icon'}>
                <Icon name={project.missing ? 'caution' : 'nav-projects'} />
              </span>
              <span className="row-text">
                <span className="row-title">{project.name}</span>
                <span className="row-meta">
                  {project.missing ? 'Folder not found' : gateLabel[project.gate]} ·{' '}
                  {running(project.name)} running
                </span>
              </span>
            </button>
          ))}
        </div>
        <button
          type="button"
          className="button outline layered add-project"
          onClick={() => setAdding(true)}
        >
          Add project
        </button>
      </div>
      {adding ? (
        <AddProject
          onCancel={() => setAdding(false)}
          onAdded={async (name) => {
            await reload();
            setPicked(name);
            setAdding(false);
            onToast(`Added ${name}`);
            onChanged();
          }}
        />
      ) : open ? (
        <ProjectPanel
          key={open.name}
          project={open}
          draft={drafts[open.name] ?? open.checks}
          runs={runs}
          trying={trying}
          onDraft={(checks) => setDrafts((now) => ({ ...now, [open.name]: checks }))}
          onRun={(slot, command) => void runOnce(open, slot, command)}
          onUndo={() => forget(open.name)}
          onConfirm={async () => {
            await changeChecks(open.name, drafts[open.name] ?? open.checks);
            await reload();
            forget(open.name);
            onToast('Commands confirmed');
          }}
          onOverrides={async (overrides) => {
            await changeOverrides(open.name, overrides);
            await reload();
          }}
          onSaved={async () => {
            await reload();
            onToast('Saved');
            onChanged();
          }}
          onRemove={async () => {
            await removeProject(open.name);
            forget(open.name);
            setPicked(null);
            await reload();
            onToast(`Removed ${open.name}`);
            onChanged();
          }}
          scout={scouts[open.name]}
          onScout={() => void askScout(open)}
        />
      ) : (
        <main className="panel">
          {error ? (
            <p role="alert" className="action-error">
              {error}
            </p>
          ) : (
            projects && <p className="panel-note">No projects yet. Add one to start.</p>
          )}
        </main>
      )}
    </div>
  );
}
