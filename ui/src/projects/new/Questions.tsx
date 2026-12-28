import type { Question } from '../../api';

interface Props {
  questions: Question[];
  /** One for each question, the agent's own choice to begin with. */
  answers: string[];
  onAnswers: (answers: string[]) => void;
  disabled: boolean;
  onNext: () => void;
  onBack: () => void;
}

/** Step 2: what changes the plan, each with suggested answers and room for your own. */
export function Questions({ questions, answers, onAnswers, disabled, onNext, onBack }: Props) {
  return (
    <>
      {questions.map((asked, at) => {
        const answer = answers[at] ?? '';
        const say = (text: string) =>
          onAnswers(answers.map((old, other) => (other === at ? text : old)));
        return (
          <div key={at} className="field">
            <label htmlFor={`question-${at}`}>{asked.question}</label>
            <div className="chips">
              {asked.answers.map((suggested) => (
                <button
                  key={suggested}
                  type="button"
                  className="chip layered"
                  aria-pressed={answer === suggested}
                  onClick={() => say(suggested)}
                >
                  {suggested}
                </button>
              ))}
            </div>
            <input
              id={`question-${at}`}
              autoComplete="off"
              maxLength={2000}
              placeholder="Or say it your way"
              value={asked.answers.includes(answer) ? '' : answer}
              onChange={(event) => say(event.target.value)}
            />
          </div>
        );
      })}
      <div className="actions">
        <button type="button" className="button light" disabled={disabled} onClick={onNext}>
          Show the plan
        </button>
        <button
          type="button"
          className="button quiet layered"
          disabled={disabled}
          onClick={onBack}
        >
          Back
        </button>
      </div>
    </>
  );
}
