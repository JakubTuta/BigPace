import { useRef, useState } from 'react';

import { ErrorLine } from '../../shared/ErrorLine';

/** "Remove project", and the question that takes its place. */
export function RemoveProject({ name, onRemove }: { name: string; onRemove: () => Promise<void> }) {
  const [asked, setAsked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // cancelling puts the keyboard back on the button that asked
  const back = useRef(false);
  const cancel = () => {
    back.current = true;
    setAsked(false);
    setError(null);
  };
  const remove = () => {
    setBusy(true);
    setError(null);
    onRemove().catch((reason) => {
      setError(String(reason));
      setBusy(false);
    });
  };
  return (
    <section className="commands">
      {asked ? (
        <div className="question" onKeyDown={(event) => event.key === 'Escape' && cancel()}>
          <p>
            Remove {name} from Big Pace? Its finished tasks go from the list. The folder and its
            branches stay.
          </p>
          <div className="actions">
            <button type="button" className="button light" disabled={busy} onClick={remove}>
              Remove project
            </button>
            <button type="button" className="button quiet layered" autoFocus onClick={cancel}>
              Cancel
            </button>
          </div>
        </div>
      ) : (
        <div className="actions">
          <button
            type="button"
            className="button quiet layered"
            ref={(button) => {
              if (!button || !back.current) return;
              back.current = false;
              button.focus();
            }}
            onClick={() => setAsked(true)}
          >
            Remove project
          </button>
        </div>
      )}
      <ErrorLine error={error} />
    </section>
  );
}
