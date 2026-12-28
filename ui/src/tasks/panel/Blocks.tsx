// What the boxes in the task page's tabs hold, one component for each kind of block.
import { useEffect, useLayoutEffect, useRef, useState } from 'react';

import { readPicture, type Block, type Round } from '../../api';
import { Icon, type IconName } from '../../shared/Icon';
import { Picture } from '../../shared/Picture';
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

function Verdicts({ task, criteria }: CriteriaProps) {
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

interface ContentProps {
  block: Exclude<Block, { kind: 'comments' | 'setup' }>;
  task: number;
}

/** One block of a box. */
export function Content({ block, task }: ContentProps) {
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
      return <Verdicts task={task} criteria={block.criteria} />;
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
