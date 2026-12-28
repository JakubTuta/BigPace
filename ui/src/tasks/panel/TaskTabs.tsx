// The six tabs of the task page and what their boxes hold.
import { useState, type KeyboardEvent, type ReactNode } from 'react';

import type { Part, PartId, Tab, TabId } from '../../api';
import { Icon } from '../../shared/Icon';
import { Content } from './Blocks';
import { Comments } from './Comments';
import { Words } from './Words';

/** What the comments box needs to send one to the agents. */
export interface Sending {
  id: number;
  asksTests: boolean;
  onDone: (message: string) => void;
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
