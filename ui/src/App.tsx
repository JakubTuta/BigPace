import { listen } from '@tauri-apps/api/event';
import { useCallback, useEffect, useRef, useState } from 'react';

import {
  continueQueue,
  linkProposal,
  openPull,
  quit,
  readDetail,
  readIssue,
  readOverview,
  readTaskForm,
  refreshUsage,
  reorderQueue,
  setupNeeded,
  type ActionKind,
  type Detail,
  type MyPull,
  type NewIssue,
  type Overview,
} from './api';
import { Banner } from './Banner';
import { Chat } from './Chat';
import { Dialog } from './Dialog';
import { Filter } from './Filter';
import { Header } from './Header';
import { Icon } from './Icon';
import { ReviewPanel } from './ReviewPanel';
import { reviewKey, useDrafting } from './reviews';
import { Menu, type Page } from './Menu';
import { NewTask, type Seed } from './NewTask';
import { Notes } from './Notes';
import { Projects } from './Projects';
import { RowMenu } from './RowMenu';
import { Settings } from './Settings';
import { Setup } from './Setup';
import { TaskList } from './TaskList';
import { TaskPanel } from './TaskPanel';
import { Today } from './Today';
import { useWaits } from './waits';

const REFRESH_MS = 2000;
const TOAST_MS = 3500;
/** How often the plan's limits are asked for, and how soon again on coming back to the window. */
const USAGE_EVERY_MS = 5 * 60_000;
const USAGE_BACK_MS = 60_000;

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
  // the task that has been read since it was opened, and not only remembered
  const [readFor, setReadFor] = useState<number>();
  useEffect(() => setReadFor(undefined), [id]);
  useEffect(() => {
    if (id === undefined) return;
    let stale = false;
    readDetail(id).then(
      (detail) => {
        if (stale) return;
        read.current.set(id, detail);
        setReadFor(id);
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
  const detail = id === undefined ? undefined : read.current.get(id);
  return { detail, current: readFor === id, error };
}

/** A short word on what was just done. */
function useToast() {
  const [toast, setToast] = useState<{ text: string } | null>(null);
  useEffect(() => {
    if (!toast) return;
    // a longer one stays long enough to be read
    const timer = window.setTimeout(
      () => setToast(null),
      Math.max(TOAST_MS, toast.text.length * 60),
    );
    return () => window.clearTimeout(timer);
  }, [toast]);
  const show = (text: string) => setToast(text ? { text } : null);
  return { text: toast?.text, show };
}

/** Keeps the header's limits current. They are the account's, so they move without the app. */
function useUsage(refresh: () => void) {
  useEffect(() => {
    let asked = 0;
    const read = (after: number) => {
      if (document.hidden || Date.now() - asked < after) return;
      asked = Date.now();
      // without an answer the header keeps the last one, and says how old it is
      refreshUsage().then(refresh, () => {});
    };
    const back = () => read(USAGE_BACK_MS);
    read(0);
    const timer = window.setInterval(() => read(USAGE_EVERY_MS), USAGE_BACK_MS);
    window.addEventListener('focus', back);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener('focus', back);
    };
  }, [refresh]);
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
  useUsage(refresh);
  const [page, setPage] = useState<Page>('today');
  const [chosen, setChosen] = useState<string | null>(null);
  const [picked, setPicked] = useState<number | null>(null);
  const [doneOpen, setDoneOpen] = useState(false);
  const [adding, setAdding] = useState(false);
  // what New task is filled in from, while it is: an issue, or a task
  const [seed, setSeed] = useState<Seed | null>(null);
  const [query, setQuery] = useState('');
  const [menu, setMenu] = useState<{ id: number; at: { x: number; y: number } } | null>(null);
  // a button chosen in a row's menu, for the panel to press
  const [wanted, setWanted] = useState<{ id: number; kind: ActionKind } | null>(null);
  const search = useRef<HTMLInputElement>(null);
  // Settings is to open on the system check
  const [fixing, setFixing] = useState(false);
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
  const inProject = project ? all.filter((task) => task.project === project) : all;
  const sought = query.trim().toLowerCase();
  const shown = sought
    ? inProject.filter((task) =>
        [task.title, task.project, task.queue ?? '', task.short].some((text) =>
          text.toLowerCase().includes(sought),
        ),
      )
    : inProject;
  // the list is in the order to open them in: needs you first. A search doesn't close what is open.
  const open = inProject.find((task) => task.id === picked) ?? shown[0];
  const canAdd = setup === false && !!overview?.projects.length;
  const startAdding = () => canAdd && setAdding(true);
  const {
    found: waits,
    reload: rereadGitHub,
    freshen,
  } = useWaits(overview?.projects.map((p) => p.name).join('\n'));
  const reviews = useDrafting(toast.show, rereadGitHub);
  // the pull request that is open beside the Today list
  const [reviewed, setReviewed] = useState<string | null>(null);
  // one that has been reviewed leaves the list, and the panel with it
  const review = waits?.reviews.find((found) => reviewKey(found) === reviewed);
  useEffect(() => {
    if (page === 'today') freshen();
  }, [page, freshen]);
  // a row of the task list is to have the keyboard, after it was opened from elsewhere
  const [focusRow, setFocusRow] = useState(false);
  useEffect(() => {
    if (!focusRow || page !== 'tasks') return;
    document.querySelector<HTMLElement>('.task-list .row[aria-current]')?.focus();
    setFocusRow(false);
  }, [focusRow, page]);
  const fromIssue = (found: NewIssue) => {
    toast.show(`Reading issue #${found.number}`);
    readIssue(found.project, found.number).then(
      (draft) => {
        setSeed({ mode: 'issue', issue: draft });
        setAdding(true);
      },
      (reason) => toast.show(String(reason)),
    );
  };
  const tray = useTray(startAdding);
  const fix = useCallback(() => {
    setFixing(true);
    setPage('settings');
  }, []);
  const fixed = useCallback(() => setFixing(false), []);
  const signedOut = !!waits?.problems.some((line) => line.includes('gh auth login'));
  const fromTask = (id: number, mode: 'edit' | 'copy') => {
    readTaskForm(id).then(
      (form) => {
        setSeed({ mode, id, form });
        setAdding(true);
      },
      (reason) => toast.show(String(reason)),
    );
  };
  /** Shows a task on the Tasks page, if the list still has it. */
  const openTask = (id: number) => {
    const task = all.find((one) => one.id === id);
    if (!task) return false;
    if (project !== null && task.project !== project) setChosen(null);
    if (task.group === 'done') setDoneOpen(true);
    setPicked(id);
    setPage('tasks');
    setFocusRow(true);
    return true;
  };
  // the task that opened it says more than GitHub's page does
  const fromPull = (pull: MyPull) => {
    if (pull.task !== null && openTask(pull.task)) return;
    openPull(pull.project, pull.number).catch((reason) => toast.show(String(reason)));
  };
  // the dragged task takes the place of the one it is dropped on
  const drop = (from: number, onto: number) => {
    const name = all.find((task) => task.id === from)?.queue;
    if (!name) return;
    const order = all.filter((task) => task.queue === name).map((task) => task.id);
    const to = order.indexOf(onto);
    if (to < 0) return;
    order.splice(order.indexOf(from), 1);
    order.splice(to, 0, from);
    reorderQueue(name, order).then(refresh, (reason) => toast.show(String(reason)));
  };
  const closeMenu = useCallback((back: boolean) => {
    setMenu(null);
    if (back) document.querySelector<HTMLElement>('.task-list .row[aria-current]')?.focus();
  }, []);
  // once shown, a task stays open when the list changes around it
  const openId = open?.id;
  const { detail, current, error: detailError } = useDetail(openId, overview);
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
      if (event.ctrlKey && event.key.toLowerCase() === 'f') {
        event.preventDefault();
        search.current?.focus();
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
        <Banner
          blocked={overview?.blocked ?? null}
          signedOut={signedOut}
          onFix={fix}
          onChecked={toast.show}
          onSignedIn={rereadGitHub}
        />
        {(error ?? detailError) && (
          <p role="alert" className="app-error">
            Can't read the tasks: {error ?? detailError}
          </p>
        )}
        {page === 'today' && (
          <div className={review ? 'body today split' : 'body today'}>
            <div className="list-column">
              <Today
                needs={overview?.tasks.filter((task) => task.group === 'needs') ?? null}
                waits={waits}
                reviewing={review ? reviewKey(review) : null}
                drafting={reviews.drafting}
                onTask={openTask}
                onPull={fromPull}
                onReview={(found) =>
                  setReviewed((now) => (now === reviewKey(found) ? null : reviewKey(found)))
                }
                onIssue={fromIssue}
              />
            </div>
            {review && (
              <ReviewPanel
                key={reviewKey(review)}
                review={review}
                drafting={reviews.drafting === reviewKey(review)}
                busy={reviews.drafting !== null && reviews.drafting !== reviewKey(review)}
                error={reviews.failed[reviewKey(review)] ?? null}
                onDraft={() => reviews.draft(review.project, review.number)}
                onDone={toast.show}
              />
            )}
          </div>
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
                  {all.length > 0 && (
                    <input
                      ref={search}
                      type="search"
                      className="search"
                      aria-label="Search tasks"
                      placeholder="Search tasks"
                      value={query}
                      onChange={(event) => setQuery(event.target.value)}
                    />
                  )}
                  <TaskList
                    searching={sought !== ''}
                    onDrop={drop}
                    onMenu={(id, at) => {
                      setPicked(id);
                      setMenu({ id, at });
                    }}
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
                current={current}
                onForm={(mode) => fromTask(open.id, mode)}
                onFix={fix}
                wanted={wanted?.id === open.id ? wanted.kind : null}
                running={overview?.counts.running ?? 0}
                onTaken={() => setWanted(null)}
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
        <Chat
          shown={page === 'chat'}
          overview={overview}
          onToast={toast.show}
          onStarted={refresh}
          onOpenTask={openTask}
          onEdit={(proposed) => {
            setSeed({ mode: 'chat', ...proposed });
            setAdding(true);
          }}
        />
        <Projects
          shown={page === 'projects'}
          overview={overview}
          onToast={toast.show}
          onChanged={refresh}
        />
        <Notes shown={page === 'notes'} onToast={toast.show} />
        <Settings shown={page === 'settings'} fixing={fixing} onShown={fixed} />
      </div>
      <NewTask
        open={adding}
        project={project}
        seed={seed}
        onClose={() => {
          setAdding(false);
          setSeed(null);
        }}
        onCreated={(task, into, changed) => {
          // one that the filter would hide must be seen
          if (project !== null && project !== into) setChosen(null);
          // one made of a chat's proposal is noted on it, and the chat stays open
          if (seed?.mode === 'chat') {
            linkProposal(seed.chat, seed.turn, seed.index, task.id).catch((reason) =>
              toast.show(String(reason)),
            );
          } else {
            setPage('tasks');
            setMade(task.id);
          }
          toast.show(`${changed ? 'Saved' : 'Created'} "${task.title}"`);
          refresh();
          rereadGitHub();
        }}
      />
      {menu && menu.id === open?.id && detail && detail.actions.length > 0 && (
        <RowMenu
          at={menu.at}
          actions={detail.actions}
          onClose={closeMenu}
          onChoose={(action) => {
            setWanted({ id: menu.id, kind: action.kind });
            setMenu(null);
          }}
        />
      )}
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
