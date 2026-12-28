import type { ChatView, Proposal } from '../api';

interface Props {
  proposal: Proposal;
  number: number;
  /** The task made of it, if there is one. */
  made: ChatView['made'][number] | undefined;
  busy: boolean;
  onStart: () => void;
  onEdit: () => void;
  onCopy: () => void;
  onOpen: (id: number) => void;
}

/** A task the agent proposes, with what can be done with it. */
export function ProposalCard(props: Props) {
  const { proposal, number, made, busy, onStart, onEdit, onCopy, onOpen } = props;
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
