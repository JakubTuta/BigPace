import { listen } from '@tauri-apps/api/event';
import { useCallback, useEffect, useRef, useState } from 'react';

import {
  continueQueue,
  quit,
  readDetail,
  readIssue,
  readOverview,
  setupNeeded,
  type Detail,
  type IssueDraft,
  type NewIssue,
  type Overview,
} from './api';
import { Dialog } from './Dialog';
import { Filter } from './Filter';
import { Header } from './Header';
import { Icon } from './Icon';
import { useInbox } from './inbox';
import { Menu, type Page } from './Menu';
import { NewTask } from './NewTask';
import { Projects } from './Projects';
import { Settings } from './Settings';
import { Setup } from './Setup';
import { TaskList } from './TaskList';
import { TaskPanel } from './TaskPanel';

const REFRESH_MS = 2000;
const TOAST_MS = 3500;

/** The latest overview, asked for again every couple of seconds and when `refresh` is called. */
function useOverview() {
  const [overview, setOverview] = useState<Overview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [asked, setAsked] = useState(0);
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
  }, [asked]);
  const refresh = useCallback(() => setAsked((times) => times + 1), []);
  return { overview, error, refresh };
}

/**
 * The open task's details, read again with every overview. Those read before are kept, so going
 * back to a task shows it at once.
 */
function useDetail(id: number | undefined, overview: Overview | null) {
  const read = useRef(new Map<number, Detail>());
  const [, setTimes] = useState(0);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (id === undefined) return;
    let stale = false;
    readDetail(id).then(
      (detail) => {
        if (stale) return;
        read.current.set(id, detail);
        setError(null);
        setTimes((times) => times + 1);
      },
      (reason) => {
        if (!stale) setError(String(reason));
      },
    );
    return () => {
      stale = true;
    };
  }, [id, overview]);
  return { detail: id === undefined ? undefined : read.current.get(id), error };
}

/** A short word on what was just done. */
function useToast() {
  const [toast, setToast] = useState<{ text: string } | null>(null);
  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), TOAST_MS);
    return () => window.clearTimeout(timer);
  }, [toast]);
  const show = (text: string) => setToast(text ? { text } : null);
  return { text: toast?.text, show };
}

/** What the tray asks of the window: a new task, or whether to quit. */
function useTray(onNewTask: () => void) {
  const [quitting, setQuitting] = useState<string | null>(null);
  const newTask = useRef(onNewTask);
  newTask.current = onNewTask;
  useEffect(() => {
    const asked = [
      listen('new-task', () => newTask.current()),
      listen<string>('quit-asked', (event) => setQuitting(event.payload)),
    ];
    return () => {
      asked.forEach((stop) => void stop.then((unlisten) => unlisten()));
    };
  }, []);
  return { quitting, keepRunning: () => setQuitting(null) };
}

