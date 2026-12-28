import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';

import { AddProject } from './AddProject';
import {
  changeBranches,
  changeChecks,
  changeEnvFile,
  changeInstructions,
  changeLookup,
  changeMemory,
  changeTrusted,
  changeServer,
  changeOverrides,
  readProjects,
  removeProject,
  scoutProject,
  tryCommand,
  tryScreen,
  type Screen,
  type Checks,
  type Finish,
  type Gate,
  type Overrides,
  type Overview,
  type Project,
} from '../api';
import {
  CommandField,
  commands,
  merged,
  ScoutButton,
  ScoutSaid,
  type Run,
  type Scout,
} from './CommandFields';
import { ErrorLine } from '../shared/ErrorLine';
import { autoMergeHint, finishes } from '../shared/finish';
import { Icon } from '../shared/Icon';
import { OnScreen, type ScreenTry } from './OnScreen';
import { Instructions } from '../shared/Instructions';
import { NewProject, nothingTyped, useNewProject, type Typed } from './new/NewProject';
import { Suggested } from './Suggested';
import { Switch } from '../shared/Switch';
import { moveFocus } from '../tasks/TaskList';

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
        <ErrorLine error={error} />
      </form>
    </section>
  );
}

interface BranchProps {
  project: Project;
  onSaved: () => Promise<void>;
}

/** Whether the project's tasks run without waiting for the person. */
function Trust({ project, onSaved }: { project: Project; onSaved: () => Promise<void> }) {
  const [error, setError] = useState<string | null>(null);
  const change = (on: boolean) => {
    setError(null);
    changeTrusted(project.name, on)
      .then(onSaved)
      .catch((reason) => setError(String(reason)));
  };
  return (
    <section className="commands">
      <div>
        <h2>Trust</h2>
        <p>
          For a project whose code, issues and teammates you trust. Agents still work only in the
          sandbox: they can't see your Windows files, logins or other projects, and they never
          push. With the internet open to them, code from this project can leave this PC.
        </p>
      </div>
      <Switch
        name="Trust this project"
        hint="Tasks start when you add them, with no setup or plan to confirm. Their commands can reach the internet, each one checked first, and agents can look things up. You are still asked about a Critical task, a risky area, someone else's issue, a question or a failure."
        on={project.trusted}
        onChange={change}
      />
      <ErrorLine error={error} />
    </section>
  );
}

/** Whether the project's agents may search the web and read documentation. */
function Lookup({ project, onSaved }: { project: Project; onSaved: () => Promise<void> }) {
  const [error, setError] = useState<string | null>(null);
  const save = (saved: Promise<void>) => {
    setError(null);
    saved.then(onSaved).catch((reason) => setError(String(reason)));
  };
  return (
    <section className="commands">
      <div>
        <h2>Looking things up</h2>
        <p>
          Their searches and questions leave this PC. Think before turning this on for company
          code. Commands in the sandbox stay offline unless you trust the project.
        </p>
      </div>
      <Switch
        name="Let agents look things up"
        hint="Web search, library documentation from Context7, and pages of the sites in Settings."
        on={project.lookup}
        onChange={(on) => save(changeLookup(project.name, on))}
      />
      {project.servers.map((server) => (
        <Switch
          key={server.name}
          name={`Let agents use ${server.name}`}
          hint={
            server.tools
              ? `A server you connected. Ticked in Settings: ${server.tools} of its tools.`
              : 'No tool of this server is ticked in Settings yet.'
          }
          on={server.on}
          onChange={(on) => save(changeServer(project.name, server.name, on))}
        />
      ))}
      <ErrorLine error={error} />
    </section>
  );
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
      <ErrorLine error={error} />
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
      <ErrorLine error={error} />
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
  /** A suggestion was added or dismissed. */
  onAnswered: (said: string | null) => Promise<void>;
  onRemove: () => Promise<void>;
  scout: Scout | undefined;
  onScout: () => void;
  screenTry: ScreenTry | undefined;
  onTryScreen: (screen: Screen) => void;
  onToast: (message: string) => void;
}

