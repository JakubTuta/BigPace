// What waits for you, across all projects: the page the app opens on.
import type { ReactNode } from 'react';

import type { MyPull, NewIssue, Row, Waiting, Waits } from '../api';
import { Icon, type IconName } from '../shared/Icon';
import { moveFocus } from '../shared/moveFocus';
import { reviewKey } from './reviews';

interface LineProps {
  icon: IconName;
  /** How the icon is colored. */
  tone: string;
  title: string;
  /** What is up, and where. */
  meta: string;
  time?: string;
  current?: boolean;
  onOpen: () => void;
}

/** A row like the task list's. */
function Line({ icon, tone, title, meta, time, current, onOpen }: LineProps) {
  return (
    <button
      type="button"
      className="row layered"
      aria-current={current ? 'true' : undefined}
      onClick={onOpen}
    >
      <span className={tone}>
        <Icon name={icon} />
      </span>
      <span className="row-text">
        <span className="row-title">{title}</span>
        <span className="row-meta">{meta}</span>
      </span>
      {time && <span className="row-time">{time}</span>}
    </button>
  );
}

/** A heading and its rows; nothing where there are none. */
function Part({ heading, tone, rows }: { heading: string; tone?: string; rows: ReactNode[] }) {
  if (rows.length === 0) return null;
  return (
    <section className="group">
      <h2 className={tone ? `group-heading ${tone}` : 'group-heading'}>{heading}</h2>
      {rows}
    </section>
  );
}

/** What is up with a pull request of yours, and whether something is to be done about it. */
function standing(pull: MyPull) {
  const said = [...(pull.draft ? ['draft'] : []), ...pull.held].join(', ');
  const toFix = pull.held.some((why) => why !== 'waits for a review');
  return { said: said || 'nothing holds it up', toFix };
}

const sentence = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

interface Props {
  /** The tasks that need you; null until the tasks have been read. */
  needs: Row[] | null;
  /** What GitHub has; null while it is asked for the first time. */
  waits: Waits | null;
  /** The review that is open, as reviewKey gives it. */
  reviewing: string | null;
  /** The one a review is being drafted for. */
  drafting: string | null;
  onTask: (id: number) => void;
  onPull: (pull: MyPull) => void;
  onReview: (review: Waiting) => void;
  onIssue: (issue: NewIssue) => void;
}

export function Today(props: Props) {
  const { waits, reviewing, drafting, onTask, onPull, onReview, onIssue } = props;
  const needs = props.needs ?? [];
  // a task that needs you since GitHub was last asked stands for its pull request
  const pulls = (waits?.pulls ?? []).filter((pull) => !needs.some((task) => task.id === pull.task));
  const reviews = waits?.reviews ?? [];
  const issues = waits?.issues ?? [];
  const problems = waits?.problems ?? [];
  const empty = !needs.length && !pulls.length && !reviews.length && !issues.length;
  const clear = props.needs !== null && waits !== null && empty && !problems.length;

  return (
    <div className="task-list" onKeyDown={moveFocus}>
      {clear && <p className="group-empty">All clear. Nothing waits for you.</p>}
      <Part
        heading="Needs you"
        tone="state-needs"
        rows={needs.map((task) => (
          <Line
            key={task.id}
            icon={task.icon}
            tone={`state-${task.icon}`}
            title={task.title}
            meta={`${task.short} · ${task.project}`}
            time={task.time}
            onOpen={() => onTask(task.id)}
          />
        ))}
      />
      <Part
        heading="Your pull requests"
        rows={pulls.map((pull) => {
          const { said, toFix } = standing(pull);
          return (
            <Line
              key={`${pull.project}#${pull.number}`}
              icon="pull"
              tone={toFix ? 'row-icon caution-icon' : 'row-icon'}
              title={pull.title}
              meta={`${sentence(said)} · #${pull.number} · ${pull.project}`}
              onOpen={() => onPull(pull)}
            />
          );
        })}
      />
      <Part
        heading="Reviews for you"
        rows={reviews.map((review) => {
          const key = reviewKey(review);
          const said =
            key === drafting
              ? 'Drafting'
              : review.stale
                ? 'Changed since your draft'
                : review.drafted
                  ? 'Draft ready'
                  : 'Waits for your review';
          return (
            <Line
              key={key}
              icon="review"
              tone="row-icon"
              title={review.title}
              meta={`${said} · #${review.number} · ${review.project} · ${review.author}`}
              current={key === reviewing}
              onOpen={() => onReview(review)}
            />
          );
        })}
      />
      <Part
        heading="New issues"
        rows={issues.map((issue) => (
          <Line
            key={`${issue.project}#${issue.number}`}
            icon="issue"
            tone="row-icon"
            title={issue.title}
            meta={`Not a task yet · #${issue.number} · ${issue.project}`}
            onOpen={() => onIssue(issue)}
          />
        ))}
      />
      {waits === null && (
        <p className="group-empty" role="status">
          Reading GitHub…
        </p>
      )}
      {problems.map((line) => (
        <p key={line} className="group-empty" title={line}>
          Couldn't read {line.split('\n')[0]}
        </p>
      ))}
    </div>
  );
}
