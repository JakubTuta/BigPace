import type { NoteEntry, NoteKind } from '../api';
import { moveFocus } from '../shared/moveFocus';
import { dayName, keyOf, kinds, label } from './dates';
import type { Draft } from './NoteView';

interface Props {
  notes: NoteEntry[];
  openKey: string | undefined;
  /** The notes with changes that are not saved, by key. */
  unsaved: Record<string, Draft>;
  /** The kind being written now. */
  writing: NoteKind | null;
  onWrite: (kind: NoteKind) => void;
  onOpen: (key: string) => void;
}

/** The buttons that write a note, and the notes there are. */
export function NoteList({ notes, openKey, unsaved, writing, onWrite, onOpen }: Props) {
  return (
    <div className="list-column">
      <div className="note-buttons" role="group" aria-label="Write a note now">
        {kinds.map((kind) => (
          <button
            key={kind.value}
            type="button"
            className="button neutral"
            disabled={writing !== null}
            onClick={() => onWrite(kind.value)}
          >
            {kind.label}
          </button>
        ))}
      </div>
      <p role="status" className="hint">
        {writing ? `Writing the ${writing} note…` : 'A note covers everything up to now.'}
      </p>
      <div className="task-list project-list" onKeyDown={moveFocus}>
        {notes.map((note) => (
          <button
            key={keyOf(note)}
            type="button"
            className="row layered"
            aria-current={openKey === keyOf(note) ? 'true' : undefined}
            onClick={() => onOpen(keyOf(note))}
          >
            <span className="row-text">
              <span className="row-title">{dayName(note.date)}</span>
              <span className="row-meta">
                {label(note.kind)}
                {unsaved[keyOf(note)] && ' · not saved'}
              </span>
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}
