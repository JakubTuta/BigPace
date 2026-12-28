// The task page: what needs doing in a card on top, and everything else in six tabs.
import { useEffect, useLayoutEffect, useRef, useState } from 'react';

import { Actions } from './Actions';
import { openIssue, seeTab } from '../api';
import type { ActionKind, Card, Detail, Link, Part, PartId, Row, Tab, TabId } from '../api';
import { Icon } from '../shared/Icon';
import { TaskSetup } from './setup/TaskSetup';
import { TaskTabs } from './TaskTabs';
import { Words } from './Words';

const stages = ['Setup', 'Plan', 'Tests', 'Implement', 'Review', 'Merge'];

/** New content in the open tab counts as seen after this long with the window in front. */
const SEEN_AFTER = 5000;

function Stages({ stage, icon }: { stage: Detail['stage']; icon: Row['icon'] }) {
  const { finished, current } = stage;
  const said =
    current !== null
      ? `Stage ${current + 1} of ${stages.length}: ${stages[current]}`
      : `${finished} of ${stages.length} stages finished`;
  return (
    <ol className="stages" aria-label={said}>
      {stages.map((name, index) => {
        const now = index === current;
        const kind = now ? `current state-${icon}` : index < finished ? 'finished' : '';
        return (
          <li key={name} className={kind} aria-current={now ? 'step' : undefined}>
            <span className="stage-bar" />
            {name}
          </li>
        );
      })}
    </ol>
  );
}

/** What the card shows for the state. The answer box is with the buttons. */
function Piece({ piece, onLink }: { piece: Card; onLink: (link: Link) => void }) {
  switch (piece.kind) {
    case 'agent':
      return (
        <ul className="agent-lines">
          {piece.lines.slice(-3).map((line, index) => (
            <li key={index}>{line.replaceAll('`', '')}</li>
          ))}
        </ul>
      );
    case 'text':
      return (
        <div className="card-part">
          <h3>{piece.heading}</h3>
          <p>
            <Words text={piece.text} />
          </p>
        </div>
      );
    case 'question':
      return (
        <p className="card-question">
          <Words text={piece.text} />
        </p>
      );
    case 'files':
      return (
        <div className="card-part">
          <h3>{piece.heading}</h3>
          <pre className="code-box" tabIndex={0}>
            {piece.files.join('\n')}
          </pre>
        </div>
      );
    case 'command':
      return (
        <div className="card-part">
          <h3>{piece.heading}</h3>
          <pre className="code-box command" tabIndex={0}>
            {piece.command}
          </pre>
        </div>
      );
    case 'links':
      return (
        <div className="card-links">
          {piece.links.map((link) => (
            <button key={link.title} type="button" onClick={() => onLink(link)}>
              <span>
                <strong>{link.title}</strong> <span>{link.note.replaceAll('`', '')}</span>
              </span>
              <Icon name="chevron-down" />
            </button>
          ))}
        </div>
      );
  }
}

/** When the newest thing in a tab that hasn't been seen came in; 0 when there is nothing. */
const newest = (tab: Tab) =>
  Math.max(0, ...tab.parts.filter((part) => part.new).map((part) => part.changed));

/** Which tab is open, and what in the tabs the person has yet to see. */
function useTabs(id: number, detail: Detail | undefined, current: boolean) {
  const [selected, setSelected] = useState<TabId | null>(null);
  // what has been looked at here, ahead of the next reading of the task
  const [seen, setSeen] = useState<Partial<Record<TabId, number>>>({});
  const found = detail?.tabs.find((tab) => tab.id === selected);
  const latest = found ? newest(found) : 0;
  const unseen = !!selected && latest > (seen[selected] ?? 0);

  const look = (tab: TabId) => {
    const there = detail?.tabs.find((other) => other.id === tab);
    if (there) setSeen((now) => ({ ...now, [tab]: newest(there) }));
    // if this can't be saved, the tab says "New" again next time, which is no harm
    void seeTab(id, tab).catch(() => {});
  };
  const select = (tab: TabId) => {
    setSelected(tab);
    look(tab);
  };

  // opening a task opens one tab, which counts as looking at it; after that only the person
  // changes the tab
  const opensOn = detail?.opens_on;
  useEffect(() => {
    // a remembered reading may open on a tab the task has since moved past
    if (current && opensOn && selected === null) select(opensOn);
  }, [current, opensOn]);

  useEffect(() => {
    if (!unseen || !selected) return;
    let timer: number | undefined;
    const stop = () => window.clearTimeout(timer);
    const start = () => {
      stop();
      timer = window.setTimeout(() => look(selected), SEEN_AFTER);
    };
    if (document.hasFocus()) start();
    window.addEventListener('focus', start);
    window.addEventListener('blur', stop);
    return () => {
      stop();
      window.removeEventListener('focus', start);
      window.removeEventListener('blur', stop);
    };
  }, [selected, latest, unseen]);

  const isFresh = (tab: TabId, part: Part) => part.new && part.changed > (seen[tab] ?? 0);
  return { selected: selected ?? opensOn ?? 'task', select, isFresh };
}

interface Props {
  task: Row;
  /** Missing until it has been read, which takes a moment the first time. */
  detail: Detail | undefined;
  /** Whether that was read since the task was opened. */
  current: boolean;
  onDone: (message: string) => void;
  onForm: (mode: 'edit' | 'copy') => void;
  onFix: () => void;
  wanted: ActionKind | null;
  onTaken: () => void;
  /** Tasks being worked on now. */
  running: number;
}

