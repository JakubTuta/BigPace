import type { Planned } from '../../api';

interface Props {
  task: Planned;
  number: number;
  editing: boolean;
  onChange: (part: Partial<Planned>) => void;
  onEdit: () => void;
  onRemove: () => void;
}

/** One of the first tasks, to read, and to edit in place. */
export function PlannedTask({ task, number, editing, onChange, onEdit, onRemove }: Props) {
  return (
    <article className="proposal">
      {editing ? (
        <>
          <div className="field">
            <label htmlFor="new-task-title">Title</label>
            <input
              id="new-task-title"
              value={task.title}
              onChange={(event) => onChange({ title: event.target.value })}
            />
          </div>
          <div className="field">
            <label htmlFor="new-task-description">Description</label>
            <textarea
              id="new-task-description"
              rows={4}
              value={task.description}
              onChange={(event) => onChange({ description: event.target.value })}
            />
          </div>
          <div className="field">
            <label htmlFor="new-task-done">Done when, one to a line</label>
            <textarea
              id="new-task-done"
              rows={4}
              value={task.done_when.join('\n')}
              onChange={(event) => onChange({ done_when: event.target.value.split('\n') })}
            />
          </div>
        </>
      ) : (
        <>
          <div className="proposal-head">
            <span className="hint">{number}</span>
            <h3>{task.title}</h3>
          </div>
          <p>{task.description}</p>
          <h4>Done when</h4>
          <ul>
            {task.done_when.map((item, index) => (
              <li key={index}>{item}</li>
            ))}
          </ul>
        </>
      )}
      <div className="actions">
        <button type="button" className="button quiet layered" onClick={onEdit}>
          {editing ? 'Done' : 'Edit'}
        </button>
        <button type="button" className="button quiet layered" onClick={onRemove}>
          Remove
        </button>
      </div>
    </article>
  );
}
