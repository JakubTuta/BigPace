// Chats about a project: an agent reads its code, runs commands and looks things up. Nothing is
// changed. Work goes into the tasks it proposes, which you start.
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent,
} from 'react';

import {
  deleteChat,
  handOffNew,
  readChat,
  readChats,
  sendMessage,
  startProposal,
  startProposals,
  stopChat,
  type ChatModel,
  type ChatRow,
  type ChatView,
  type Effort,
  type Overview,
  type Proposal,
  type Turn,
} from './api';
import { effortNames } from './effort';
import { ErrorLine } from './ErrorLine';
import { copyHandoff } from './handoff';
import { Icon } from './Icon';
import { Markdown } from './Markdown';

/** How often the page reads again: while an answer is being written, and otherwise. */
const WRITING_MS = 1500;
const IDLE_MS = 5000;

export const modelNames: Record<ChatModel, string> = {
  opus: 'Opus',
  sonnet: 'Sonnet',
  haiku: 'Haiku',
  fable: 'Fable',
};

/** A proposed task, to be changed in New task before it is made. */
export interface Proposed {
  chat: number;
  turn: number;
  index: number;
  project: string;
  title: string;
  description: string;
  done_when: string[];
}

interface Props {
  shown: boolean;
  overview: Overview | null;
  onToast: (message: string) => void;
  /** A task was made here. */
  onStarted: () => void;
  onOpenTask: (id: number) => void;
  onEdit: (proposed: Proposed) => void;
}

interface Choice {
  model: ChatModel;
  effort: Effort;
}

/** The chats and the open one, read again while the page is looked at or an answer is due. */
function useChats(shown: boolean, open: number | null, onToast: (message: string) => void) {
  const [rows, setRows] = useState<ChatRow[] | null>(null);
  const [view, setView] = useState<ChatView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [asked, setAsked] = useState(0);
  // those that were being answered at the last look, to say when one is
  const waiting = useRef(new Set<number>());
  const writing = !!rows?.some((row) => row.running) || !!view?.running;
  const looking = useRef({ shown, open });
  looking.current = { shown, open };

  useEffect(() => {
    if (!shown && !writing) return;
    let timer: number;
    let stopped = false;
    const read = async () => {
      try {
        const [next, chat] = await Promise.all([
          readChats(),
          open === null ? null : readChat(open),
        ]);
        if (stopped) return;
        for (const row of next) {
          const away = !looking.current.shown || looking.current.open !== row.id;
          if (!row.running && waiting.current.has(row.id) && away) {
            onToast(`The chat about ${row.project} has an answer`);
          }
        }
        waiting.current = new Set(next.filter((row) => row.running).map((row) => row.id));
        setRows(next);
        setView(chat);
        setError(null);
      } catch (reason) {
        if (stopped) return;
        setError(String(reason));
      }
      timer = window.setTimeout(read, writing ? WRITING_MS : IDLE_MS);
    };
    void read();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
    // onToast is made anew with each render, and reading doesn't depend on it
  }, [shown, open, writing, asked]);

  const reload = useCallback(() => setAsked((times) => times + 1), []);
  return { rows, view: view?.id === open ? view : null, error, reload };
}

interface CardProps {
  proposal: Proposal;
  number: number;
  made: ChatView['made'][number] | undefined;
  busy: boolean;
  onStart: () => void;
  onEdit: () => void;
  onCopy: () => void;
  onOpen: (id: number) => void;
}

function Card({ proposal, number, made, busy, onStart, onEdit, onCopy, onOpen }: CardProps) {
  return (
    <article className="proposal">
      <div className="proposal-head">
        <span className="hint">{number}</span>
        <h3>{proposal.title}</h3>
      </div>
      <p>{proposal.description}</p>
      <h4>Done when</h4>
      <ul>
        {proposal.done_when.map((item, index) => (
          <li key={index}>{item}</li>
        ))}
      </ul>
      {made ? (
        <div className="actions">
          <span className="hint">
            T-{made.id} · {made.label}
          </span>
          <button type="button" className="button quiet layered" onClick={() => onOpen(made.id)}>
            Open
          </button>
        </div>
      ) : (
        <div className="actions">
          <button
            type="button"
            className="button outline layered"
            disabled={busy}
            onClick={onStart}
          >
            Start
          </button>
          <button type="button" className="button quiet layered" disabled={busy} onClick={onEdit}>
            Edit
          </button>
          <button type="button" className="button quiet layered" onClick={onCopy}>
            Copy for Claude Code
          </button>
        </div>
      )}
    </article>
  );
}

