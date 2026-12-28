// The task page: what needs doing in a card on top, and everything else in six tabs.
import { useLayoutEffect, useRef, useState } from 'react';

import { openIssue } from '../../api';
import type { ActionKind, Detail, Link, PartId, Row } from '../../api';
import { Icon } from '../../shared/Icon';
import { TaskSetup } from '../setup/TaskSetup';
import { Actions } from './Actions';
import { CardPiece } from './CardPiece';
import { Stages } from './Stages';
import { TaskTabs } from './TaskTabs';
import { useTabs } from './useTabs';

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
                <CardPiece key={index} piece={piece} onLink={follow} />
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
