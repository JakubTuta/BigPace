import { useState, type FormEvent } from 'react';

import { changeEnvFile, type Project } from '../../api';
import { ErrorLine } from '../../shared/ErrorLine';
import { useAttempt } from '../../shared/useAttempt';

/** A file of test values that tasks are given a copy of. */
export function EnvFile({ project, onSaved }: { project: Project; onSaved: () => Promise<void> }) {
  const [path, setPath] = useState(project.env_file ?? '');
  const { error, attempt } = useAttempt();
  const changed = path.trim() !== (project.env_file ?? '');
  const save = (event: FormEvent) => {
    event.preventDefault();
    attempt(changeEnvFile(project.name, path.trim() || null).then(onSaved));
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
