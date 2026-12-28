import { useState, type FormEvent } from 'react';

import { changeBranches, type Project } from '../../api';
import { ErrorLine } from '../../shared/ErrorLine';
import { useAttempt } from '../../shared/useAttempt';

/** Where tasks start from, and the branch they can be merged into. */
export function Branches({ project, onSaved }: { project: Project; onSaved: () => Promise<void> }) {
  const [dev, setDev] = useState(project.dev_branch ?? '');
  const { error, attempt } = useAttempt();
  const changed = dev.trim() !== (project.dev_branch ?? '');
  const save = (base: string, devBranch: string | null) =>
    attempt(changeBranches(project.name, base, devBranch).then(onSaved));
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
