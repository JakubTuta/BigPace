import { useEffect, useRef, type KeyboardEvent } from 'react';

import type { Group, Row } from './api';
import { Icon } from './Icon';

const groups: { group: Group; heading: string; empty: string }[] = [
  { group: 'needs', heading: 'Needs you', empty: 'All clear. Nothing needs you.' },
  { group: 'running', heading: 'Running', empty: 'Nothing is running.' },
  { group: 'waiting', heading: 'Waiting', empty: 'Nothing is waiting.' },
  { group: 'queued', heading: 'Queued and scheduled', empty: 'The queue is empty.' },
];

/** Up and Down move between the rows. Enter opens one, as for any button. */
export function moveFocus(event: KeyboardEvent<HTMLDivElement>) {
  const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
  if (!step) return;
  const rows = [...event.currentTarget.querySelectorAll<HTMLButtonElement>('.row')];
  const next = rows[rows.indexOf(document.activeElement as HTMLButtonElement) + step];
  if (next) {
    event.preventDefault();
    next.focus();
  }
}

interface Props {
  tasks: Row[];
  /** A single project is shown: groups without tasks disappear. */
  filtered: boolean;
  selected: number | null;
  doneOpen: boolean;
  onSelect: (id: number) => void;
  onToggleDone: () => void;
}

export function TaskList({ tasks, filtered, selected, doneOpen, onSelect, onToggleDone }: Props) {
  const rows = (list: Row[]) =>
    list.map((task) => (
      <button
        key={task.id}
        type="button"
        className="row layered"
        aria-current={task.id === selected ? 'true' : undefined}
        onClick={() => onSelect(task.id)}
      >
        <span className={`state-${task.icon}`}>
          <Icon name={task.icon} />
        </span>
        <span className="row-text">
          <span className="row-title">{task.title}</span>
          <span className="row-meta">
            {task.short} · {task.project}
          </span>
        </span>
        <span className="row-time">{task.time}</span>
      </button>
    ));

  // the open task is always in view, a new one included
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.querySelector('[aria-current]')?.scrollIntoView({ block: 'nearest' });
  }, [selected]);

  const done = tasks.filter((task) => task.group === 'done');
  return (
    <div className="task-list" ref={list} onKeyDown={moveFocus}>
      {groups.map(({ group, heading, empty }) => {
        const list = tasks.filter((task) => task.group === group);
        if (filtered && !list.length) return null;
        return (
          <section key={group} className="group">
            <h2 className={group === 'needs' ? 'group-heading state-needs' : 'group-heading'}>
              {heading}
            </h2>
            {list.length ? rows(list) : <p className="group-empty">{empty}</p>}
          </section>
        );
      })}
      {done.length > 0 && (
        <section className="group">
          <h2 className="group-heading">
            <button
              type="button"
              className="done-toggle layered"
              aria-expanded={doneOpen}
              onClick={onToggleDone}
            >
              Done in the last 7 days ({done.length})
              <Icon name={doneOpen ? 'chevron-down' : 'chevron-right'} />
            </button>
          </h2>
          {doneOpen && rows(done)}
        </section>
      )}
    </div>
  );
}