function ProjectPanel(props: PanelProps) {
  const { project, draft, runs, trying, onDraft, onRun, onConfirm, onUndo, onOverrides } =
    props;
  const [error, setError] = useState<string | null>(null);
  const changed = tidy(draft) !== tidy(project.checks);
  const gated = project.gate === 'tests';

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

      <Suggested project={project} onAnswered={props.onAnswered} />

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
        <ErrorLine error={error} />
      </section>

      <OnScreen
        key={`${project.name} ${project.screen?.start} ${project.screen?.address}`}
        project={project}
        suggested={props.scout?.screen}
        attempt={props.screenTry}
        onTry={props.onTryScreen}
        onSaved={props.onSaved}
      />

      <Branches
        key={`${project.base} ${project.dev_branch}`}
        project={project}
        onSaved={props.onSaved}
      />

      <EnvFile project={project} onSaved={props.onSaved} />

      <Trust project={project} onSaved={props.onSaved} />

      <Lookup project={project} onSaved={props.onSaved} />

      <section className="commands">
        <div>
          <h2>Your instructions</h2>
          <p>
            Told to this project's agents, along with what the repository says and your
            instructions in Settings. "Remember this" on a task adds a line here.
          </p>
        </div>
        <Instructions
          id="project-instructions"
          label="For this project"
          kept={project.instructions}
          onSave={(text) => changeInstructions(project.name, text).then(props.onSaved)}
        />
      </section>

      <section className="commands">
        <div>
          <h2>What agents remember</h2>
          <p>
            Notes the app keeps about this project from one task to the next. Its agents read them.
            They are rewritten after each task, so you never have to edit them. A rewrite starts
            from what you saved.
          </p>
        </div>
        <Instructions
          id="project-memory"
          label={project.memory_updated ? `Notes, written ${project.memory_updated}` : 'Notes'}
          kept={project.memory}
          placeholder="Nothing yet. The app writes the first notes from the code by itself."
          longest={6000}
          onSave={(text) => changeMemory(project.name, text).then(props.onSaved)}
        />
      </section>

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
              <option value="">App default ({finishes.find((f) => f.value === project.app.finish)?.short})</option>
              {project.finishes.map((finish) => (
                <option
                  key={finish.value}
                  value={finish.value}
                  disabled={finish.unavailable !== null}
                >
                  {finish.unavailable ? `${finish.label} (${finish.unavailable})` : finish.label}
                </option>
              ))}
            </select>
            {(project.overrides.finish ?? project.app.finish) === 'auto_merge' && (
              <p className="hint">{autoMergeHint}</p>
            )}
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
  const [creating, setCreating] = useState(false);
  const [typed, setTyped] = useState<Typed>(nothingTyped);
  const made = useNewProject(shown, creating, () =>
    onToast('Your new project is waiting for you, on Projects'),
  );
  const [drafts, setDrafts] = useState<Record<string, Checks>>({});
  const [runs, setRuns] = useState<Record<string, Run>>({});
  const [scouts, setScouts] = useState<Record<string, Scout>>({});
  const [screenTries, setScreenTries] = useState<Record<string, ScreenTry>>({});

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

  const tryOnScreen = async (project: Project, screen: Screen) => {
    const set = (attempt: ScreenTry) =>
      setScreenTries((now) => ({ ...now, [project.name]: attempt }));
    set({ busy: true });
    try {
      set({ busy: false, tried: await tryScreen(project.name, screen.start, screen.address) });
    } catch (reason) {
      set({ busy: false, error: String(reason) });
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
      set({ busy: false, why: said.why, screen: said.screen });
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
              aria-current={
                !adding && !creating && open?.name === project.name ? 'true' : undefined
              }
              onClick={() => {
                setAdding(false);
                setCreating(false);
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
                  {project.suggestions.length > 0 && ` · ${project.suggestions.length} suggested`}
                </span>
              </span>
            </button>
          ))}
        </div>
        <button
          type="button"
          className="button light add-project"
          onClick={() => {
            setAdding(false);
            setCreating(true);
          }}
        >
          New project
        </button>
        <button
          type="button"
          className="button outline layered add-project"
          onClick={() => {
            setCreating(false);
            setAdding(true);
          }}
        >
          Add project
        </button>
      </div>
      {creating ? (
        <NewProject
          view={made.view}
          unread={made.error}
          reload={made.reload}
          typed={typed}
          onTyped={setTyped}
          onClose={() => setCreating(false)}
          onCreated={async (name) => {
            await reload();
            setPicked(name);
            setCreating(false);
            onToast(`Created ${name}`);
            onChanged();
          }}
        />
      ) : adding ? (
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
          onAnswered={async (said) => {
            await reload();
            if (said) onToast(said);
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
          screenTry={screenTries[open.name]}
          onTryScreen={(screen) => void tryOnScreen(open, screen)}
          onToast={onToast}
        />
      ) : (
        <main className="panel">
          {error ? (
            <p role="alert" className="action-error">
              {error}
            </p>
          ) : (
            projects && <p className="panel-note">No projects yet. Make a new one, or add one you have.</p>
          )}
        </main>
      )}
    </div>
  );
}
