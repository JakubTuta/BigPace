import type { ReactNode } from 'react';

import type { TaskOptions } from '../api';
import type { Draft } from './draft';

interface Props {
  draft: Draft;
  change: (part: Partial<Draft>) => void;
  projects: TaskOptions['projects'];
  /** The issue settles the project. */
  fromIssue: boolean;
  /** Marks the project field as wrong, and says why. */
  invalid: Record<string, unknown>;
  problem: ReactNode;
}

/** The project a task is in, and the branch it starts from. */
export function WhereFields({ draft, change, projects, fromIssue, invalid, problem }: Props) {
  const chosen = projects.find((option) => option.name === draft.project);
  const [base, ...branches] = chosen?.branches ?? [];
  // a task may have a branch that isn't offered, such as one deleted since: still show it
  if (draft.from && !branches.includes(draft.from)) branches.push(draft.from);
  return (
    <>
      <div className="field">
        <label htmlFor="project">Project</label>
        <select
          id="project"
          value={draft.project}
          disabled={fromIssue}
          onChange={(event) => change({ project: event.target.value, from: '' })}
          {...invalid}
        >
          <option value="">Choose a project</option>
          {projects.map(({ name }) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </select>
        {problem}
      </div>
      <div className="field">
        <label htmlFor="from">Start from</label>
        <select
          id="from"
          value={draft.from}
          disabled={!chosen}
          onChange={(event) => change({ from: event.target.value })}
          aria-describedby={draft.from ? 'from-hint' : undefined}
        >
          <option value="">{base ?? "The project's base branch"}</option>
          {branches.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </select>
        {draft.from && (
          <p id="from-hint" className="hint">
            Your branch stays as it is. Changes you haven't committed are not included.
          </p>
        )}
      </div>
    </>
  );
}
