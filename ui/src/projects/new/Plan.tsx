import { useState } from 'react';

import type {
  Finish,
  NewProjectChoices,
  NewProjectForm,
  NewProjectView,
  Planned,
} from '../../api';
import { inside } from './inside';
import { PlannedTask } from './PlannedTask';

interface Props {
  tools: string;
  form: NewProjectForm;
  choices: NewProjectChoices;
  finishes: NewProjectView['finishes'];
  busy: boolean;
  onChange: (part: Partial<NewProjectChoices>) => void;
  onBack: () => void;
  onCreate: () => void;
}

/** Step 3: the plan, all of it open to change, and the button that makes it real. */
export function Plan(props: Props) {
  const { tools, form, choices, finishes, busy, onChange } = props;
  // the task whose fields are open
  const [editing, setEditing] = useState<number | null>(null);
  const changeTask = (at: number, part: Partial<Planned>) =>
    onChange({
      tasks: choices.tasks.map((task, other) => (other === at ? { ...task, ...part } : task)),
    });
  return (
    <>
      <section className="commands">
        <div>
          <h2>Tools</h2>
          <p>{tools}</p>
        </div>
        <div className="field">
          <label htmlFor="new-setup">Setup</label>
          <input
            id="new-setup"
            spellCheck={false}
            autoComplete="off"
            placeholder="None"
            value={choices.setup}
            onChange={(event) => onChange({ setup: event.target.value })}
          />
        </div>
        <div className="field">
          <label htmlFor="new-test">Test</label>
          <input
            id="new-test"
            spellCheck={false}
            autoComplete="off"
            value={choices.test}
            onChange={(event) => onChange({ test: event.target.value })}
          />
        </div>
      </section>
      <section className="commands">
        <div>
          <h2>CLAUDE.md</h2>
          <p>The rules every agent reads, from your starting point and your answers.</p>
        </div>
        <textarea
          aria-label="CLAUDE.md"
          rows={10}
          maxLength={20000}
          spellCheck={false}
          value={choices.claude_md}
          onChange={(event) => onChange({ claude_md: event.target.value })}
        />
      </section>
      <section className="commands">
        <div>
          <h2>First tasks</h2>
          <p>They run in this order, each on the work of the one before.</p>
        </div>
        {choices.tasks.map((task, at) => (
          <PlannedTask
            key={at}
            task={task}
            number={at + 1}
            editing={editing === at}
            onChange={(part) => changeTask(at, part)}
            onEdit={() => setEditing(editing === at ? null : at)}
            onRemove={() => {
              setEditing(null);
              onChange({ tasks: choices.tasks.filter((_, other) => other !== at) });
            }}
          />
        ))}
      </section>
      <section className="commands">
        <div className="field">
          <label htmlFor="new-finish">When a task is done</label>
          <select
            id="new-finish"
            value={choices.finish}
            onChange={(event) => onChange({ finish: event.target.value as Finish })}
          >
            {finishes.map((finish) => (
              <option key={finish.value} value={finish.value} disabled={!!finish.unavailable}>
                {finish.label}
                {finish.unavailable && ` (${finish.unavailable})`}
              </option>
            ))}
          </select>
        </div>
        <label className="tick">
          <input
            type="checkbox"
            checked={choices.trusted}
            onChange={(event) => onChange({ trusted: event.target.checked })}
          />
          <span>
            Trust this project: its tasks run without confirmations, and their commands can reach
            the internet
          </span>
        </label>
        <p>
          Creates <code>{inside(form.parent, form.name)}</code> with a first commit
          {form.github && ' and a private repository on GitHub'}
          {choices.tasks.length > 0 && ', then starts the first task'}.
        </p>
        <div className="actions">
          <button type="button" className="button light" disabled={busy} onClick={props.onCreate}>
            {busy ? 'Creating…' : 'Create project'}
          </button>
          <button
            type="button"
            className="button quiet layered"
            disabled={busy}
            onClick={props.onBack}
          >
            Back
          </button>
        </div>
      </section>
    </>
  );
}
