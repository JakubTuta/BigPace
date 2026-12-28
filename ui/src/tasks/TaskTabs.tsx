// The six tabs of the task page and what their boxes hold.
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';

import { readPicture, type Block, type Part, type PartId, type Round, type Tab, type TabId } from '../api';
import { Comments } from './Comments';
import { Icon, type IconName } from '../shared/Icon';
import { Picture } from '../shared/Picture';
import { Words } from './Words';

const roundIcons: Record<Round['result'], IconName> = {
  passed: 'done',
  failed: 'close',
  running: 'running',
  held: 'paused',
  stopped: 'stopped',
};

/** Events shown before "Show all". */
const MOMENTS = 5;

/** What a command printed: its own scrolling box, read from the end. */
function Log({ caption, text }: { caption: string; text: string }) {
  const box = useRef<HTMLPreElement>(null);
  // follows new lines for as long as the person is at the end
  const atEnd = useRef(true);
  const shown = useRef('');
  useLayoutEffect(() => {
    const log = box.current;
    // a hidden box has no height to scroll yet
    if (!log?.clientHeight || shown.current === text) return;
    shown.current = text;
    if (atEnd.current) log.scrollTop = log.scrollHeight;
  });
  return (
    <div className="log">
      <p className="hint">{caption}</p>
      <pre
        ref={box}
        className="code-box log-box"
        tabIndex={0}
        aria-label={caption}
        onScroll={(event) => {
          const log = event.currentTarget;
          atEnd.current = log.scrollHeight - log.scrollTop - log.clientHeight < 4;
        }}
      >
        {text}
      </pre>
    </div>
  );
}

/** The task's own text, cut after a few lines until asked for. */
function Description({ text }: { text: string }) {
  const box = useRef<HTMLParagraphElement>(null);
  const [all, setAll] = useState(false);
  const [long, setLong] = useState(false);
  useLayoutEffect(() => {
    const shown = box.current;
    if (shown?.clientHeight && !all) setLong(shown.scrollHeight > shown.clientHeight + 1);
  });
  return (
    <div>
      <p ref={box} className={all ? 'part-text' : 'part-text clamped'}>
        <Words text={text} />
      </p>
      {long && (
        <button type="button" className="text-button layered" onClick={() => setAll(!all)}>
          {all ? 'Show less' : 'Show all'}
        </button>
      )}
    </div>
  );
}

function Timeline({ moments }: { moments: Extract<Block, { kind: 'timeline' }>['moments'] }) {
  const [all, setAll] = useState(false);
  return (
    <div>
      <ul className="timeline">
        {(all ? moments : moments.slice(0, MOMENTS)).map((moment, index) => (
          <li key={moments.length - index} className={`tone-${moment.tone}`}>
            <span>{moment.when}</span>
            <span>{moment.text}</span>
          </li>
        ))}
      </ul>
      {moments.length > MOMENTS && (
        <button type="button" className="text-button layered" onClick={() => setAll(!all)}>
          {all ? 'Show less' : `Show all ${moments.length}`}
        </button>
      )}
    </div>
  );
}

/** A picture the reviewer took, once it has been read. */
function Proof({ task, name }: { task: number; name: string }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    // one that is gone leaves its place empty: the verdict's words still stand
    readPicture(task, name).then(setSrc, () => setSrc(null));
  }, [task, name]);
  return src && <Picture src={src} name={name} />;
}

interface CriteriaProps {
  task: number;
  criteria: Extract<Block, { kind: 'criteria' }>['criteria'];
}

function Criteria({ task, criteria }: CriteriaProps) {
  return (
    <ul className="criteria">
      {criteria.map((item, index) => (
        <li key={index}>
          {item.met !== null && (
            <span className={item.met ? 'state-done' : 'verdict-unmet'}>
              <Icon name={item.met ? 'done' : 'close'} size={18} />
            </span>
          )}
          <div>
            <p>
              <Words text={item.text} />
            </p>
            {item.met !== null && (
              <p className="verdict">
                <strong className={item.met ? 'state-done' : 'verdict-unmet'}>
                  {item.met ? 'Met' : 'Not met'}.
                </strong>{' '}
                <Words text={item.evidence ?? ''} />
              </p>
            )}
            {item.pictures.length > 0 && (
              <div className="pictures">
                {item.pictures.map((name) => (
                  <Proof key={name} task={task} name={name} />
                ))}
              </div>
            )}
          </div>
        </li>
      ))}
    </ul>
  );
}

