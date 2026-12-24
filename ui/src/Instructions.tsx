import { useState, type FormEvent } from 'react';

import { ErrorLine } from './ErrorLine';

interface Props {
  id: string;
  label: string;
  /** What is kept now. */
  kept: string;
  onSave: (text: string) => Promise<void>;
}

/** What you tell agents yourself, saved when you say so. */
export function Instructions({ id, label, kept, onSave }: Props) {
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
        maxLength={10000}
        placeholder="- Keep functions small&#10;- Ask before adding a dependency"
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
