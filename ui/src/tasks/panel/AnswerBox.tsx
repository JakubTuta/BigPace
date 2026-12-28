import type { Ref } from 'react';

import { RememberTick } from './RememberTick';

interface Props {
  question: string | undefined;
  box: Ref<HTMLTextAreaElement>;
  text: string;
  /** Answer was pressed with nothing written. */
  unanswered: boolean;
  onText: (text: string) => void;
  remember: boolean;
  onRemember: (remember: boolean) => void;
}

/** The agent's question, with its box open all along. */
export function AnswerBox(props: Props) {
  const { question, box, text, unanswered, onText, remember, onRemember } = props;
  return (
    <div className="answer">
      <label htmlFor="answer">{question}</label>
      <textarea
        id="answer"
        ref={box}
        value={text}
        aria-invalid={unanswered}
        onChange={(event) => onText(event.target.value)}
      />
      {unanswered && (
        <p role="alert" className="field-error">
          Write an answer first
        </p>
      )}
      <RememberTick on={remember} onChange={onRemember} />
    </div>
  );
}