/** What the comments box needs to send one to the agents. */
export interface Sending {
  id: number;
  asksTests: boolean;
  onDone: (message: string) => void;
}

interface ContentProps {
  block: Exclude<Block, { kind: 'comments' | 'setup' }>;
  task: number;
}

function Content({ block, task }: ContentProps) {
  switch (block.kind) {
    case 'text':
      return (
        <p className="part-text">
          <Words text={block.text} />
        </p>
      );
    case 'heading':
      return <h3>{block.text}</h3>;
    case 'steps':
      return (
        <ol className="steps">
          {block.steps.map((step, index) => (
            <li key={index}>
              <span>{index + 1}</span>
              <p>
                <Words text={step} />
              </p>
            </li>
          ))}
        </ol>
      );
    case 'code':
      return (
        <pre className="code-box" tabIndex={0}>
          {block.text}
        </pre>
      );
    case 'rounds':
      return (
        <ul className="rounds">
          {block.rounds.map((round) => (
            <li key={round.text} className={`round-${round.result}`}>
              <Icon name={roundIcons[round.result]} size={18} />
              {round.text}
            </li>
          ))}
        </ul>
      );
    case 'log':
      return <Log caption={block.caption} text={block.text} />;
    case 'findings':
      return (
        <ul className="findings">
          {block.findings.map((finding, index) => (
            <li key={index}>
              <span className="verdict-unmet">
                <Icon name="caution" size={18} />
              </span>
              <div>
                {finding.file && <code>{finding.file}</code>}
                <p>
                  <Words text={finding.text} />
                </p>
              </div>
            </li>
          ))}
        </ul>
      );
    case 'criteria':
      return <Criteria task={task} criteria={block.criteria} />;
    case 'description':
      return <Description text={block.text} />;
    case 'notes':
      return block.notes.map((note, index) => (
        <p key={index} className="part-text">
          <Words text={note} />
        </p>
      ));
    case 'facts':
      return (
        <dl className="task-settings">
          {block.facts.map((fact) => (
            <div key={fact.name}>
              <dt>{fact.name}</dt>
              <dd>{fact.value}</dd>
            </div>
          ))}
        </dl>
      );
    case 'timeline':
      return <Timeline moments={block.moments} />;
  }
}

interface BoxProps {
  part: Part;
  open: boolean;
  /** Changed while the person was looking at its tab. */
  fresh: boolean;
  onToggle: () => void;
  sending: Sending;
}

function Box({ part, open, fresh, onToggle, sending }: BoxProps) {
  // how many comments GitHub answered with, once it has
  const [comments, setComments] = useState<number | null>(null);
  const body = `part-${part.id}`;
  // a box for comments stays away until there is one to show
  const bare = part.id === 'comments' && !part.summary && !comments;
  return (
    <section className={fresh ? 'part fresh' : 'part'} data-part={part.id} hidden={bare}>
      <h2>
        <button
          type="button"
          className="part-head layered"
          aria-expanded={open}
          aria-controls={body}
          onClick={onToggle}
        >
          <Icon name={open ? 'chevron-down' : 'chevron-right'} size={18} />
          <span className="part-name">
            <span className="part-title">{part.title}</span>
            {part.summary && <span className="part-summary">{part.summary}</span>}
          </span>
          {fresh && <span className="new-pill">New</span>}
          {part.time && <span className="part-time">{part.time}</span>}
        </button>
      </h2>
      {/* kept when closed, so that what was ticked or scrolled stays so */}
      <div id={body} className="part-body" hidden={!open}>
        {part.blocks.map((block, index) =>
          block.kind === 'comments' ? (
            <Comments key={index} {...sending} onCount={setComments} />
          ) : block.kind === 'setup' ? null : (
            <Content key={index} block={block} task={sending.id} />
          ),
        )}
      </div>
    </section>
  );
}

