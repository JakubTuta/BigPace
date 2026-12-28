import { useEffect, useRef, type ReactNode } from 'react';

/** The steps, in the order they are gone through. */
export const steps = ['Tools', 'Sign-in check', 'Startup', 'First project'];

interface PageProps {
  step: number;
  title: string;
  intro: string;
  children: ReactNode;
  onBack?: () => void;
  /** Why the button can't be pressed yet. */
  blocked?: string | null;
  action?: string;
  /** Something else on the page is the thing to press. */
  aside?: boolean;
  onNext: () => void;
}

/** One step: what it is about, and the way on. */
export function Page(props: PageProps) {
  const { step, title, intro, children, onBack, blocked, onNext } = props;
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  return (
    <div className="setup-panel">
      <main>
        <div className="setup-content">
          <div className="setup-head">
            <span className="hint">
              Step {step + 1} of {steps.length}
            </span>
            <h1 ref={heading} tabIndex={-1}>
              {title}
            </h1>
            <p>{intro}</p>
          </div>
          {children}
        </div>
      </main>
      <footer>
        {onBack && (
          <button type="button" className="button quiet layered" onClick={onBack}>
            Back
          </button>
        )}
        <div className="setup-next">
          <span role="status" className="hint">
            {blocked}
          </span>
          <button
            type="button"
            className={props.aside ? 'button outline layered' : 'button light'}
            disabled={!!blocked}
            onClick={onNext}
          >
            {props.action ?? 'Continue'}
          </button>
        </div>
      </footer>
    </div>
  );
}

export interface StepProps {
  step: number;
  onBack?: () => void;
  onNext: () => void;
}
