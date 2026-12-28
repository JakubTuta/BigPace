import type { FormEvent } from 'react';

import type { ChatModel, Effort, NewProjectForm } from '../../api';
import { effortNames, modelNames } from '../../shared/models';
import { inside } from './inside';

interface Props {
  form: NewProjectForm;
  /** The projects a starting point can be taken from. */
  projects: string[];
  disabled: boolean;
  onChange: (part: Partial<NewProjectForm>) => void;
  /** Chooses the folder the project goes in. */
  onChoose: () => void;
  onNext: () => void;
  onCancel: () => void;
}

/** Step 1: what it should be, and where. */
export function Idea({ form, projects, disabled, onChange, onChoose, onNext, onCancel }: Props) {
  const submit = (event: FormEvent) => {
    event.preventDefault();
    onNext();
  };
  return (
    <form className="fields-column" onSubmit={submit}>
      <div className="field">
        <label htmlFor="new-idea">What should it be?</label>
        <textarea
          id="new-idea"
          rows={5}
          maxLength={10000}
          value={form.idea}
          onChange={(event) => onChange({ idea: event.target.value })}
        />
      </div>
      <div className="field">
        <label htmlFor="new-name">Name</label>
        <input
          id="new-name"
          spellCheck={false}
          autoComplete="off"
          maxLength={60}
          value={form.name}
          onChange={(event) => onChange({ name: event.target.value })}
        />
        <div className="goes-in">
          <p className="hint">
            Goes in <code>{inside(form.parent, form.name || '…')}</code>
          </p>
          <button type="button" className="button quiet layered" onClick={onChoose}>
            Change
          </button>
        </div>
      </div>
      <div className="field">
        <label htmlFor="new-like">Start from</label>
        <select
          id="new-like"
          value={form.like ?? ''}
          onChange={(event) => onChange({ like: event.target.value || null })}
        >
          <option value="">Your starting point (from Settings)</option>
          {projects.map((name) => (
            <option key={name} value={name}>
              The same as {name}
            </option>
          ))}
        </select>
      </div>
      <label className="tick">
        <input
          type="checkbox"
          checked={form.github}
          onChange={(event) => onChange({ github: event.target.checked })}
        />
        <span>Also make a private repository on GitHub</span>
      </label>
      <div className="actions">
        <button
          type="submit"
          className="button light"
          disabled={disabled || !form.idea.trim() || !form.name.trim()}
        >
          Next
        </button>
        <select
          aria-label="Model"
          value={form.model}
          onChange={(event) => onChange({ model: event.target.value as ChatModel })}
        >
          {Object.entries(modelNames).map(([value, name]) => (
            <option key={value} value={value}>
              {name}
            </option>
          ))}
        </select>
        <select
          aria-label="Effort"
          value={form.effort}
          onChange={(event) => onChange({ effort: event.target.value as Effort })}
        >
          {Object.entries(effortNames).map(([value, name]) => (
            <option key={value} value={value}>
              {name} effort
            </option>
          ))}
        </select>
        <button
          type="button"
          className="button quiet layered"
          disabled={disabled}
          onClick={onCancel}
        >
          Cancel
        </button>
      </div>
    </form>
  );
}
