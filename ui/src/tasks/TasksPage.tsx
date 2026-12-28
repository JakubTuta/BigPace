import { useCallback, useState, type Ref } from 'react';

import { continueQueue, reorderQueue, type ActionKind, type Overview } from '../api';
import { Icon } from '../shared/Icon';
import { Filter } from './Filter';
import { RowMenu } from './RowMenu';
import type { TaskSelection } from './selection';
import { TaskList } from './TaskList';
import { TaskPanel } from './panel/TaskPanel';

interface Props {
  overview: Overview | null;
  tasks: TaskSelection;
  /** The search field, for Ctrl+F. */
  search: Ref<HTMLInputElement>;
  /** There is a project to add a task to. */
  canAdd: boolean;
  /** Opens the New task form on a task. */
  onForm: (id: number, mode: 'edit' | 'copy') => void;
  onFix: () => void;
  onToast: (message: string) => void;
  /** Something was done, and the list is to be read again. */
  onChanged: () => void;
}

/** The list of tasks, and the open one beside it. */
export function TasksPage(props: Props) {
  const { overview, tasks, search, canAdd, onForm, onFix, onToast, onChanged } = props;
  const { all, project, open, detail } = tasks;
  const [menu, setMenu] = useState<{ id: number; at: { x: number; y: number } } | null>(null);
  // a button chosen in a row's menu, for the panel to press
  const [wanted, setWanted] = useState<{ id: number; kind: ActionKind } | null>(null);
  const closeMenu = useCallback((back: boolean) => {
    setMenu(null);
    if (back) document.querySelector<HTMLElement>('.task-list .row[aria-current]')?.focus();
  }, []);

  const elsewhere = project
    ? all.filter((task) => task.group === 'needs' && task.project !== project).length
    : 0;
  // the dragged task takes the place of the one it is dropped on
  const drop = (from: number, onto: number) => {
    const name = all.find((task) => task.id === from)?.queue;
    if (!name) return;
    const order = all.filter((task) => task.queue === name).map((task) => task.id);
    const to = order.indexOf(onto);
    if (to < 0) return;
    order.splice(order.indexOf(from), 1);
    order.splice(to, 0, from);
    reorderQueue(name, order).then(onChanged, (reason) => onToast(String(reason)));
  };
  const goOn = (name: string) =>
    continueQueue(name).then(
      () => {
        onToast('The queue goes on');
        onChanged();
      },
      (reason) => onToast(String(reason)),
    );

  return (
    <>
      <div className="body">
        <div className="list-column">
          {overview && (
            <>
              <Filter overview={overview} project={project} onChoose={tasks.choose} />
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
                  <button type="button" className="layered" onClick={() => tasks.choose(null)}>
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
                  value={tasks.query}
                  onChange={(event) => tasks.setQuery(event.target.value)}
                />
              )}
              <TaskList
                searching={tasks.searching}
                onDrop={drop}
                onMenu={(id, at) => {
                  tasks.pick(id);
                  setMenu({ id, at });
                }}
                tasks={tasks.shown}
                filtered={project !== null}
                selected={open?.id ?? null}
                doneOpen={tasks.doneOpen}
                onSelect={tasks.pick}
                queues={overview.queues}
                onContinueQueue={goOn}
                onToggleDone={() => tasks.setDoneOpen(!tasks.doneOpen)}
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
            current={tasks.current}
            onForm={(mode) => onForm(open.id, mode)}
            onFix={onFix}
            wanted={wanted?.id === open.id ? wanted.kind : null}
            running={overview?.counts.running ?? 0}
            onTaken={() => setWanted(null)}
            onDone={(message) => {
              onToast(message);
              onChanged();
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
    </>
  );
}
