import { useCallback, useEffect, useRef, useState } from 'react';

import { linkProposal, setupNeeded } from '../api';
import { Chat } from '../chat/Chat';
import { Setup } from '../firstRun/Setup';
import { NewTask } from '../newTask/NewTask';
import { useNewTaskDialog } from '../newTask/useNewTaskDialog';
import { Notes } from '../notes/Notes';
import { Projects } from '../projects/Projects';
import { Settings } from '../settings/Settings';
import { useTaskSelection } from '../tasks/selection';
import { TasksPage } from '../tasks/TasksPage';
import { TodayPage } from '../today/TodayPage';
import { useWaits } from '../today/waits';
import { Banner } from './Banner';
import { Header } from './Header';
import { Menu, type Page } from './Menu';
import { useOverview, useUsage } from './overview';
import { useToast } from './toast';
import { QuitDialog, useTray } from './tray';

/** Ctrl+N adds a task, Ctrl+F goes to the search. */
function useShortcuts(onAdd: () => void, search: { current: HTMLElement | null }) {
  useEffect(() => {
    const keys = (event: KeyboardEvent) => {
      if (event.ctrlKey && event.key.toLowerCase() === 'n') {
        event.preventDefault();
        onAdd();
      }
      if (event.ctrlKey && event.key.toLowerCase() === 'f') {
        event.preventDefault();
        search.current?.focus();
      }
    };
    window.addEventListener('keydown', keys);
    return () => window.removeEventListener('keydown', keys);
  });
}

export function App() {
  const { overview, error, refresh } = useOverview();
  const toast = useToast();
  useUsage(refresh);
  const [page, setPage] = useState<Page>('today');
  const tasks = useTaskSelection(overview);
  const form = useNewTaskDialog(toast.show);
  const search = useRef<HTMLInputElement>(null);
  // Settings is to open on the system check
  const [fixing, setFixing] = useState(false);
  // whether first-run setup is on the screen; null while asking
  const [setup, setSetup] = useState<boolean | null>(null);
  useEffect(() => {
    // no telling: the app's own screens say what is wrong with the data
    setupNeeded().then(setSetup, () => setSetup(false));
  }, []);

  const canAdd = setup === false && !!overview?.projects.length;
  const startAdding = () => {
    if (canAdd) form.start();
  };
  const {
    found: waits,
    reload: rereadGitHub,
    freshen,
  } = useWaits(overview?.projects.map((p) => p.name).join('\n'));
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
  const tray = useTray(startAdding);
  useShortcuts(startAdding, search);
  const fix = useCallback(() => {
    setFixing(true);
    setPage('settings');
  }, []);
  const fixed = useCallback(() => setFixing(false), []);
  const signedOut = !!waits?.problems.some((line) => line.includes('gh auth login'));
  /** Shows a task on the Tasks page, if the list still has it. */
  const openTask = (id: number) => {
    if (!tasks.reveal(id)) return false;
    setPage('tasks');
    setFocusRow(true);
    return true;
  };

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
        {(error ?? tasks.detailError) && (
          <p role="alert" className="app-error">
            Can't read the tasks: {error ?? tasks.detailError}
          </p>
        )}
        <TodayPage
          shown={page === 'today'}
          needs={overview?.tasks.filter((task) => task.group === 'needs') ?? null}
          waits={waits}
          onTask={openTask}
          onIssue={form.fromIssue}
          onToast={toast.show}
          onGitHubChanged={rereadGitHub}
        />
        {page === 'tasks' && (
          <TasksPage
            overview={overview}
            tasks={tasks}
            search={search}
            canAdd={canAdd}
            onForm={form.fromTask}
            onFix={fix}
            onToast={toast.show}
            onChanged={refresh}
          />
        )}
        <Chat
          shown={page === 'chat'}
          overview={overview}
          onToast={toast.show}
          onStarted={refresh}
          onOpenTask={openTask}
          onEdit={(proposed) => form.startFrom({ mode: 'chat', ...proposed })}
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
        open={form.open}
        project={tasks.project}
        seed={form.seed}
        onClose={form.close}
        onCreated={(task, into, changed) => {
          // one that the filter would hide must be seen
          tasks.unfilter(into);
          // one made of a chat's proposal is noted on it, and the chat stays open
          const { seed } = form;
          if (seed?.mode === 'chat') {
            linkProposal(seed.chat, seed.turn, seed.index, task.id).catch((reason) =>
              toast.show(String(reason)),
            );
          } else {
            setPage('tasks');
            tasks.openWhenListed(task.id);
          }
          toast.show(`${changed ? 'Saved' : 'Created'} "${task.title}"`);
          refresh();
          rereadGitHub();
        }}
      />
      <QuitDialog {...tray} />
      <div role="status" className="toast-place">
        {toast.text && <p className="toast">{toast.text}</p>}
      </div>
    </div>
  );
}