interface ReplyProps extends Omit<Props, 'shown' | 'overview' | 'onStarted'> {
  view: ChatView;
  turn: number;
  reply: Extract<Turn, { who: 'agent' }>;
  busy: boolean;
  onMake: (work: Promise<string>) => void;
}

function Reply({ view, turn, reply, busy, onMake, onToast, onOpenTask, onEdit }: ReplyProps) {
  const made = (proposal: Proposal) => view.made.find((task) => task.id === proposal.task);
  const left = reply.tasks.filter((proposal) => !made(proposal)).length;
  // a proposed task, for Claude Code: nothing is saved
  const handOver = ({ title, description, done_when }: Proposal) =>
    handOffNew({
      project: view.project,
      title,
      description,
      done_when,
      issue: null,
      note: '',
      copy_of: null,
      from_branch: '',
    })
      .then(copyHandoff)
      .then(onToast, (reason) => onToast(String(reason)));
  const copy = () =>
    navigator.clipboard.writeText(reply.answer).then(
      () => onToast('Answer copied'),
      () => onToast("Couldn't copy the answer"),
    );
  return (
    <div className="reply">
      <Markdown text={reply.answer} />
      {reply.unreached.map((why) => (
        <p key={why} className="caution-line">
          <Icon name="caution" size={16} />
          Answered without it: {why}
        </p>
      ))}
      {reply.looked_up.length > 0 && (
        <p className="hint">Looked up: {reply.looked_up.join(', ')}.</p>
      )}
      {reply.tasks.map((proposal, index) => (
        <Card
          key={index}
          proposal={proposal}
          number={index + 1}
          made={made(proposal)}
          busy={busy}
          onOpen={onOpenTask}
          onStart={() =>
            onMake(startProposal(view.id, turn, index).then((task) => `Started "${task.title}"`))
          }
          onCopy={() => void handOver(proposal)}
          onEdit={() =>
            onEdit({
              chat: view.id,
              turn,
              index,
              project: view.project,
              ...proposal,
            })
          }
        />
      ))}
      <div className="actions">
        {left > 1 && (
          <button
            type="button"
            className="button light"
            disabled={busy}
            onClick={() =>
              onMake(
                startProposals(view.id, turn).then((count) => `Started ${count} tasks, in order`),
              )
            }
          >
            Start all in order
          </button>
        )}
        <button type="button" className="button quiet layered" onClick={() => void copy()}>
          Copy
        </button>
      </div>
    </div>
  );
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
  // deleting can't be undone, so it is asked twice
  const [sure, setSure] = useState<number | null>(null);
  const scroll = useRef<HTMLDivElement>(null);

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

  // to the start of a new answer, and otherwise to the end
  const turns = view?.turns.length ?? 0;
  useEffect(() => {
    const list = scroll.current;
    if (!list || !shown) return;
    const reply = list.lastElementChild;
    if (reply instanceof HTMLElement && reply.classList.contains('reply')) {
      list.scrollTop = reply.offsetTop - list.offsetTop;
    } else {
      list.scrollTop = list.scrollHeight;
    }
  }, [shown, view?.id, turns, running]);

  const send = (event?: FormEvent) => {
    event?.preventDefault();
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
  const keys = (event: KeyboardEvent) => {
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      send();
    }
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
      <div className="list-column">
        <div role="group" aria-label="Filter by project" className="chips">
          {[null, ...projects].map((name) => (
            <button
              key={name ?? ''}
              type="button"
              className="chip layered"
              aria-pressed={name === filter}
              onClick={() => setFilter(name)}
            >
              {name ?? 'All'}
            </button>
          ))}
        </div>
        <button type="button" className="button neutral new-chat" onClick={() => show(null)}>
          <Icon name="plus" />
          New chat
        </button>
        <div className="task-list">
          <section className="group">
            {listed.map((row) => (
              <button
                key={row.id}
                type="button"
                className="row layered"
                aria-current={row.id === open || undefined}
                onClick={() => show(row.id)}
              >
                <span className="row-text">
                  <span className="row-title">{row.title}</span>
                  <span className="row-meta">
                    {row.project}
                    {row.running
                      ? ' · answering'
                      : row.tasks > 0 && ` · ${row.tasks} ${row.tasks === 1 ? 'task' : 'tasks'}`}
                  </span>
                </span>
                <span className="row-time">{row.time}</span>
              </button>
            ))}
          </section>
        </div>
      </div>
      <main className="panel chat">
        <div className="chat-head">
          {open === null ? (
            <h1>New chat</h1>
          ) : (
            view && (
              <>
                <div className="chat-title">
                  <span className="hint">{view.project}</span>
                  <h1>{view.title}</h1>
                </div>
                {sure === view.id ? (
                  <>
                    <button
                      type="button"
                      className="button light"
                      onClick={() => void forget(view.id)}
                    >
                      Delete for good
                    </button>
                    <button
                      type="button"
                      className="button quiet layered"
                      onClick={() => setSure(null)}
                    >
                      Keep
                    </button>
                  </>
                ) : (
                  !running && (
                    <button
                      type="button"
                      className="button quiet layered"
                      onClick={() => setSure(view.id)}
                    >
                      Delete
                    </button>
                  )
                )}
              </>
            )
          )}
        </div>
        <div className="chat-scroll" ref={scroll}>
          {view?.turns.map((turn, index) => {
            if (turn.who === 'you') {
              return (
                <p key={index} className="said">
                  {turn.text}
                </p>
              );
            }
            if (turn.who === 'failed') {
              return <ErrorLine key={index} error={`No answer: ${turn.why}`} />;
            }
            return (
              <Reply
                {...props}
                key={index}
                view={view}
                turn={index}
                reply={turn}
                busy={busy}
                onMake={make}
              />
            );
          })}
          {view && !running && view.turns.at(-1)?.who === 'you' && (
            <ErrorLine error="No answer: Big Pace was closed while it was being written. Send a message to try again." />
          )}
          {view && running && (
            <p role="status" className="working">
              <span className="state-running">
                <Icon name="running" size={16} />
              </span>
              <span className="working-text">{view.doing ?? 'Getting ready'}</span>
              <button
                type="button"
                className="button quiet layered"
                onClick={() => void stopChat(view.id)}
              >
                Stop
              </button>
            </p>
          )}
        </div>
        <ErrorLine error={error ?? unread} />
        <form className="chat-box" onSubmit={send}>
          <textarea
            aria-label="Your message"
            rows={2}
            maxLength={20000}
            placeholder="Ask about the code, or say what you want built"
            value={text}
            onChange={(event) => setTyped({ ...typed, [key]: event.target.value })}
            onKeyDown={keys}
          />
          <div className="chat-choices">
            <p className="hint">It changes nothing: work goes into tasks.</p>
            {open === null && (
              <select
                aria-label="Project"
                value={project ?? ''}
                disabled={filter !== null}
                onChange={(event) => setInto(event.target.value)}
              >
                {projects.map((name) => (
                  <option key={name}>{name}</option>
                ))}
              </select>
            )}
            <select
              aria-label="Model"
              value={choice.model}
              onChange={(event) =>
                setChosen({
                  ...chosen,
                  [key]: { ...choice, model: event.target.value as ChatModel },
                })
              }
            >
              {Object.entries(modelNames).map(([value, name]) => (
                <option key={value} value={value}>
                  {name}
                </option>
              ))}
            </select>
            <select
              aria-label="Effort"
              value={choice.effort}
              onChange={(event) =>
                setChosen({
                  ...chosen,
                  [key]: { ...choice, effort: event.target.value as Effort },
                })
              }
            >
              {Object.entries(effortNames).map(([value, name]) => (
                <option key={value} value={value}>
                  {name} effort
                </option>
              ))}
            </select>
            <button
              type="submit"
              className="button outline layered"
              disabled={!text.trim() || busy || running || !project}
            >
              Send
            </button>
          </div>
        </form>
      </main>
    </div>
  );
}
