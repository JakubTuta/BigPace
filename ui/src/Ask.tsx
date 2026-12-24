// Questions about a project: an agent reads the code of the base branch and answers. Nothing is
// changed, and no task is made unless you make one of the question.
import { useEffect, useState, type FormEvent, type KeyboardEvent } from 'react';

import { askQuestion, deleteQuestion, readQuestions, type Asked, type Project } from './api';
import { ErrorLine } from './ErrorLine';
import { Icon } from './Icon';
import { Markdown } from './Markdown';

/** This many earlier questions are listed before "Show older". */
const SHOWN = 5;

/**
 * The asking itself. Held above the project's page, so that it goes on while something else is
 * looked at.
 */
export function useAsking(onDone: (message: string) => void) {
  // the project whose question is being answered: one at a time
  const [asking, setAsking] = useState<string | null>(null);
  const [typed, setTyped] = useState<Record<string, string>>({});
  const [failed, setFailed] = useState<Record<string, string>>({});
  // the last answer of each project, to open it and to read the list again
  const [arrived, setArrived] = useState<Record<string, number>>({});

  const type = (project: string, question: string) =>
    setTyped((now) => ({ ...now, [project]: question }));

  const ask = (project: string) => {
    const question = (typed[project] ?? '').trim();
    if (!question || asking !== null) return;
    setAsking(project);
    setFailed(({ [project]: _, ...others }) => others);
    askQuestion(project, question)
      .then(
        (answered) => {
          setArrived((now) => ({ ...now, [project]: answered.id }));
          // the next one may have been typed meanwhile
          setTyped((now) =>
            (now[project] ?? '').trim() === question ? { ...now, [project]: '' } : now,
          );
          onDone(`The answer about ${project} is there`);
        },
        (reason) => {
          setFailed((now) => ({ ...now, [project]: String(reason) }));
          onDone(`Couldn't answer the question about ${project}`);
        },
      )
      .finally(() => setAsking(null));
  };
  return { asking, typed, failed, arrived, type, ask };
}

interface AnswerProps {
  asked: Asked;
  onMakeTask: () => void;
  onDelete: () => void;
  onDone: (message: string) => void;
}

function Answer({ asked, onMakeTask, onDelete, onDone }: AnswerProps) {
  // deleting can't be undone, so it is asked twice
  const [sure, setSure] = useState(false);
  const copy = () =>
    navigator.clipboard.writeText(asked.answer).then(
      () => onDone('Answer copied'),
      () => onDone("Couldn't copy the answer"),
    );
  return (
    <div className="answered">
      <Markdown text={asked.answer} />
      {asked.unreached.map((why) => (
        <p key={why} className="caution-line">
          <Icon name="caution" size={16} />
          Answered without it: {why}
        </p>
      ))}
      <p className="hint">
        Read at commit <code>{asked.commit.slice(0, 7)}</code>.
        {asked.files.length > 0 && ` Rests on ${asked.files.join(', ')}.`}
        {asked.looked_up.length > 0 && ` Looked up: ${asked.looked_up.join(', ')}.`}
      </p>
      <div className="actions">
        <button type="button" className="button neutral" onClick={() => void copy()}>
          Copy
        </button>
        <button type="button" className="button neutral" onClick={onMakeTask}>
          Make a task
        </button>
        {sure ? (
          <>
            <button type="button" className="button light" onClick={onDelete}>
              Delete for good
            </button>
            <button type="button" className="button quiet layered" onClick={() => setSure(false)}>
              Keep
            </button>
          </>
        ) : (
          <button type="button" className="button quiet layered" onClick={() => setSure(true)}>
            Delete
          </button>
        )}
      </div>
    </div>
  );
}

interface Props {
  project: Project;
  asking: ReturnType<typeof useAsking>;
  /** Opens New task with this project chosen and the question as its description. */
  onMakeTask: (project: string, question: string) => void;
  onDone: (message: string) => void;
}

export function Ask({ project, asking, onMakeTask, onDone }: Props) {
  const { name } = project;
  const [earlier, setEarlier] = useState<Asked[]>([]);
  const [open, setOpen] = useState<number | null>(null);
  const [all, setAll] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const arrived = asking.arrived[name];
  const running = asking.asking === name;
  const question = asking.typed[name] ?? '';

  const reload = () =>
    readQuestions(name).then(setEarlier, (reason) => setError(String(reason)));
  useEffect(() => {
    void reload();
    if (arrived !== undefined) setOpen(arrived);
  }, [name, arrived]);

  const submit = (event?: FormEvent) => {
    event?.preventDefault();
    asking.ask(name);
  };
  const keys = (event: KeyboardEvent) => {
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      submit();
    }
  };
  const forget = (id: number) =>
    deleteQuestion(id).then(reload, (reason) => setError(String(reason)));
  const listed = all ? earlier : earlier.slice(0, SHOWN);

  return (
    <section className="commands ask">
      <div>
        <h2>Ask about this project</h2>
        <p>An agent reads the code and answers. Nothing is changed.</p>
      </div>
      <form className="command-line" onSubmit={submit}>
        <textarea
          aria-label={`Your question about ${name}`}
          rows={2}
          maxLength={4000}
          placeholder="Where is the login token checked?"
          value={question}
          onChange={(event) => asking.type(name, event.target.value)}
          onKeyDown={keys}
        />
        <button
          type="submit"
          className="button outline layered"
          disabled={!question.trim() || asking.asking !== null || project.missing}
          title={
            asking.asking !== null && !running ? 'Another question is being answered' : undefined
          }
        >
          Ask
        </button>
      </form>
      {running && (
        <p role="status">
          Reading the project. This takes a few minutes; you can do other things meanwhile.
        </p>
      )}
      <ErrorLine error={asking.failed[name] ?? error} />
      {listed.length > 0 && (
        <ul className="earlier">
          {listed.map((asked) => (
            <li key={asked.id}>
              <button
                type="button"
                className="earlier-question layered"
                aria-expanded={open === asked.id}
                onClick={() => setOpen(open === asked.id ? null : asked.id)}
              >
                <Icon name={open === asked.id ? 'chevron-down' : 'chevron-right'} size={16} />
                <span className="earlier-text">{asked.question}</span>
                <span className="row-time">{asked.when}</span>
              </button>
              {open === asked.id && (
                <Answer
                  asked={asked}
                  onDone={onDone}
                  onMakeTask={() => onMakeTask(name, asked.question)}
                  onDelete={() => void forget(asked.id)}
                />
              )}
            </li>
          ))}
        </ul>
      )}
      {earlier.length > SHOWN && (
        <div className="actions">
          <button type="button" className="button quiet layered" onClick={() => setAll(!all)}>
            {all ? 'Show fewer' : `Show ${earlier.length - SHOWN} older`}
          </button>
        </div>
      )}
    </section>
  );
}
