import type { FormEvent, KeyboardEvent } from 'react';

import type { ChatModel, Effort } from '../api';
import { effortNames, modelNames } from '../shared/models';

/** What a message is answered with. */
export interface Choice {
  model: ChatModel;
  effort: Effort;
}

interface Props {
  text: string;
  onText: (text: string) => void;
  choice: Choice;
  onChoice: (choice: Choice) => void;
  /** The project to talk about. */
  project: string | undefined;
  /** The projects to choose from, for a new chat; null where the chat has one already. */
  projects: string[] | null;
  /** The list is narrowed to one project, so a new chat is about that one. */
  fixed: boolean;
  onProject: (project: string) => void;
  /** Nothing can be sent just now. */
  waiting: boolean;
  onSend: () => void;
}

/** The message being written, with what it will be answered with. */
export function ChatBox(props: Props) {
  const { text, onText, choice, onChoice, project, projects, fixed, onProject } = props;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    props.onSend();
  };
  const keys = (event: KeyboardEvent) => {
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      props.onSend();
    }
  };
  return (
    <form className="chat-box" onSubmit={submit}>
      <textarea
        aria-label="Your message"
        rows={2}
        maxLength={20000}
        placeholder="Ask about the code, or say what you want built"
        value={text}
        onChange={(event) => onText(event.target.value)}
        onKeyDown={keys}
      />
      <div className="chat-choices">
        <p className="hint">It changes nothing: work goes into tasks.</p>
        {projects && (
          <select
            aria-label="Project"
            value={project ?? ''}
            disabled={fixed}
            onChange={(event) => onProject(event.target.value)}
          >
            {projects.map((name) => (
              <option key={name}>{name}</option>
            ))}
          </select>
        )}
        <select
          aria-label="Model"
          value={choice.model}
          onChange={(event) => onChoice({ ...choice, model: event.target.value as ChatModel })}
        >
          {Object.entries(modelNames).map(([value, name]) => (
            <option key={value} value={value}>
              {name}
            </option>
          ))}
        </select>
        <select
          aria-label="Effort"
          value={choice.effort}
          onChange={(event) => onChoice({ ...choice, effort: event.target.value as Effort })}
        >
          {Object.entries(effortNames).map(([value, name]) => (
            <option key={value} value={value}>
              {name} effort
            </option>
          ))}
        </select>
        <button
          type="submit"
          className="button outline layered"
          disabled={!text.trim() || props.waiting || !project}
        >
          Send
        </button>
      </div>
    </form>
  );
}
