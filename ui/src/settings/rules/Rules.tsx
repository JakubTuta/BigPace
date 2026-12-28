// Settings > Rules and skills: what agents are told besides your instructions.
import { useEffect, useState } from 'react';

import { readRules, readSkill, saveRule, type Rule, type RulesPage } from '../../api';
import { ErrorLine } from '../../shared/ErrorLine';
import { RuleEditor, type Open } from './RuleEditor';
import { steps } from './steps';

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
      <RuleEditor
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
