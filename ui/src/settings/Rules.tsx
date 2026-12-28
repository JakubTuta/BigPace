// Settings > Rules and skills: what agents are told besides your instructions.
import { useEffect, useState, type FormEvent } from 'react';

import {
  readRules,
  readSkill,
  removeRule,
  saveRule,
  type Rule,
  type RulesPage,
  type RuleStep,
} from '../api';
import { Dialog } from '../shared/Dialog';
import { ErrorLine } from '../shared/ErrorLine';

const steps: { value: RuleStep; label: string }[] = [
  { value: 'planning', label: 'Planning' },
  { value: 'writing', label: 'Writing' },
  { value: 'review', label: 'Review' },
  { value: 'chat', label: 'Chat' },
  { value: 'claude_code', label: 'Claude Code' },
];

const blank: Rule = {
  id: 0,
  name: '',
  description: '',
  text: '',
  on: true,
  when: 'always',
  steps: steps.map((step) => step.value),
  projects: [],
  files: {},
  source: null,
};

/** When, for what and for which projects, in one line. */
function about(rule: Rule) {
  const when = rule.when === 'always' ? 'Always' : 'When it fits';
  const chosen = steps.filter((step) => rule.steps.includes(step.value));
  const what =
    chosen.length === steps.length ? 'Every step' : chosen.map((step) => step.label).join(', ');
  return `${when} · ${what} · ${rule.projects.join(', ') || 'All projects'}`;
}

/** A rule being looked at, and what did not come with it. */
interface Open {
  rule: Rule;
  leftOut: string[];
}

interface EditorProps {
  open: Open;
  projects: string[];
  onClose: () => void;
  onSaved: (page: RulesPage) => void;
}

function Editor({ open, projects, onClose, onSaved }: EditorProps) {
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

export function Rules() {
  const [page, setPage] = useState<RulesPage | null>(null);
  const [open, setOpen] = useState<Open | null>(null);
  const [from, setFrom] = useState('');
  // the folder or link being read
  const [reading, setReading] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    readRules().then(setPage, (reason) => setError(String(reason)));
  }, []);

  if (!page) return <ErrorLine error={error} />;

  const look = (rule: Rule, leftOut: string[] = []) => {
    setError(null);
    setOpen({ rule, leftOut });
  };
  const read = (source: string) => {
    setError(null);
    setReading(source);
    readSkill(source)
      .then(
        ({ rule, left_out }) => {
          setFrom('');
          look(rule, left_out);
        },
        (reason) => setError(String(reason)),
      )
      .finally(() => setReading(null));
  };
  const toggle = (rule: Rule) => {
    setError(null);
    saveRule({ ...rule, on: !rule.on }).then(setPage, (reason) => setError(String(reason)));
  };

  if (open) {
    return (
      <Editor
        open={open}
        projects={page.projects}
        onClose={() => setOpen(null)}
        onSaved={(saved) => {
          setPage(saved);
          setOpen(null);
        }}
      />
    );
  }

  const share = Math.min(100, (page.always_length / page.always_limit) * 100);
  return (
    <>
      <div className="panel-head">
        <h1>Rules and skills</h1>
        <p className="panel-note">
          What agents are told besides “Your instructions”. Kept on this PC, and included in “Copy
          for Claude Code”.
        </p>
      </div>
      <div className="usage">
        <span className="usage-text">
          Read every time: <strong>{page.always_length.toLocaleString('en-US')}</strong> of{' '}
          {page.always_limit.toLocaleString('en-US')} characters
        </span>
        <div className="usage-track">
          <div className="usage-used" style={{ width: `${share}%` }} />
        </div>
      </div>

      {page.rules.length > 0 && (
        <ul className="rules">
          {page.rules.map((rule) => (
            <li key={rule.id}>
              <button type="button" className="rule-about layered" onClick={() => look(rule)}>
                <span className="switch-name">{rule.name}</span>
                <span className="hint">{about(rule)}</span>
              </button>
              <button
                type="button"
                role="switch"
                aria-checked={rule.on}
                aria-label={rule.name}
                className="rule-switch"
                onClick={() => toggle(rule)}
              >
                <span className="switch" />
              </button>
            </li>
          ))}
        </ul>
      )}

      <div className="actions">
        <button type="button" className="button outline layered" onClick={() => look(blank)}>
          Write one
        </button>
      </div>
      <form
        className="field"
        onSubmit={(event) => {
          event.preventDefault();
          if (from.trim()) read(from.trim());
        }}
      >
        <label htmlFor="skill-from">Folder or GitHub link</label>
        <div className="key-form">
          <input
            id="skill-from"
            type="text"
            spellCheck={false}
            placeholder="https://github.com/…/skills/…"
            value={from}
            onChange={(event) => setFrom(event.target.value)}
          />
          <button type="submit" className="button neutral" disabled={!from.trim() || !!reading}>
            {reading === from.trim() ? 'Reading…' : 'Read'}
          </button>
        </div>
      </form>
      <ErrorLine error={error} />

      {page.suggestions.length > 0 && (
        <section className="rules-ready">
          <h2>Ready to add</h2>
          <ul className="rules">
            {page.suggestions.map((rule) => (
              <li key={rule.name}>
                <span className="rule-about">
                  <span className="switch-name">{rule.name}</span>
                  <span className="hint">{rule.description}</span>
                </span>
                <button
                  type="button"
                  className="button neutral"
                  disabled={!!reading}
                  onClick={() => (rule.source ? read(rule.source) : look(rule))}
                >
                  {rule.source && reading === rule.source ? 'Reading…' : 'Add'}
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      <p className="hint">
        Documentation needs no rule: where a project lets agents look things up, Big Pace looks it
        up itself.
      </p>
    </>
  );
}
