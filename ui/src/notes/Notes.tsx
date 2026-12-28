import { listen } from '@tauri-apps/api/event';
import { useCallback, useEffect, useState } from 'react';

import { listNotes, readNote, saveNote, writeNote, type NoteEntry, type NoteKind } from '../api';
import { ErrorLine } from '../shared/ErrorLine';
import { keyOf } from './dates';
import { NoteList } from './NoteList';
import { NoteView, type Draft } from './NoteView';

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
      <NoteList
        notes={notes ?? []}
        openKey={openKey}
        unsaved={drafts}
        writing={writing}
        onWrite={(kind) => void write(kind, false)}
        onOpen={show}
      />
      <main className="panel">
        <ErrorLine error={error} />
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
          <NoteView
            note={open}
            text={text}
            draft={draft}
            writing={writing !== null}
            onDraft={(changed) => setDrafts((now) => ({ ...now, [openKey]: changed }))}
            onSave={(changed) => void save(open, changed)}
            onDiscard={() => {
              setError(null);
              dropDraft(openKey);
            }}
            onCopy={() => void copy(text)}
            onWriteAgain={() => setAsking(openKey)}
            onError={setError}
          />
        )}
      </main>
    </div>
  );
}
