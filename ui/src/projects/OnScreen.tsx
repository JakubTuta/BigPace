// A project's page: how its agents use the app on screen.
import { useEffect, useState, type FormEvent } from 'react';

import { changeScreen, type Project, type Screen, type TriedScreen } from '../api';
import { ErrorLine } from '../shared/ErrorLine';
import { Picture } from '../shared/Picture';

/** The last press of "Try it" on a project. */
export interface ScreenTry {
  busy: boolean;
  tried?: TriedScreen;
  error?: string;
}

function took(seconds: number) {
  const minutes = Math.floor(seconds / 60);
  return minutes ? `${minutes} min ${seconds % 60} s` : `${seconds} s`;
}

interface Props {
  project: Project;
  /** What the scout suggested, if it was asked. */
  suggested: Screen | null | undefined;
  attempt: ScreenTry | undefined;
  onTry: (screen: Screen) => void;
  onSaved: () => Promise<void>;
}

export function OnScreen({ project, suggested, attempt, onTry, onSaved }: Props) {
  const [start, setStart] = useState(project.screen?.start ?? '');
  const [address, setAddress] = useState(project.screen?.address ?? '');
  const [error, setError] = useState<string | null>(null);
  const kept = project.screen ?? { start: '', address: '' };
  const changed = start.trim() !== kept.start || address.trim() !== kept.address;
  const complete = !!start.trim() && !!address.trim();

  // a suggestion fills empty fields, and nothing is saved until the person says so
  useEffect(() => {
    if (!suggested) return;
    setStart((now) => now || suggested.start);
    setAddress((now) => now || suggested.address);
  }, [suggested]);

  const save = (event: FormEvent) => {
    event.preventDefault();
    setError(null);
    changeScreen(project.name, start, address)
      .then(onSaved)
      .catch((reason) => setError(String(reason)));
  };

  return (
    <section className="commands on-screen">
      <div>
        <h2>Try it on screen</h2>
        <p>
          Agents start the app in the sandbox, click through their change and take pictures. Left
          empty, nothing changes. The sandbox has no internet.
        </p>
      </div>
      <form onSubmit={save}>
        <label className="field">
          <span className="field-label">Start the app</span>
          <input
            type="text"
            spellCheck={false}
            autoComplete="off"
            placeholder="npm run dev"
            value={start}
            onChange={(event) => setStart(event.target.value)}
          />
        </label>
        <label className="field">
          <span className="field-label">Address</span>
          <input
            type="text"
            spellCheck={false}
            autoComplete="off"
            placeholder="http://localhost:3000"
            value={address}
            onChange={(event) => setAddress(event.target.value)}
          />
        </label>
        <div className="actions">
          <button type="submit" className="button neutral" disabled={!changed}>
            Save
          </button>
          <button
            type="button"
            className="button outline layered"
            disabled={!complete || attempt?.busy || project.missing}
            onClick={() => onTry({ start, address })}
          >
            Try it
          </button>
        </div>
      </form>
      <ErrorLine error={error} />
      {attempt?.busy && (
        <p role="status" className="hint">
          Copying the project, installing and starting it. This can take a few minutes.
        </p>
      )}
      <ErrorLine error={attempt?.error ?? null} />
      {attempt?.tried?.picture && (
        <>
          <p role="status" className="hint">
            It works. That took {took(attempt.tried.seconds)}, setup included.
          </p>
          <div className="pictures">
            <Picture src={attempt.tried.picture} name="what agents see first" />
          </div>
        </>
      )}
      {attempt?.tried && !attempt.tried.passed && (
        <>
          <p role="status" className="caution-line">
            It didn't start.
          </p>
          <pre className="output" tabIndex={0} aria-label="What it printed">
            {attempt.tried.output}
          </pre>
        </>
      )}
    </section>
  );
}
