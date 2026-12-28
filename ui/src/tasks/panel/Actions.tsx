import { useEffect, useRef, useState, type ReactNode } from 'react';

import { act, handOff, type Action, type Detail, type TaskIcon } from '../../api';
import { ErrorLine } from '../../shared/ErrorLine';
import { copyHandoff } from '../../shared/handoff';
import { AnswerBox } from './AnswerBox';
import { AskForm } from './AskForm';

/** What is typed with these can be kept for the project's later tasks. */
const lessons: Action['kind'][] = ['request_changes', 'answer', 'retry'];

interface Props {
  id: number;
  detail: Detail;
  icon: TaskIcon;
  /** What the card shows for this state, above the buttons. */
  content: ReactNode;
  /** Puts the buttons in a row of its own making, with a more important one before them. */
  row?: (buttons: ReactNode) => ReactNode;
  onDone: (message: string) => void;
  /** Told what a button has done. */
  onActed: (kind: Action['kind']) => void;
  /** Opens the form on the task. */
  onForm: (mode: 'edit' | 'copy') => void;
  /** Shows what is wrong with the setup. */
  onFix: () => void;
  /** A button chosen somewhere else, in the row's menu. */
  wanted: Action['kind'] | null;
  onTaken: () => void;
}

/** Something being asked or typed, with the state of the task it is about. */
interface Asked {
  action: Action;
  seen: string;
}

/** The card's content and buttons, or the question that takes their place. */
export function Actions(props: Props) {
  const { id, detail, icon, content, row, onDone, onActed, onForm, onFix, wanted, onTaken } = props;
  // the question keeps the state it was asked about, so a late answer can't hit another one
  const [asked, setAsked] = useState<Asked | null>(null);
  const [text, setText] = useState('');
  const [tests, setTests] = useState(false);
  const [remember, setRemember] = useState(false);
  const [rememberAnswer, setRememberAnswer] = useState(false);
  // the agent's question has its box open all along; what is typed stays if the task moves on
  const [answer, setAnswer] = useState<(Asked & { text: string }) | null>(null);
  const [unanswered, setUnanswered] = useState(false);
  const [sending, setSending] = useState(false);
  const [actedOn, setActedOn] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const answerBox = useRef<HTMLTextAreaElement>(null);

  // until the task is seen to move, its old buttons can't be pressed again
  const busy = sending || actedOn === detail.seen;

  const offered = detail.actions.find((a) => a.kind === 'answer');
  const answering: Asked | null = answer?.text
    ? answer
    : offered
      ? { action: offered, seen: detail.seen }
      : null;

  const close = () => {
    setAsked(null);
    setText('');
    setTests(false);
    setRemember(false);
    setError(null);
  };

  // cancelling puts the keyboard back on the button that asked, once
  const back = useRef<Action['kind'] | null>(null);
  const cancel = () => {
    back.current = asked?.action.kind ?? null;
    close();
  };

  const send = async ({ action, seen }: Asked, words: string, keep = false) => {
    setSending(true);
    setError(null);
    try {
      const message =
        action.kind === 'hand_off'
          ? await copyHandoff(await handOff(id, seen))
          : await act(id, {
              kind: action.kind,
              text: words,
              tests: action.kind === 'request_changes' && tests,
              remember: keep && lessons.includes(action.kind),
              seen,
            });
      // these may leave the task in the state it is in, so its buttons must work again
      const stays = [
        'open_pr',
        'move_up',
        'move_down',
        'continue_queue',
        'open_in_editor',
        'hand_off',
      ];
      if (!stays.includes(action.kind)) setActedOn(seen);
      if (action.kind === 'answer') {
        setAnswer(null);
        setRememberAnswer(false);
      }
      close();
      onActed(action.kind);
      onDone(message);
    } catch (reason) {
      setError(String(reason));
      // having been told that the task moved on, pressing again is meant
      setAnswer((now) => now && { ...now, seen: detail.seen });
    }
    setSending(false);
  };

  const sendAnswer = () => {
    if (!answering || busy) return;
    const words = answer?.text ?? '';
    if (!words.trim()) {
      setUnanswered(true);
      answerBox.current?.focus();
      return;
    }
    void send(answering, words, rememberAnswer);
  };

  const press = (action: Action) => {
    if (busy) return;
    if (action.kind === 'edit') return onForm('edit');
    if (action.kind === 'duplicate') return onForm('copy');
    if (action.kind === 'how_to_fix') return onFix();
    if (action.kind === 'answer') return answerBox.current?.focus();
    if (!action.ask) return void send({ action, seen: detail.seen }, '');
    setError(null);
    setAsked({ action, seen: detail.seen });
  };

  useEffect(() => {
    if (!wanted) return;
    onTaken();
    const action = detail.actions.find((a) => a.kind === wanted);
    if (action) press(action);
  }, [wanted]);

  const ask = asked?.action.ask;
  const main = icon === 'needs' ? 'attention' : 'neutral';
  const others = detail.actions.filter((action) => action.kind !== 'answer');
  // one button stands out: never a second one, and never one that only ends the task
  const ends = (kind: Action['kind']) =>
    kind === 'stop' || kind === 'take_over' || kind === 'hand_off';
  const loud = (action: Action, index: number) =>
    index === 0 && !row && !answering && !detail.confirm_setup && !ends(action.kind);
  const buttons = (
    <>
      {answering && (
        <button
          type="button"
          className={`button ${main}`}
          data-main
          disabled={busy}
          onClick={sendAnswer}
        >
          {answering.action.ask?.confirm}
        </button>
      )}
      {others.map((action, index) => (
        <button
          key={action.kind}
          type="button"
          className={loud(action, index) ? `button ${main}` : 'button quiet layered'}
          data-main={loud(action, index) ? true : undefined}
          disabled={busy}
          ref={(button) => {
            if (!button || asked || back.current !== action.kind) return;
            back.current = null;
            button.focus();
          }}
          onClick={() => press(action)}
        >
          {action.label}
        </button>
      ))}
    </>
  );
  return (
    <>
      {asked && ask && (
        <AskForm
          ask={ask}
          text={text}
          onText={setText}
          tests={
            asked.action.kind === 'request_changes' && detail.asks_tests
              ? { on: tests, onChange: setTests }
              : null
          }
          remember={
            lessons.includes(asked.action.kind) ? { on: remember, onChange: setRemember } : null
          }
          busy={busy}
          onConfirm={() => void send(asked, text, remember)}
          onCancel={cancel}
          error={error}
        />
      )}
      {/* kept while a question takes its place, so that nothing chosen in it is lost */}
      <div className="card-body" hidden={!!(asked && ask)}>
        {content}
        {answering && (
          <AnswerBox
            question={answering.action.ask?.question}
            box={answerBox}
            text={answer?.text ?? ''}
            unanswered={unanswered}
            onText={(written) => {
              setUnanswered(false);
              setAnswer({ ...answering, text: written });
            }}
            remember={rememberAnswer}
            onRemember={setRememberAnswer}
          />
        )}
        {row ? (
          row(buttons)
        ) : (
          (answering || others.length > 0) && <div className="actions">{buttons}</div>
        )}
        <ErrorLine error={error} />
      </div>
    </>
  );
}
