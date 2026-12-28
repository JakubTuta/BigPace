import type { Overview } from '../api';
import { Icon } from '../shared/Icon';

/** How much of a limit is used. Unknown is shown as such, never as zero. */
function Usage({ name, used, note }: { name: string; used: number | null; note?: string | null }) {
  const percent = used === null ? null : Math.round(used * 100);
  const level = percent === null || percent < 70 ? '' : percent < 90 ? 'caution' : 'error';
  return (
    <div className={`usage ${level}`}>
      <div className="usage-text">
        {name} <strong>{percent === null ? '—' : `${percent}%`}</strong>
        {note && <span>· resets {note}</span>}
        {level && <Icon name="caution" size={16} />}
      </div>
      <div className="usage-track">
        <div className="usage-used" style={{ width: `${Math.min(percent ?? 0, 100)}%` }} />
      </div>
    </div>
  );
}

interface Props {
  overview: Overview | null;
  onNewTask: () => void;
}

export function Header({ overview, onNewTask }: Props) {
  const noProjects = !overview?.projects.length;
  const counts = overview?.counts;
  const usage = overview?.usage;
  const credits = overview?.credits;
  // chosen in Settings, the plan's limits don't matter
  const onPlan = !credits?.chosen;
  return (
    <header className="header">
      <div className="counts">
        {(
          [
            ['needs', counts?.needs, 'need you'],
            ['running', counts?.running, 'running'],
            ['waiting', counts?.waiting, 'waiting'],
          ] as const
        ).map(([kind, count, words]) => (
          <span key={kind} className="count">
            <span className={`state-${kind}`}>
              <Icon name={kind} />
            </span>
            <span>
              <strong>{count ?? '—'}</strong> {words}
            </span>
          </span>
        ))}
      </div>
      <div className="header-end">
        <span className="plan">
          {!credits && 'claude.ai plan'}
          {credits?.chosen && 'API credits'}
          {credits && !credits.chosen && `API credits until ${credits.until}`}
        </span>
        {onPlan && (
          <>
            <Usage name="5-hour" used={usage?.five_hour ?? null} note={usage?.resets} />
            <Usage name="Weekly" used={usage?.weekly ?? null} />
            {usage?.as_of && <span className="as-of">as of {usage.as_of}</span>}
          </>
        )}
        {credits && (
          <span className="usage-text">
            Today about <strong>${credits.today.toFixed(2)}</strong> · month{' '}
            <strong>${credits.month.toFixed(2)}</strong>
          </span>
        )}
        <button
          type="button"
          className="button light"
          disabled={noProjects}
          title={noProjects ? 'Add a project first, on the Projects page' : undefined}
          onClick={onNewTask}
        >
          <Icon name="plus" size={18} />
          New task
        </button>
      </div>
    </header>
  );
}
