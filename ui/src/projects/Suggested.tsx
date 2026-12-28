// A project's page: ways to stop a mistake that happened again, to add or to dismiss.
import { useState } from 'react';

import { acceptSuggestion, dismissSuggestion, type Project, type Suggestion } from '../api';
import { ErrorLine } from '../shared/ErrorLine';

interface Props {
  project: Project;
  /** One was answered; what to tell the person, if anything. */
  onAnswered: (said: string | null) => Promise<void>;
}

export function Suggested({ project, onAnswered }: Props) {
  if (!project.suggestions.length) return null;
  return (
    <section className="commands">
      <div>
        <h2>Suggested</h2>
        <p>These mistakes happened again, although the notes warned of them.</p>
      </div>
      {project.suggestions.map((suggestion) => (
        <One
          key={suggestion.id}
          project={project}
          suggestion={suggestion}
          onAnswered={onAnswered}
        />
      ))}
    </section>
  );
}

function One({ project, suggestion, onAnswered }: Props & { suggestion: Suggestion }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const check = suggestion.kind === 'check';
  // a trusted project's task is worked on the moment it exists, and the button says so
  const add = !check ? 'Add rule' : project.trusted ? 'Add and start' : 'Add as a task';

  const answer = (action: Promise<string | null>) => {
    setBusy(true);
    setError(null);
    action.then(onAnswered).catch((reason) => {
      setError(String(reason));
      setBusy(false);
    });
  };

  return (
    <article className="suggestion">
      <div className="suggestion-head">
        <h3>{suggestion.title}</h3>
        <span>{check ? 'Check' : 'Rule'}</span>
      </div>
      <p>Again: {suggestion.mistake}</p>
      <p className="suggestion-text">{suggestion.text}</p>
      <ErrorLine error={error} />
      <div className="actions">
        <button
          type="button"
          className="button light"
          disabled={busy}
          onClick={() => answer(acceptSuggestion(project.name, suggestion.id))}
        >
          {add}
        </button>
        <button
          type="button"
          className="button quiet layered"
          disabled={busy}
          onClick={() => answer(dismissSuggestion(project.name, suggestion.id).then(() => null))}
        >
          Dismiss
        </button>
      </div>
    </article>
  );
}
