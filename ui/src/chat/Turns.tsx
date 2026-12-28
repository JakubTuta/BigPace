import { useEffect, useRef } from 'react';

import { stopChat, type ChatView } from '../api';
import type { Proposed } from '../newTask/draft';
import { ErrorLine } from '../shared/ErrorLine';
import { Icon } from '../shared/Icon';
import { Reply } from './Reply';

interface Props {
  /** Null for a new chat, and while one is being read. */
  view: ChatView | null;
  busy: boolean;
  onMake: (work: Promise<string>) => void;
  onToast: (message: string) => void;
  onOpenTask: (id: number) => void;
  onEdit: (proposed: Proposed) => void;
}

/** What has been said, and what the agent is doing while it answers. */
export function Turns({ view, busy, onMake, onToast, onOpenTask, onEdit }: Props) {
  const scroll = useRef<HTMLDivElement>(null);
  const running = !!view?.running;

  // to the start of a new answer, and otherwise to the end
  const turns = view?.turns.length ?? 0;
  useEffect(() => {
    const list = scroll.current;
    if (!list) return;
    const reply = list.lastElementChild;
    if (reply instanceof HTMLElement && reply.classList.contains('reply')) {
      list.scrollTop = reply.offsetTop - list.offsetTop;
    } else {
      list.scrollTop = list.scrollHeight;
    }
  }, [view?.id, turns, running]);

  return (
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
            key={index}
            view={view}
            turn={index}
            reply={turn}
            busy={busy}
            onMake={onMake}
            onToast={onToast}
            onOpenTask={onOpenTask}
            onEdit={onEdit}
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
  );
}