export function App() {
  const { overview, error, refresh } = useOverview();
  const toast = useToast();
  const [page, setPage] = useState<Page>('tasks');
  const [chosen, setChosen] = useState<string | null>(null);
  const [picked, setPicked] = useState<number | null>(null);
  const [doneOpen, setDoneOpen] = useState(false);
  const [adding, setAdding] = useState(false);
  // the issue New task is filled in from, while it is
  const [issue, setIssue] = useState<IssueDraft | null>(null);
  // a task just made, to be opened as soon as the list has it
  const [made, setMade] = useState<number | null>(null);
  // whether first-run setup is on the screen; null while asking
  const [setup, setSetup] = useState<boolean | null>(null);
  useEffect(() => {
    // no telling: the app's own screens say what is wrong with the data
    setupNeeded().then(setSetup, () => setSetup(false));
  }, []);

  const all = overview?.tasks ?? [];
  // a project that has gone can't stay chosen
  const project = overview?.projects.some((p) => p.name === chosen) ? chosen : null;
  const shown = project ? all.filter((task) => task.project === project) : all;
  // the list is in the order to open them in: needs you first
  const open = shown.find((task) => task.id === picked) ?? shown[0];
  const canAdd = setup === false && !!overview?.projects.length;
  const startAdding = () => canAdd && setAdding(true);
  const inbox = useInbox(overview?.projects.map((p) => p.name).join('\n'));
  const newIssues = inbox.issues.filter((found) => !project || found.project === project);
  // a problem line starts with the project it is about
  const issueProblems = inbox.problems.filter((line) => !project || line.startsWith(`${project}: `));
  const fromIssue = (found: NewIssue) => {
    toast.show(`Reading issue #${found.number}`);
    readIssue(found.project, found.number).then(
      (draft) => {
        setIssue(draft);
        setAdding(true);
      },
      (reason) => toast.show(String(reason)),
    );
  };
  const tray = useTray(startAdding);
  // once shown, a task stays open when the list changes around it
  const openId = open?.id;
  const { detail, error: detailError } = useDetail(openId, overview);
  useEffect(() => {
    if (openId !== undefined) setPicked(openId);
  }, [openId]);
  const arrived = made !== null && all.some((task) => task.id === made);
  useEffect(() => {
    if (!arrived) return;
    setPicked(made);
    setMade(null);
  }, [arrived, made]);
  useEffect(() => {
    const keys = (event: KeyboardEvent) => {
      if (event.ctrlKey && event.key.toLowerCase() === 'n') {
        event.preventDefault();
        if (canAdd) setAdding(true);
      }
    };
    window.addEventListener('keydown', keys);
    return () => window.removeEventListener('keydown', keys);
  }, [canAdd]);
  const elsewhere = project
    ? all.filter((task) => task.group === 'needs' && task.project !== project).length
    : 0;

  if (setup === null) return null;
  if (setup) {
    return (
      <Setup
        onDone={() => {
          setSetup(false);
          refresh();
        }}
      />
    );
  }

  return (
    <div className="app">
      <Menu page={page} onOpen={setPage} />
      <div className="content">
        <Header overview={overview} onNewTask={startAdding} />
        {(error ?? detailError) && (
          <p role="alert" className="app-error">
            Can't read the tasks: {error ?? detailError}
          </p>
        )}
        {page === 'tasks' && (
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
                    queues={overview.queues}
                    onContinueQueue={(name) =>
                      continueQueue(name).then(
                        () => {
                          toast.show('The queue goes on');
                          refresh();
                        },
                        (reason) => toast.show(String(reason)),
                      )
                    }
                    onToggleDone={() => setDoneOpen(!doneOpen)}
                    issues={newIssues}
                    problems={issueProblems}
                    onIssue={fromIssue}
                  />
                </>
              )}
            </div>
            {open ? (
              <TaskPanel
                // a half-written answer belongs to the task it was typed for
                key={open.id}
                task={open}
                detail={detail}
                onDone={(message) => {
                  toast.show(message);
                  refresh();
                }}
              />
            ) : (
              <main className="panel">
                {overview !== null && all.length === 0 && (
                  <p className="panel-note">
                    {canAdd
                      ? 'No tasks yet. Add one with New task.'
                      : 'No tasks yet. Add a project first, on the Projects page.'}
                  </p>
                )}
              </main>
            )}
          </div>
        )}
        <Projects
          shown={page === 'projects'}
          overview={overview}
          onToast={toast.show}
          onChanged={refresh}
        />
        <Settings shown={page === 'settings'} />
      </div>
      <NewTask
        open={adding}
        project={project}
        issue={issue}
        onClose={() => {
          setAdding(false);
          setIssue(null);
        }}
        onCreated={(task, into) => {
          // one that the filter would hide must be seen
          if (project !== null && project !== into) setChosen(null);
          setPage('tasks');
          setMade(task.id);
          toast.show(`Created "${task.title}"`);
          refresh();
          inbox.reload();
        }}
      />
      <Dialog
        open={tray.quitting !== null}
        labelledBy="quit"
        className="quit"
        onClose={tray.keepRunning}
      >
        <h2 id="quit">Quit Big Pace?</h2>
        <p>{tray.quitting}</p>
        <div className="actions">
          <button type="button" className="button light" onClick={() => void quit()}>
            Quit
          </button>
          <button
            type="button"
            className="button quiet layered"
            data-focus
            onClick={tray.keepRunning}
          >
            Keep running
          </button>
        </div>
      </Dialog>
      <div role="status" className="toast-place">
        {toast.text && <p className="toast">{toast.text}</p>}
      </div>
    </div>
  );
}
