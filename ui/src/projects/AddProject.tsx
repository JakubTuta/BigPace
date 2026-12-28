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
import { ErrorLine } from '../shared/ErrorLine';
import { merged, type Scout } from './CommandFields';
import { FoundProject } from './FoundProject';

interface AddProps {
  /** Without it there is nothing to go back to, and no Cancel. */
  onCancel?: () => void;
  onAdded: (name: string, found: Found) => void;
  /** A folder is chosen and waits to be added. */
  onPending?: (pending: boolean) => void;
}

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
  const typed = Boolean(found?.checks.test.trim());

  return (
    <>
      {found && (
        <FoundProject
          found={found}
          detected={detected}
          change={change}
          gate={gate}
          onGate={setGate}
          scout={scout}
          onScout={() => void ask()}
        />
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
