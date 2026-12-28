// Chats about a project: an agent reads its code, runs commands and looks things up. Nothing is
// changed. Work goes into the tasks it proposes, which you start.
import { useEffect, useState } from 'react';

import { deleteChat, sendMessage, type Overview } from '../api';
import type { Proposed } from '../newTask/draft';
import { ErrorLine } from '../shared/ErrorLine';
import { ChatBox, type Choice } from './ChatBox';
import { ChatHead } from './ChatHead';
import { ChatList } from './ChatList';
import { Turns } from './Turns';
import { useChats } from './useChats';

interface Props {
  /** Stays mounted when hidden, so that what is typed is kept. */
  shown: boolean;
  overview: Overview | null;
  onToast: (message: string) => void;
  /** A task was made here. */
  onStarted: () => void;
  onOpenTask: (id: number) => void;
  onEdit: (proposed: Proposed) => void;
}

export function Chat(props: Props) {
  const { shown, overview, onToast } = props;
  // the chat that is open; null for a new one, undefined until one is picked
  const [picked, setPicked] = useState<number | null>();
  const [filter, setFilter] = useState<string | null>(null);
  const [typed, setTyped] = useState<Record<string, string>>({});
  // chosen here and not yet said with a message, per chat
  const [chosen, setChosen] = useState<Record<string, Choice>>({});
  const [into, setInto] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // the chat that is asked about before it is deleted
  const [sure, setSure] = useState<number | null>(null);

  const open = picked ?? null;
  const { rows, view, error: unread, reload } = useChats(shown, open, onToast);
  const projects = overview?.projects.map((p) => p.name) ?? [];
  const listed = (rows ?? []).filter((row) => filter === null || row.project === filter);

  // the page opens on the chat last spoken in
  useEffect(() => {
    if (picked === undefined && rows) setPicked(rows[0]?.id ?? null);
  }, [picked, rows]);

  const key = open === null ? 'new' : String(open);
  const text = typed[key] ?? '';
  // a new chat starts with what the last one was told
  const last = open === null ? rows?.[0] : view;
  const choice: Choice = chosen[key] ?? {
    model: last?.model ?? 'opus',
    effort: last?.effort ?? 'medium',
  };
  const project = open !== null ? view?.project : (filter ?? (into || projects[0]));
  const running = !!view?.running;

  const send = () => {
    if (!text.trim() || busy || running || !project) return;
    setBusy(true);
    setError(null);
    sendMessage({ chat: open, project, text, ...choice })
      .then(
        (id) => {
          setTyped(({ [key]: _, ...others }) => others);
          setChosen(({ [key]: _, ...others }) => others);
          setPicked(id);
          reload();
        },
        (reason) => setError(String(reason)),
      )
      .finally(() => setBusy(false));
  };
  const make = (work: Promise<string>) => {
    setBusy(true);
    setError(null);
    work
      .then(
        (message) => {
          onToast(message);
          props.onStarted();
        },
        (reason) => setError(String(reason)),
      )
      .finally(() => {
        setBusy(false);
        reload();
      });
  };
  const forget = (id: number) =>
    deleteChat(id).then(
      () => {
        // the list still has it until it is read again
        setPicked(rows?.find((row) => row.id !== id)?.id ?? null);
        reload();
      },
      (reason) => setError(String(reason)),
    );
  const show = (id: number | null) => {
    setPicked(id);
    setError(null);
    setSure(null);
  };

  if (!shown) return null;
  return (
    <div className="body">
      <ChatList
        rows={listed}
        projects={projects}
        filter={filter}
        onFilter={setFilter}
        open={open}
        onOpen={show}
      />
      <main className="panel chat">
        <div className="chat-head">
          {open === null ? (
            <h1>New chat</h1>
          ) : (
            view && (
              <ChatHead
                view={view}
                sure={sure === view.id}
                onSure={(asked) => setSure(asked ? view.id : null)}
                onDelete={(id) => void forget(id)}
              />
            )
          )}
        </div>
        <Turns
          view={view}
          busy={busy}
          onMake={make}
          onToast={onToast}
          onOpenTask={props.onOpenTask}
          onEdit={props.onEdit}
        />
        <ErrorLine error={error ?? unread} />
        <ChatBox
          text={text}
          onText={(written) => setTyped({ ...typed, [key]: written })}
          choice={choice}
          onChoice={(next) => setChosen({ ...chosen, [key]: next })}
          project={project}
          projects={open === null ? projects : null}
          fixed={filter !== null}
          onProject={setInto}
          waiting={busy || running}
          onSend={send}
        />
      </main>
    </div>
  );
}
