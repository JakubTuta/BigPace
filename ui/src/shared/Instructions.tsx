import { useState, type FormEvent } from 'react';

import { ErrorLine } from './ErrorLine';

interface Props {
  id: string;
  label: string;
  /** What is kept now. */
  kept: string;
  onSave: (text: string) => Promise<void>;
  /** For other text the app keeps: what an empty box says, and how long it may be. */
  placeholder?: string;
  longest?: number;
}

/** What you tell agents yourself, saved when you say so. */
export function Instructions({
  id,
  label,
  kept,
  onSave,
  placeholder = '- Keep functions small\n- Ask before adding a dependency',
  longest = 10000,
}: Props) {
  // null until you type: what is remembered from a task meanwhile then shows
  const [draft, setDraft] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const save = (event: FormEvent) => {
    event.preventDefault();
    if (draft === null) return;
    setError(null);
    onSave(draft).then(
      () => setDraft(null),
      (reason) => setError(String(reason)),
    );
  };
  return (
    <form className="field instructions" onSubmit={save}>
      <label htmlFor={id}>{label}</label>
      <textarea
        id={id}
        rows={8}
        maxLength={longest}
        placeholder={placeholder}
        value={draft ?? kept}
        onChange={(event) => setDraft(event.target.value)}
      />
      <div className="actions">
        <button
          type="submit"
          className="button outline layered"
          disabled={draft === null || draft.trim() === kept}
        >
          Save
        </button>
      </div>
      <ErrorLine error={error} />
    </form>
  );
}
