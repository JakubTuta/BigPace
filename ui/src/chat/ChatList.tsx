import type { ChatRow } from '../api';
import { Icon } from '../shared/Icon';

interface Props {
  rows: ChatRow[];
  projects: string[];
  /** The project the list is narrowed to; null for all. */
  filter: string | null;
  onFilter: (project: string | null) => void;
  open: number | null;
  /** Opens a chat; null starts a new one. */
  onOpen: (id: number | null) => void;
}

export function ChatList({ rows, projects, filter, onFilter, open, onOpen }: Props) {
  return (
    <div className="list-column">
      <div role="group" aria-label="Filter by project" className="chips">
        {[null, ...projects].map((name) => (
          <button
            key={name ?? ''}
            type="button"
            className="chip layered"
            aria-pressed={name === filter}
            onClick={() => onFilter(name)}
          >
            {name ?? 'All'}
          </button>
        ))}
      </div>
      <button type="button" className="button neutral new-chat" onClick={() => onOpen(null)}>
        <Icon name="plus" />
        New chat
      </button>
      <div className="task-list">
        <section className="group">
          {rows.map((row) => (
            <button
              key={row.id}
              type="button"
              className="row layered"
              aria-current={row.id === open || undefined}
              onClick={() => onOpen(row.id)}
            >
              <span className="row-text">
                <span className="row-title">{row.title}</span>
                <span className="row-meta">
                  {row.project}
                  {row.running
                    ? ' · answering'
                    : row.tasks > 0 && ` · ${row.tasks} ${row.tasks === 1 ? 'task' : 'tasks'}`}
                </span>
              </span>
              <span className="row-time">{row.time}</span>
            </button>
          ))}
        </section>
      </div>
    </div>
  );
}
