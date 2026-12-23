import { Fragment, useEffect, useRef, type KeyboardEvent } from 'react';

import type { Group, NewIssue, QueueRow, Row, Waiting } from './api';
import { Icon } from './Icon';
import { reviewKey } from './reviews';

/** A group without words for being empty is only shown when it has tasks. */
const groups: { group: Group; heading: string; empty: string | null }[] = [
  { group: 'needs', heading: 'Needs you', empty: 'All clear. Nothing needs you.' },
  { group: 'new', heading: 'To set up', empty: null },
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
  queues: QueueRow[];
  onContinueQueue: (name: string) => void;
  /** A queued task was dropped on another of its queue. */
  onDrop: (dragged: number, onto: number) => void;
  onMenu: (id: number, at: { x: number; y: number }) => void;
  /** Something is being searched for: groups without a match disappear. */
  searching: boolean;
  onToggleDone: () => void;
  /** Issues nobody has made a task of yet. */
  issues: NewIssue[];
  /** Why some couldn't be read. */
  problems: string[];
  onIssue: (issue: NewIssue) => void;
  /** Teammates' pull requests that wait for your review. */
  reviews: Waiting[];
  reviewProblems: string[];
  /** The one that is open, as reviewKey gives it. */
  reviewing: string | null;
  /** The one a review is being drafted for. */
  drafting: string | null;
  onReview: (review: Waiting) => void;
}

export function TaskList(props: Props) {
  const { tasks, filtered, selected, doneOpen, onSelect, onToggleDone } = props;
  const { issues, problems, onIssue, queues, onContinueQueue } = props;
  const { onDrop, onMenu, searching } = props;
  const { reviews, reviewProblems, reviewing, drafting, onReview } = props;
  // the queued task being dragged
  const dragged = useRef<Row | null>(null);
  const rows = (list: Row[]) =>
    list.map((task) => (
      <button
        key={task.id}
        type="button"
        className="row layered"
        aria-current={task.id === selected ? 'true' : undefined}
        onClick={() => onSelect(task.id)}
        onContextMenu={(event) => {
          event.preventDefault();
          const row = event.currentTarget.getBoundingClientRect();
          // from the keyboard there is no pointer to open it at
          const at = event.clientX || event.clientY;
          onMenu(task.id, {
            x: at ? event.clientX : row.left + 48,
            y: at ? event.clientY : row.bottom - 8,
          });
        }}
        draggable={task.queue !== null}
        onDragStart={(event) => {
          dragged.current = task;
          event.dataTransfer.effectAllowed = 'move';
          event.dataTransfer.setData('text/plain', task.title);
        }}
        onDragOver={(event) => {
          const from = dragged.current;
          if (from && from.id !== task.id && from.queue === task.queue) event.preventDefault();
        }}
        onDrop={(event) => {
          event.preventDefault();
          if (dragged.current) onDrop(dragged.current.id, task.id);
          dragged.current = null;
        }}
        onDragEnd={() => {
          dragged.current = null;
        }}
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

  // each queue's tasks come one after another, under a line that says how it moves
  const queued = (list: Row[]) =>
    list.map((task, index) => {
      const queue =
        task.queue !== list[index - 1]?.queue && queues.find((q) => q.name === task.queue);
      return (
        <Fragment key={task.id}>
          {queue && (
            <div className="queue-head">
              <h3>
                Queue “{queue.name}” · {queue.paused ? 'paused' : queue.rule}
              </h3>
              {queue.paused && (
                <button
                  type="button"
                  className="layered"
                  onClick={() => onContinueQueue(queue.name)}
                >
                  Continue queue
                </button>
              )}
            </div>
          )}
          {rows([task])}
        </Fragment>
      );
    });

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
        if ((filtered || searching || !empty) && !list.length) return null;
        return (
          <section key={group} className="group">
            <h2 className={group === 'needs' ? 'group-heading state-needs' : 'group-heading'}>
              {heading}
            </h2>
            {!list.length && <p className="group-empty">{empty}</p>}
            {group === 'queued' ? queued(list) : rows(list)}
          </section>
        );
      })}
      {(issues.length > 0 || problems.length > 0) && (
        <section className="group">
          <h2 className="group-heading">New issues</h2>
          {issues.map((issue) => (
            <button
              key={`${issue.project}#${issue.number}`}
              type="button"
              className="row layered"
              onClick={() => onIssue(issue)}
            >
              <span className="state-queued">
                <Icon name="issue" />
              </span>
              <span className="row-text">
                <span className="row-title">{issue.title}</span>
                <span className="row-meta">
                  #{issue.number} · {issue.project}
                </span>
              </span>
            </button>
          ))}
          {problems.length > 0 && (
            <p className="group-empty" title={problems.join('\n')}>
              Couldn't read the issues from GitHub.
            </p>
          )}
        </section>
      )}
      {(reviews.length > 0 || reviewProblems.length > 0) && (
        <section className="group">
          <h2 className="group-heading">Reviews for you</h2>
          {reviews.map((review) => {
            const key = reviewKey(review);
            const state = review.stale ? 'Changed' : review.drafted ? 'Drafted' : '';
            return (
              <button
                key={key}
                type="button"
                className="row layered"
                aria-current={key === reviewing ? 'true' : undefined}
                onClick={() => onReview(review)}
              >
                <span className="state-queued">
                  <Icon name="review" />
                </span>
                <span className="row-text">
                  <span className="row-title">{review.title}</span>
                  <span className="row-meta">
                    #{review.number} · {review.project} · {review.author}
                  </span>
                </span>
                <span className="row-time">{key === drafting ? 'Drafting' : state}</span>
              </button>
            );
          })}
          {reviewProblems.length > 0 && (
            <p className="group-empty" title={reviewProblems.join('\n')}>
              Couldn't read the pull requests from GitHub.
            </p>
          )}
        </section>
      )}
      {searching && !tasks.length && <p className="group-empty">No task matches.</p>}
      {done.length > 0 && (
        <section className="group">
          <h2 className="group-heading">
            <button
              type="button"
              className="done-toggle layered"
              aria-expanded={doneOpen || searching}
              onClick={onToggleDone}
            >
              Done in the last 7 days ({done.length})
              <Icon name={doneOpen || searching ? 'chevron-down' : 'chevron-right'} />
            </button>
          </h2>
          {(doneOpen || searching) && rows(done)}
        </section>
      )}
    </div>
  );
}