export function TaskPanel(props: Props) {
  const { task, detail, current, onDone, onForm, onFix, wanted, onTaken, running } = props;
  const scroller = useRef<HTMLDivElement>(null);
  const card = useRef<HTMLElement>(null);
  const { selected, select, isFresh } = useTabs(task.id, detail, current);
  const [opened, setOpened] = useState<Partial<Record<PartId, boolean>>>({});
  /** The box a link in the card asked for. */
  const [wantedPart, setWantedPart] = useState<PartId | null>(null);
  /** Shown once the card's main button is out of sight: what that button says, if it has one. */
  const [bar, setBar] = useState<{ button: string | null } | null>(null);
  const [setupSlot, setSetupSlot] = useState<HTMLDivElement | null>(null);

  const mainButton = () =>
    [...(card.current?.querySelectorAll<HTMLButtonElement>('[data-main]') ?? [])].find(
      (button) => button.offsetParent,
    );

  const place = () => {
    const panel = scroller.current;
    const main = mainButton();
    const marker = main ?? card.current;
    if (!panel || !marker) return;
    const gone = marker.getBoundingClientRect().bottom < panel.getBoundingClientRect().top + 8;
    const button = task.icon === 'needs' ? (main?.textContent ?? null) : null;
    setBar((now) => {
      if (!gone) return null;
      return now && now.button === button ? now : { button };
    });
  };
  useLayoutEffect(place);

  useLayoutEffect(() => {
    if (!wantedPart) return;
    setWantedPart(null);
    const box = scroller.current?.querySelector(`[data-part="${wantedPart}"]`);
    box?.scrollIntoView({ block: 'start' });
    box?.querySelector<HTMLButtonElement>('.part-head')?.focus({ preventScroll: true });
  }, [wantedPart]);

  const follow = (link: Link) => {
    select(link.tab);
    setOpened((now) => ({ ...now, [link.part]: true }));
    setWantedPart(link.part);
  };

  const top = () => {
    if (scroller.current) scroller.current.scrollTop = 0;
  };

  const fromBar = () => {
    const field = card.current?.querySelector<HTMLTextAreaElement>('textarea');
    if (field?.offsetParent) {
      top();
      field.focus();
      return;
    }
    // a button that asks or checks something first has to be seen doing it
    if (detail?.confirm_setup || detail?.actions[0]?.ask) top();
    mainButton()?.click();
  };

  const label = detail?.label ?? task.label;
  const needs = task.icon === 'needs';

  return (
    <main className="panel task">
      <div className="task-scroll" ref={scroller} onScroll={place}>
        <header className="task-head">
          <div className="task-info">
            <span>{task.project}</span>
            {detail?.issue != null && (
              <button
                type="button"
                className="issue-link layered"
                title="Open on GitHub"
                onClick={() => void openIssue(task.project, detail.issue!).catch(() => {})}
              >
                Issue #{detail.issue}
              </button>
            )}
            {detail?.cautions.map((caution) => (
              <span key={caution} className="caution-line">
                <Icon name="caution" size={16} />
                {caution}
              </span>
            ))}
          </div>
          <h1>{task.title}</h1>
        </header>
        <section ref={card} className={needs ? 'task-card needs' : 'task-card'}>
          <div>
            <div className="card-head">
              <h2 role="status" className={`state-${task.icon}`}>
                <Icon name={task.icon} size={24} />
                {label}
              </h2>
              {detail && <span>{detail.since}</span>}
            </div>
            {detail?.sentence && <p className="card-sentence">{detail.sentence}</p>}
          </div>
          {detail && (
            <Actions
              id={task.id}
              detail={detail}
              icon={task.icon}
              content={detail.card.map((piece, index) => (
                <Piece key={index} piece={piece} onLink={follow} />
              ))}
              row={
                detail.confirm_setup
                  ? (buttons) => (
                      <TaskSetup
                        key={detail.seen}
                        id={task.id}
                        seen={detail.seen}
                        running={running}
                        others={buttons}
                        slot={setupSlot}
                        onShow={() => select('setup')}
                        onDone={onDone}
                      />
                    )
                  : undefined
              }
              onDone={onDone}
              onActed={(kind) => {
                // the person asked for setup, so showing it to them is no surprise
                if (kind === 'set_up' || kind === 'change_setup') select('setup');
              }}
              onForm={onForm}
              onFix={onFix}
              wanted={wanted}
              onTaken={onTaken}
            />
          )}
        </section>
        {detail && (
          <>
            <Stages stage={detail.stage} icon={task.icon} />
            <TaskTabs
              tabs={detail.tabs}
              selected={selected}
              onSelect={select}
              opened={opened}
              onToggle={(part, open) => setOpened((now) => ({ ...now, [part]: open }))}
              isFresh={isFresh}
              sending={{ id: task.id, asksTests: detail.asks_tests, onDone }}
              setupSlot={setSetupSlot}
             
            />
          </>
        )}
      </div>
      {bar && (
        <div className="task-bar">
          <span className={`state-${task.icon}`}>
            <Icon name={task.icon} />
          </span>
          <div>
            <strong>{label}</strong>
            <span>{task.title}</span>
          </div>
          <button type="button" className="icon-button layered" aria-label="Back to top" onClick={top}>
            <Icon name="chevron-up" />
          </button>
          {bar.button && (
            <button type="button" className="button attention" onClick={fromBar}>
              {bar.button}
            </button>
          )}
        </div>
      )}
    </main>
  );
}
