import { openNotesFolder, type NoteEntry } from '../api';
import { Markdown } from '../shared/Markdown';
import { dayName, today } from './dates';

/** What was typed over a note, and the text it was typed over. */
export interface Draft {
  seen: string;
  text: string;
}

interface Props {
  note: NoteEntry;
  /** The note as it is saved. */
  text: string;
  /** What is being changed, if it is. */
  draft: Draft | undefined;
  /** A note is being written. */
  writing: boolean;
  onDraft: (draft: Draft) => void;
  onSave: (draft: Draft) => void;
  onDiscard: () => void;
  onCopy: () => void;
  onWriteAgain: () => void;
  onError: (reason: string) => void;
}

/** The open note, to read or to change, with what can be done with it. */
export function NoteView(props: Props) {
  const { note, text, draft, writing, onDraft, onSave, onDiscard, onCopy } = props;
  const { onWriteAgain, onError } = props;
  return (
    <>
      <div className="actions">
        {draft ? (
          <>
            <button type="button" className="button light" onClick={() => onSave(draft)}>
              Save
            </button>
            <button type="button" className="button quiet layered" onClick={onDiscard}>
              Discard changes
            </button>
          </>
        ) : (
          <>
            <button type="button" className="button light" onClick={onCopy}>
              Copy
            </button>
            <button
              type="button"
              className="button neutral"
              onClick={() => onDraft({ seen: text, text })}
            >
              Edit
            </button>
            {note.date === today() && (
              <button
                type="button"
                className="button outline layered"
                disabled={writing}
                onClick={onWriteAgain}
              >
                Write again
              </button>
            )}
          </>
        )}
        <button
          type="button"
          className="button outline layered"
          onClick={() => void openNotesFolder().catch((reason) => onError(String(reason)))}
        >
          Open folder
        </button>
      </div>
      {draft ? (
        <textarea
          className="note-editor"
          aria-label={`The ${note.kind} note of ${dayName(note.date)}`}
          value={draft.text}
          autoFocus
          onChange={(event) => onDraft({ ...draft, text: event.target.value })}
        />
      ) : (
        <Markdown text={text} />
      )}
    </>
  );
}