/** What setup suggests, in the open: it is there to be read and changed. */
function Suggestion({ reason, fresh, slot }: { reason: string; fresh: boolean; slot: Slot }) {
  return (
    <section className={fresh ? 'setup-part fresh' : 'setup-part'} data-part="settings">
      <div className="setup-suggests">
        <h2>Setup suggests</h2>
        <p>
          <Words text={reason} />
        </p>
      </div>
      {/* the choices are put here by the form, whose button is in the card */}
      <div ref={slot} />
    </section>
  );
}

/** Told where the setup choices go. */
type Slot = (element: HTMLDivElement | null) => void;

interface Props {
  tabs: Tab[];
  selected: TabId;
  onSelect: (tab: TabId) => void;
  /** The boxes the person opened or closed themselves. */
  opened: Partial<Record<PartId, boolean>>;
  onToggle: (part: PartId, open: boolean) => void;
  /** Whether a box holds something the person has not seen. */
  isFresh: (tab: TabId, part: Part) => boolean;
  sending: Sending;
  setupSlot: Slot;
}

export function TaskTabs(props: Props) {
  const { tabs, selected, onSelect, opened, onToggle, isFresh, sending, setupSlot } = props;

  const arrows = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    const next = (index + step + tabs.length) % tabs.length;
    onSelect(tabs[next].id);
    (event.currentTarget.parentElement?.children[next] as HTMLElement | undefined)?.focus();
  };

  return (
    <div className="tabbed">
      <div className="tabs">
        <div role="tablist" aria-label="About the task">
          {tabs.map((tab, index) => (
            <button
              key={tab.id}
              type="button"
              role="tab"
              id={`tab-${tab.id}`}
              aria-controls={`panel-${tab.id}`}
              aria-selected={tab.id === selected}
              tabIndex={tab.id === selected ? 0 : -1}
              className={tab.parts.length ? undefined : 'empty'}
              onClick={() => onSelect(tab.id)}
              onKeyDown={(event) => arrows(event, index)}
            >
              {tab.title}
              {tab.parts.some((part) => isFresh(tab.id, part)) && (
                <>
                  <span className="sr-only">, </span>
                  <span className="new-pill">New</span>
                </>
              )}
            </button>
          ))}
        </div>
      </div>
      {tabs.map((tab): ReactNode => (
        <div
          key={tab.id}
          role="tabpanel"
          id={`panel-${tab.id}`}
          aria-labelledby={`tab-${tab.id}`}
          className="tab-panel"
          hidden={tab.id !== selected}
        >
          {tab.empty && (
            <div className="tab-empty">
              <strong>{tab.empty.title}</strong>
              {tab.empty.text && <p>{tab.empty.text}</p>}
            </div>
          )}
          {tab.parts.map((part) => {
            const [first] = part.blocks;
            if (first?.kind === 'setup') {
              return (
                <Suggestion
                  key={part.id}
                  reason={first.reason}
                  fresh={isFresh(tab.id, part)}
                  slot={setupSlot}
                />
              );
            }
            // what was set up is there to be read: none of it is closed away
            if (part.id === 'settings') {
              return (
                <section
                  key={part.id}
                  className={isFresh(tab.id, part) ? 'part fresh' : 'part'}
                  data-part={part.id}
                >
                  <div className="part-body whole">
                    {part.blocks.map((block, index) =>
                      block.kind === 'comments' || block.kind === 'setup' ? null : (
                        <Content key={index} block={block} task={sending.id} />
                      ),
                    )}
                  </div>
                </section>
              );
            }
            const open = opened[part.id] ?? true;
            return (
              <Box
                key={part.id}
                part={part}
                open={open}
                fresh={isFresh(tab.id, part)}
                onToggle={() => onToggle(part.id, !open)}
                sending={sending}
              />
            );
          })}
        </div>
      ))}
    </div>
  );
}
