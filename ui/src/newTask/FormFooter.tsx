interface Props {
  editing: boolean;
  /** Filled in from somewhere, so there is nothing to add another of. */
  seeded: boolean;
  /** The task starts as soon as it is made. */
  starts: boolean;
  sending: boolean;
  /** What was just done without closing the form. */
  added: string | null;
  error: string | null;
  onCopy: () => void;
  onAnother: () => void;
}

/** What will happen, and the buttons of the form. */
export function FormFooter(props: Props) {
  const { editing, seeded, starts, sending, added, error, onCopy, onAnother } = props;
  return (
    <footer>
      <div className="summary">
        {!editing && (
          <p>
            {starts
              ? 'Trusted project: it runs by itself.'
              : 'Nothing runs until you set it up.'}
          </p>
        )}
        {added && (
          <p role="status" className="added">
            {added}
          </p>
        )}
        {error && (
          <p role="alert" className="field-error">
            {error}
          </p>
        )}
      </div>
      {!editing && (
        <button
          type="button"
          className="button quiet layered copy-out"
          disabled={sending}
          onClick={onCopy}
        >
          Copy for Claude Code
        </button>
      )}
      {!seeded && (
        <button
          type="button"
          className="button quiet layered"
          disabled={sending}
          onClick={onAnother}
        >
          {starts ? 'Start and add another' : 'Create and add another'}
        </button>
      )}
      <button type="submit" className="button light" disabled={sending}>
        {editing ? 'Save' : starts ? 'Create and start' : 'Create'}
      </button>
    </footer>
  );
}
