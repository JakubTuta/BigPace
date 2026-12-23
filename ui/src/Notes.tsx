import { listen } from '@tauri-apps/api/event';
import { useCallback, useEffect, useState, type ReactNode } from 'react';

import {
  listNotes,
  openNotesFolder,
  readNote,
  saveNote,
  writeNote,
  type NoteEntry,
  type NoteKind,
} from './api';
import { moveFocus } from './TaskList';

const kinds: { value: NoteKind; label: string }[] = [
  { value: 'daily', label: 'Daily' },
  { value: 'weekly', label: 'Weekly' },
  { value: 'monthly', label: 'Monthly' },
];

const label = (kind: NoteKind) => kinds.find((one) => one.value === kind)?.label ?? kind;
const keyOf = (note: NoteEntry) => `${note.date}-${note.kind}`;

/** `2026-12-23` as it is read in a list. */
function dayName(date: string) {
  const [year, month, day] = date.split('-').map(Number);
  return new Date(year, month - 1, day).toLocaleDateString('en-GB', {
    weekday: 'short',
    day: 'numeric',
    month: 'short',
  });
}

/** Today, the way notes are named. */
function today() {
  const now = new Date();
  const two = (value: number) => String(value).padStart(2, '0');
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}

/** The headings, lists and paragraphs of a note. Anything else is shown as it is written. */
function Markdown({ text }: { text: string }) {
  const blocks: ReactNode[] = [];
  let items: string[] = [];
  const endList = () => {
    if (items.length === 0) return;
    blocks.push(
      <ul key={blocks.length}>
        {items.map((item, index) => (
          <li key={index}>{item}</li>
        ))}
      </ul>,
    );
    items = [];
  };
  for (const line of text.split(/\r?\n/)) {
    const item = /^\s*[-*] (.*)$/.exec(line);
    if (item) {
      items.push(item[1]);
      continue;
    }
    endList();
    const heading = /^(#{1,6}) (.*)$/.exec(line);
    if (heading) {
      const Tag = heading[1].length === 1 ? 'h1' : 'h2';
      blocks.push(<Tag key={blocks.length}>{heading[2]}</Tag>);
    } else if (line.trim()) {
      blocks.push(<p key={blocks.length}>{line}</p>);
    }
  }
  endList();
  return <article className="note">{blocks}</article>;
}

/** What was typed over a note, and the text it was typed over. */
interface Draft {
  seen: string;
  text: string;
}

interface Props {
  /** Stays mounted when hidden, so that an unsaved change is kept. */
  shown: boolean;
  onToast: (message: string) => void;
}

export function Notes({ shown, onToast }: Props) {
  const [notes, setNotes] = useState<NoteEntry[] | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  // the open note's text, and which note it is of
  const [read, setRead] = useState<{ key: string; text: string } | null>(null);
  const [drafts, setDrafts] = useState<Record<string, Draft>>({});
  const [writing, setWriting] = useState<NoteKind | null>(null);
  // the note that is asked about before it is written again
  const [asking, setAsking] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // counts up when the files may have changed
  const [version, setVersion] = useState(0);

  const reload = useCallback(() => setVersion((times) => times + 1), []);

  useEffect(() => {
    const written = listen('note-written', reload);
    window.addEventListener('focus', reload);
    return () => {
      window.removeEventListener('focus', reload);
      void written.then((unlisten) => unlisten());
    };
  }, [reload]);

  useEffect(() => {
    if (!shown) return;
    listNotes().then(setNotes, (reason) => setError(String(reason)));
  }, [shown, version]);

  const open = notes?.find((note) => keyOf(note) === picked) ?? notes?.[0];
  const openKey = open && keyOf(open);
  const openKind = open?.kind;
  const openDate = open?.date;
  useEffect(() => {
    if (!shown || !openKind || !openDate) return;
    let stale = false;
    const key = keyOf({ kind: openKind, date: openDate });
    readNote(openKind, openDate).then(
      (text) => !stale && setRead({ key, text }),
      (reason) => !stale && setError(String(reason)),
    );
    return () => {
      stale = true;
    };
  }, [shown, openKind, openDate, version]);

  if (!shown) return null;

  const text = read && read.key === openKey ? read.text : null;
  const draft = openKey ? drafts[openKey] : undefined;

  const dropDraft = (key: string) =>
    setDrafts((now) => Object.fromEntries(Object.entries(now).filter(([other]) => other !== key)));

  const show = (key: string) => {
    setError(null);
    setAsking(null);
    setPicked(key);
  };

  const write = async (kind: NoteKind, replace: boolean) => {
    setError(null);
    setAsking(null);
    setWriting(kind);
    try {
      const written = await writeNote(kind, replace);
      const date = 'wrote' in written ? written.wrote : written.exists;
      const key = keyOf({ kind, date });
      setPicked(key);
      if ('wrote' in written) {
        dropDraft(key);
        onToast(`Wrote the ${kind} note`);
      } else {
        setAsking(key);
      }
      reload();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setWriting(null);
    }
  };

  const save = async (note: NoteEntry, changed: Draft) => {
    setError(null);
    try {
      await saveNote(note.kind, note.date, changed.seen, changed.text);
      setRead({ key: keyOf(note), text: changed.text });
      dropDraft(keyOf(note));
      onToast('Saved');
    } catch (reason) {
      setError(String(reason));
    }
  };

  const copy = (content: string) =>
    navigator.clipboard.writeText(content).then(
      () => onToast('Copied'),
      () => setError('Could not copy. Select the text and copy it yourself.'),
    );

  return (
    <div className="body">
      <div className="list-column">
        <div className="note-buttons" role="group" aria-label="Write a note now">
          {kinds.map((kind) => (
            <button
              key={kind.value}
              type="button"
              className="button neutral"
              disabled={writing !== null}
              onClick={() => void write(kind.value, false)}
            >
              {kind.label}
            </button>
          ))}
        </div>
        <p role="status" className="hint">
          {writing ? `Writing the ${writing} note…` : 'A note covers everything up to now.'}
        </p>
        <div className="task-list project-list" onKeyDown={moveFocus}>
          {notes?.map((note) => (
            <button
              key={keyOf(note)}
              type="button"
              className="row layered"
              aria-current={openKey === keyOf(note) ? 'true' : undefined}
              onClick={() => show(keyOf(note))}
            >
              <span className="row-text">
                <span className="row-title">{dayName(note.date)}</span>
                <span className="row-meta">
                  {label(note.kind)}
                  {drafts[keyOf(note)] && ' · not saved'}
                </span>
              </span>
            </button>
          ))}
        </div>
      </div>
      <main className="panel">
        {error && (
          <p role="alert" className="action-error">
            {error}
          </p>
        )}
        {!open && notes && <p className="panel-note">No notes yet. Write one with a button.</p>}
        {open && asking === openKey && (
          <div className="question" role="group" aria-label="Write the note again">
            <p>
              Write this {open.kind} note again? What's in it now, your changes included, is
              replaced.
            </p>
            <div className="actions">
              <button
                type="button"
                className="button light"
                disabled={writing !== null}
                onClick={() => void write(open.kind, true)}
              >
                Write again
              </button>
              <button
                type="button"
                className="button quiet layered"
                onClick={() => setAsking(null)}
              >
                Keep it
              </button>
            </div>
          </div>
        )}
        {open && openKey && text !== null && (
          <>
            <div className="actions">
              {draft ? (
                <>
                  <button
                    type="button"
                    className="button light"
                    onClick={() => void save(open, draft)}
                  >
                    Save
                  </button>
                  <button
                    type="button"
                    className="button quiet layered"
                    onClick={() => {
                      setError(null);
                      dropDraft(openKey);
                    }}
                  >
                    Discard changes
                  </button>
                </>
              ) : (
                <>
                  <button type="button" className="button light" onClick={() => void copy(text)}>
                    Copy
                  </button>
                  <button
                    type="button"
                    className="button neutral"
                    onClick={() =>
                      setDrafts((now) => ({ ...now, [openKey]: { seen: text, text } }))
                    }
                  >
                    Edit
                  </button>
                  {open.date === today() && (
                    <button
                      type="button"
                      className="button outline layered"
                      disabled={writing !== null}
                      onClick={() => setAsking(openKey)}
                    >
                      Write again
                    </button>
                  )}
                </>
              )}
              <button
                type="button"
                className="button outline layered"
                onClick={() =>
                  void openNotesFolder().catch((reason) => setError(String(reason)))
                }
              >
                Open folder
              </button>
            </div>
            {draft ? (
              <textarea
                className="note-editor"
                aria-label={`The ${open.kind} note of ${dayName(open.date)}`}
                value={draft.text}
                autoFocus
                onChange={(event) =>
                  setDrafts((now) => ({
                    ...now,
                    [openKey]: { ...draft, text: event.target.value },
                  }))
                }
              />
            ) : (
              <Markdown text={text} />
            )}
          </>
        )}
      </main>
    </div>
  );
}
