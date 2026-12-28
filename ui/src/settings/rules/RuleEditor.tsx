import { useState, type FormEvent } from 'react';

import { removeRule, saveRule, type Rule, type RulesPage } from '../../api';
import { Dialog } from '../../shared/Dialog';
import { ErrorLine } from '../../shared/ErrorLine';
import { steps } from './steps';

/** A rule being looked at, and what did not come with it. */
export interface Open {
  rule: Rule;
  leftOut: string[];
}

interface Props {
  open: Open;
  projects: string[];
  onClose: () => void;
  onSaved: (page: RulesPage) => void;
}

export function RuleEditor({ open, projects, onClose, onSaved }: Props) {
  const [rule, setRule] = useState(open.rule);
  // "Only these", which may have none ticked yet
  const [some, setSome] = useState(open.rule.projects.length > 0);
  const [removing, setRemoving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const change = (part: Partial<Rule>) => setRule((now) => ({ ...now, ...part }));
  // a project that was removed stays ticked: without it the rule would be for every project
  const names = [...new Set([...projects, ...open.rule.projects])];
  const none = some && !rule.projects.length;
  const files = Object.keys(rule.files);

  const send = (sent: Promise<RulesPage>) => {
    setError(null);
    sent.then(onSaved, (reason) => setError(String(reason)));
  };
  const save = (event: FormEvent) => {
    event.preventDefault();
    send(saveRule({ ...rule, projects: some ? rule.projects : [] }));
  };

  return (
    <form className="rule-editor" onSubmit={save}>
      <button type="button" className="button quiet layered back" onClick={onClose}>
        ‹ Rules and skills
      </button>
      <label className="field">
        <span className="field-label">Name</span>
        <input
          type="text"
          maxLength={60}
          value={rule.name}
          onChange={(event) => change({ name: event.target.value })}
        />
      </label>
      <label className="field">
        <span className="field-label">What it's for</span>
        <input
          type="text"
          maxLength={300}
          value={rule.description}
          onChange={(event) => change({ description: event.target.value })}
        />
        <span className="hint">
          One line. Where it is read only when it fits, agents choose it by this.
        </span>
      </label>
      <label className="field">
        <span className="field-label">Text</span>
        <textarea
          maxLength={40000}
          value={rule.text}
          onChange={(event) => change({ text: event.target.value })}
        />
        {rule.source && <span className="hint">Read from {rule.source}</span>}
        {files.length > 0 && <span className="hint">Came with it: {files.join(', ')}</span>}
        {open.leftOut.length > 0 && (
          <span className="hint">Left out, so not installed: {open.leftOut.join(', ')}</span>
        )}
      </label>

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
            onClick={() => setSome(false)}
          >
            All
          </button>
          <button
            type="button"
            className="chip layered"
            aria-pressed={some}
            onClick={() => setSome(true)}
          >
            Only these
          </button>
        </div>
        {some && (
          <div className="ticks">
            {names.map((name) => (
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

      <ErrorLine error={error} />
      <div className="actions">
        <button type="submit" className="button neutral" disabled={none}>
          Save
        </button>
        <button type="button" className="button quiet layered" onClick={onClose}>
          Cancel
        </button>
        {rule.id !== 0 && (
          <button type="button" className="button quiet layered" onClick={() => setRemoving(true)}>
            Delete
          </button>
        )}
      </div>

      <Dialog
        open={removing}
        labelledBy="remove-rule"
        className="confirm"
        onClose={() => setRemoving(false)}
      >
        <h2 id="remove-rule">Delete this rule?</h2>
        <p>“{open.rule.name}” will be removed from this PC.</p>
        <div className="actions">
          <button
            type="button"
            className="button light"
            onClick={() => {
              setRemoving(false);
              send(removeRule(rule.id));
            }}
          >
            Delete
          </button>
          <button
            type="button"
            className="button quiet layered"
            data-focus
            onClick={() => setRemoving(false)}
          >
            Keep
          </button>
        </div>
      </Dialog>
    </form>
  );
}
