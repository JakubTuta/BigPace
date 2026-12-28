import { useEffect, useState } from 'react';

import type { Finish, Overrides, Project } from '../../api';
import { autoMergeHint, finishes } from '../../shared/finish';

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

interface Props {
  project: Project;
  onChange: (part: Partial<Overrides>) => void;
}

/** The app's settings that this project can set for itself. */
export function OwnChoices({ project, onChange }: Props) {
  const appFinish = finishes.find((f) => f.value === project.app.finish)?.short;
  return (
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
              onChange({ plan_first: JSON.parse(event.target.value) as boolean | null })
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
              onChange({ max_rounds: JSON.parse(event.target.value) as number | null })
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
              onChange({ finish: (event.target.value || null) as Finish | null })
            }
          >
            <option value="">App default ({appFinish})</option>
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
          onSave={(risky_paths) => onChange({ risky_paths })}
        />
      </div>
    </section>
  );
}
