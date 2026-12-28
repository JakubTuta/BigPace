import {
  handOffNew,
  startProposal,
  startProposals,
  type ChatView,
  type Proposal,
  type Turn,
} from '../api';
import type { Proposed } from '../newTask/draft';
import { copyHandoff } from '../shared/handoff';
import { Icon } from '../shared/Icon';
import { Markdown } from '../shared/Markdown';
import { ProposalCard } from './ProposalCard';

interface Props {
  view: ChatView;
  turn: number;
  reply: Extract<Turn, { who: 'agent' }>;
  busy: boolean;
  /** Runs work that makes tasks, and says what it answers with. */
  onMake: (work: Promise<string>) => void;
  onToast: (message: string) => void;
  onOpenTask: (id: number) => void;
  onEdit: (proposed: Proposed) => void;
}

/** What the agent said, with the tasks it proposes. */
export function Reply(props: Props) {
  const { view, turn, reply, busy, onMake, onToast, onOpenTask, onEdit } = props;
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
        <ProposalCard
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
