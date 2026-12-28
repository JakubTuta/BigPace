// Adding a project: a folder, what was found in it, and the commands to confirm.
import { useState } from 'react';

import {
  addProject,
  chooseProjectFolder,
  scoutProject,
  type Checks,
  type Found,
  type Gate,
  type Scouted,
} from '../api';
import {
  CommandField,
  commands,
  merged,
  ScoutButton,
  ScoutSaid,
  type Scout,
} from './CommandFields';
import { ErrorLine } from '../shared/ErrorLine';
import { Icon } from '../shared/Icon';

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
      <ErrorLine error={error} />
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

export function AddProject(props: AddProps) {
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
