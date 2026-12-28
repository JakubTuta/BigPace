import type { Rule } from '../../api';
import { steps } from './steps';

interface Props {
  rule: Rule;
  change: (part: Partial<Rule>) => void;
  /** The projects that can be ticked. */
  projects: string[];
  /** "Only these" is chosen. */
  some: boolean;
  onSome: (some: boolean) => void;
  /** "Only these" with none ticked. */
  none: boolean;
}

/** When a rule is read, for which steps and in which projects. */
export function RuleScope({ rule, change, projects, some, onSome, none }: Props) {
  return (
    <>
      <div className="field">
        <span className="field-label">When</span>
        <div role="group" aria-label="When" className="chips">
          {(
            [
              ['fits', 'When it fits'],
              ['always', 'Always'],
            ] as const
          ).map(([value, label]) => (
            <button
              key={value}
              type="button"
              className="chip layered"
              aria-pressed={rule.when === value}
              onClick={() => change({ when: value })}
            >
              {label}
            </button>
          ))}
        </div>
      </div>
      <div className="field">
        <span className="field-label">For</span>
        <div role="group" aria-label="For" className="ticks">
          {steps.map((step) => (
            <label key={step.value} className="tick">
              <input
                type="checkbox"
                checked={rule.steps.includes(step.value)}
                onChange={(event) =>
                  change({
                    steps: event.target.checked
                      ? [...rule.steps, step.value]
                      : rule.steps.filter((one) => one !== step.value),
                  })
                }
              />
              <span>{step.label}</span>
            </label>
          ))}
        </div>
      </div>
      <div className="field">
        <span className="field-label">Projects</span>
        <div role="group" aria-label="Projects" className="chips">
          <button
            type="button"
            className="chip layered"
            aria-pressed={!some}
            onClick={() => onSome(false)}
          >
            All
          </button>
          <button
            type="button"
            className="chip layered"
            aria-pressed={some}
            onClick={() => onSome(true)}
          >
            Only these
          </button>
        </div>
        {some && (
          <div className="ticks">
            {projects.map((name) => (
              <label key={name} className="tick">
                <input
                  type="checkbox"
                  checked={rule.projects.includes(name)}
                  onChange={(event) =>
                    change({
                      projects: event.target.checked
                        ? [...rule.projects, name]
                        : rule.projects.filter((one) => one !== name),
                    })
                  }
                />
                <span>{name}</span>
              </label>
            ))}
          </div>
        )}
        {none && <span className="hint">Tick at least one project.</span>}
      </div>
    </>
  );
}
