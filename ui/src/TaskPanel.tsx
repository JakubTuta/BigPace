import { Fragment, type ReactNode } from 'react';

import { Actions } from './Actions';
import { openIssue } from './api';
import type { ActionKind, Detail, Row } from './api';
import { Comments } from './Comments';
import { Icon } from './Icon';
import { TaskSetup } from './TaskSetup';

const stages = ['Setup', 'Plan', 'Tests', 'Implement', 'Review', 'Merge'];

/** Text from agents and tasks, shown as text. Backticks mark code. */
function Words({ text }: { text: string }) {
  return text
    .split(/`([^`\n]+)`/)
    .map((part, index) => (index % 2 ? <code key={index}>{part}</code> : part));
}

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

/** What was asked for, in the words it was asked in. */
function Task({ description, notes }: { description: string; notes: string[] }) {
  return (
    <>
      {description.trim() && (
        <section>
          <h2>Description</h2>
          <p>
            <Words text={description.trim()} />
          </p>
        </section>
      )}
      {notes.length > 0 && (
        <section>
          <h2>You also said</h2>
          {notes.map((note, index) => (
            <p key={index}>
              <Words text={note} />
            </p>
          ))}
        </section>
      )}
    </>
  );
}

interface BodyProps {
  detail: Detail;
  comments: ReactNode;
  /** The setup form, which has the "Done when" list in it. */
  setup: ReactNode;
}

function Body({ detail, comments, setup }: BodyProps) {
  return (
    <>
      <div className="reading">
          {detail.sections.map((section) => (
            <section key={section.title}>
              <h2>{section.title}</h2>
              {section.lines.map((line, index) => (
                <p key={index}>
                  <Words text={line} />
                </p>
              ))}
              {section.code !== null && (
                <pre className="output" tabIndex={0}>
                  {section.code}
                </pre>
              )}
            </section>
          ))}
        <Task description={detail.description} notes={detail.notes} />
        {setup || (
          <section>
            <h2>Done when</h2>
            {detail.done_when.map((item, index) => (
              <div key={index} className="criterion">
                <p>
                  <Words text={item.text} />
                </p>
                {item.met !== null && (
                  <p className="verdict">
                    <span className={item.met ? 'state-done' : 'verdict-unmet'}>
                      <Icon name={item.met ? 'done' : 'close'} size={16} />
                    </span>
                    <span>
                      <strong>{item.met ? 'Met' : 'Not met'}.</strong>{' '}
                      <Words text={item.evidence ?? ''} />
                    </span>
                  </p>
                )}
              </div>
            ))}
          </section>
        )}
      </div>
      {comments}
      {detail.settings.length > 0 && (
        <section>
          <h2>Task settings</h2>
          <dl className="task-settings">
            {detail.settings.map((fact) => (
              <Fragment key={fact.name}>
                <dt>{fact.name}</dt>
                <dd>{fact.value}</dd>
              </Fragment>
            ))}
          </dl>
        </section>
      )}
      {detail.timeline.length > 0 && (
        <section>
          <h2>Timeline</h2>
          <ul className="timeline">
            {detail.timeline.map((moment, index) => (
              <li key={detail.timeline.length - index} className={`tone-${moment.tone}`}>
                <span>{moment.when}</span>
                <span>{moment.text}</span>
              </li>
            ))}
          </ul>
        </section>
      )}
    </>
  );
}

interface Props {
  task: Row;
  /** Missing until it has been read, which takes a moment the first time. */
  detail: Detail | undefined;
  onDone: (message: string) => void;
  onForm: (mode: 'edit' | 'copy') => void;
  onFix: () => void;
  wanted: ActionKind | null;
  onTaken: () => void;
  /** Tasks being worked on now. */
  running: number;
}

export function TaskPanel(props: Props) {
  const { task, detail, onDone, onForm, onFix, wanted, onTaken, running } = props;
  return (
    <main className="panel">
      <div className="panel-head">
        <div className="panel-state">
          <span className={`panel-label state-${task.icon}`}>
            <Icon name={task.icon} />
            {task.label}
          </span>
          <span>{task.project}</span>
          {detail?.spot && <span>{detail.spot}</span>}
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
        </div>
        <h1>{task.title}</h1>
        {detail && <p className="panel-note">{detail.sentence}</p>}
        {detail?.cautions.map((caution) => (
          <p key={caution} className="caution-line">
            <Icon name="caution" size={16} />
            {caution}
          </p>
        ))}
      </div>
      {detail && (
        <>
          <Actions
            id={task.id}
            detail={detail}
            icon={task.icon}
            // the form's own button is the one to press
            quiet={detail.confirm_setup}
            onDone={onDone}
            onForm={onForm}
            onFix={onFix}
            wanted={wanted}
            onTaken={onTaken}
          />
          <Stages stage={detail.stage} icon={task.icon} />
          <Body
            detail={detail}
            comments={
              detail.comments && (
                <Comments id={task.id} asksTests={detail.asks_tests} onDone={onDone} />
              )
            }
            setup={
              detail.confirm_setup && (
                <TaskSetup
                  key={detail.seen}
                  id={task.id}
                  project={task.project}
                  seen={detail.seen}
                  running={running}
                  onDone={onDone}
                />
              )
            }
          />
        </>
      )}
    </main>
  );
}
