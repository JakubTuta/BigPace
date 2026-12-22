import { useEffect, useState } from 'react';

import { readOverview, type Overview, type Row } from './api';
import { Filter } from './Filter';
import { Header } from './Header';
import { Icon } from './Icon';
import { Menu, type Page } from './Menu';
import { TaskList } from './TaskList';

const REFRESH_MS = 2000;

/** The latest overview, asked for again every couple of seconds. */
function useOverview() {
  const [overview, setOverview] = useState<Overview | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let timer: number;
    let stopped = false;
    const read = async () => {
      try {
        const next = await readOverview();
        if (stopped) return;
        setOverview(next);
        setError(null);
      } catch (reason) {
        if (stopped) return;
        setError(String(reason));
      }
      timer = window.setTimeout(read, REFRESH_MS);
    };
    void read();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, []);
  return { overview, error };
}

/** The panel for one task. Its plan, actions and history are still to be built. */
function Panel({ task, empty }: { task: Row | undefined; empty: boolean }) {
  if (!task) {
    return (
      <main className="panel">
        {empty && (
          <p className="panel-note">
            No tasks yet. Add one with <code>bigpace task add</code>.
          </p>
        )}
      </main>
    );
  }
  return (
    <main className="panel">
      <div className="panel-state">
        <span className={`panel-label state-${task.icon}`}>
          <Icon name={task.icon} />
          {task.label}
        </span>
        <span>{task.project}</span>
      </div>
      <h1>{task.title}</h1>
      <p className="panel-note">
        Details and actions are still being built. For now:{' '}
        <code>bigpace task show {task.id}</code>
      </p>
    </main>
  );
}

export function App() {
  const { overview, error } = useOverview();
  const [page, setPage] = useState<Page>('tasks');
  const [chosen, setChosen] = useState<string | null>(null);
  const [picked, setPicked] = useState<number | null>(null);
  const [doneOpen, setDoneOpen] = useState(false);

  const all = overview?.tasks ?? [];
  // a project that has gone can't stay chosen
  const project = overview?.projects.some((p) => p.name === chosen) ? chosen : null;
  const shown = project ? all.filter((task) => task.project === project) : all;
  // the list is in the order to open them in: needs you first
  const open = shown.find((task) => task.id === picked) ?? shown[0];
  // once shown, a task stays open when the list changes around it
  const openId = open?.id;
  useEffect(() => {
    if (openId !== undefined) setPicked(openId);
  }, [openId]);
  const elsewhere = project
    ? all.filter((task) => task.group === 'needs' && task.project !== project).length
    : 0;

  return (
    <div className="app">
      <Menu page={page} onOpen={setPage} />
      <div className="content">
        <Header overview={overview} />
        {error && (
          <p role="alert" className="app-error">
            Can't read the tasks: {error}
          </p>
        )}
        {page === 'tasks' ? (
          <div className="body">
            <div className="list-column">
              {overview && (
                <>
                  <Filter overview={overview} project={project} onChoose={setChosen} />
                  {elsewhere > 0 && (
                    <div className="notice">
                      <span className="state-needs">
                        <Icon name="needs" />
                      </span>
                      <span>
                        {elsewhere === 1
                          ? '1 task needs you in another project'
                          : `${elsewhere} tasks need you in other projects`}
                      </span>
                      <button type="button" className="layered" onClick={() => setChosen(null)}>
                        Show all
                      </button>
                    </div>
                  )}
                  <TaskList
                    tasks={shown}
                    filtered={project !== null}
                    selected={open?.id ?? null}
                    doneOpen={doneOpen}
                    onSelect={setPicked}
                    onToggleDone={() => setDoneOpen(!doneOpen)}
                  />
                </>
              )}
            </div>
            <Panel task={open} empty={overview !== null && all.length === 0} />
          </div>
        ) : (
          <div className="body">
            <main className="panel">
              <h1>{page === 'projects' ? 'Projects' : 'Settings'}</h1>
              <p className="panel-note">
                This page is still being built.
                {page === 'projects' && (
                  <>
                    {' '}
                    For now: <code>bigpace project list</code>
                  </>
                )}
              </p>
            </main>
          </div>
        )}
      </div>
    </div>
  );
}
