import { useCallback, useEffect, useState } from 'react';

import {
  changeChecks,
  changeOverrides,
  readProjects,
  removeProject,
  type Overview,
  type Project,
} from '../api';
import { AddProject } from './AddProject';
import { NewProject } from './new/NewProject';
import { nothingTyped, useNewProject, type Typed } from './new/useNewProject';
import { ProjectPanel } from './panel/ProjectPanel';
import { ProjectList } from './ProjectList';
import { useProjectTries } from './useProjectTries';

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
  const tries = useProjectTries();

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
  const running = (name: string) =>
    overview?.tasks.filter((task) => task.project === name && task.group === 'running').length ?? 0;

  /** Shows a project that was just added or made. */
  const arrived = async (name: string, said: string) => {
    await reload();
    setPicked(name);
    setAdding(false);
    setCreating(false);
    onToast(said);
    onChanged();
  };

  return (
    <div className="body">
      <ProjectList
        projects={projects ?? []}
        current={adding || creating ? undefined : open?.name}
        running={running}
        onPick={(name) => {
          setAdding(false);
          setCreating(false);
          setPicked(name);
        }}
        onNew={() => {
          setAdding(false);
          setCreating(true);
        }}
        onAdd={() => {
          setCreating(false);
          setAdding(true);
        }}
      />
      {creating ? (
        <NewProject
          view={made.view}
          unread={made.error}
          reload={made.reload}
          typed={typed}
          onTyped={setTyped}
          onClose={() => setCreating(false)}
          onCreated={(name) => arrived(name, `Created ${name}`)}
        />
      ) : adding ? (
        <AddProject
          onCancel={() => setAdding(false)}
          onAdded={(name) => arrived(name, `Added ${name}`)}
        />
      ) : open ? (
        <ProjectPanel
          key={open.name}
          project={open}
          draft={tries.drafts[open.name] ?? open.checks}
          runs={tries.runs}
          trying={tries.trying}
          onDraft={(checks) => tries.setDraft(open.name, checks)}
          onRun={(slot, command) => void tries.runOnce(open, slot, command)}
          onUndo={() => tries.forget(open.name)}
          onConfirm={async () => {
            await changeChecks(open.name, tries.drafts[open.name] ?? open.checks);
            await reload();
            tries.forget(open.name);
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
            tries.forget(open.name);
            setPicked(null);
            await reload();
            onToast(`Removed ${open.name}`);
            onChanged();
          }}
          scout={tries.scouts[open.name]}
          onScout={() => void tries.askScout(open)}
          screenTry={tries.screens[open.name]}
          onTryScreen={(screen) => void tries.tryOnScreen(open, screen)}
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
