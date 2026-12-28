import type { ChatView } from '../api';

interface Props {
  view: ChatView;
  /** The question has been asked once. */
  sure: boolean;
  onSure: (sure: boolean) => void;
  onDelete: (id: number) => void;
}

/** What the chat is about, and deleting it, which is asked twice because it can't be undone. */
export function ChatHead({ view, sure, onSure, onDelete }: Props) {
  return (
    <>
      <div className="chat-title">
        <span className="hint">{view.project}</span>
        <h1>{view.title}</h1>
      </div>
      {sure ? (
        <>
          <button type="button" className="button light" onClick={() => onDelete(view.id)}>
            Delete for good
          </button>
          <button type="button" className="button quiet layered" onClick={() => onSure(false)}>
            Keep
          </button>
        </>
      ) : (
        !view.running && (
          <button type="button" className="button quiet layered" onClick={() => onSure(true)}>
            Delete
          </button>
        )
      )}
    </>
  );
}
