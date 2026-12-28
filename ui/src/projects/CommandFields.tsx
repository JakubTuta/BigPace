// The command fields that adding a project and its page both have.
import { type ReactNode } from 'react';

import { type Checks, type Screen } from '../api';
import { ErrorLine } from '../shared/ErrorLine';
import { Icon } from '../shared/Icon';

export interface Command {
  slot: string;
  /** The check's name, by which its source is kept. */
  name: string;
  label: string;
  hint?: string;
  value: string;
  /** Whether the project's files still suggest exactly this. */
  found: boolean;
  change: (value: string) => Checks;
}

/** Setup, test and the other checks, one field each. */
export function commands(checks: Checks, detected: Checks): Command[] {
  return [
    {
      slot: 'setup',
      name: 'setup',
      label: 'Setup',
      hint: 'Installs dependencies. The only command with network access.',
      value: checks.setup ?? '',
      found: checks.setup !== null && checks.setup === detected.setup,
      change: (value) => ({ ...checks, setup: value }),
    },
    {
      slot: 'test',
      name: 'test',
      label: 'Test',
      value: checks.test,
      found: checks.test !== '' && checks.test === detected.test,
      change: (value) => ({ ...checks, test: value }),
    },
    ...checks.others.map((check, index) => ({
      slot: `other-${index}`,
      name: check.name,
      label: check.name.charAt(0).toUpperCase() + check.name.slice(1),
      value: check.command,
      found: detected.others.some((d) => d.name === check.name && d.command === check.command),
      change: (value: string) => ({
        ...checks,
        others: checks.others.map((old, at) => (at === index ? { ...old, command: value } : old)),
      }),
    })),
  ];
}

/** The scout's commands over the ones there; what it didn't find stays. */
export function merged(current: Checks, scouted: Checks): Checks {
  const found = new Map(scouted.others.map((check) => [check.name, check]));
  const others = current.others.map((check) => found.get(check.name) ?? check);
  return {
    setup: scouted.setup ?? current.setup,
    test: scouted.test || current.test,
    others: [
      ...others,
      ...scouted.others.filter((check) => !current.others.some((c) => c.name === check.name)),
    ],
  };
}

/** How one "Ask scout" went. */
export interface Scout {
  busy: boolean;
  why?: string;
  /** How to use the app on screen, where it suggested that. */
  screen?: Screen | null;
  error?: string;
}

export function ScoutButton({ scout, onAsk }: { scout: Scout | undefined; onAsk: () => void }) {
  return (
    <button
      type="button"
      className="button quiet layered"
      title="An agent reads the project and suggests the commands. It uses a little of your plan."
      disabled={scout?.busy}
      onClick={onAsk}
    >
      {scout?.busy ? 'Scout is reading' : 'Ask scout'}
    </button>
  );
}

export function ScoutSaid({ scout }: { scout: Scout | undefined }) {
  if (scout?.error) return <ErrorLine error={scout.error} />;
  return (
    <p role="status" className="hint">
      {scout?.why &&
        `Suggested by the scout. Read each command before you confirm it. ${scout.why}`}
    </p>
  );
}

/** Errors are at the end of what a command prints, so it opens there. */
function toEnd(box: HTMLPreElement | null) {
  if (box) box.scrollTop = box.scrollHeight;
}

/** One "Run once", with what was run, so that a result doesn't outlive an edit. */
export interface Run {
  command: string;
  state: 'running' | 'passed' | 'failed';
  output: string;
}

interface FieldProps {
  command: Command;
  source: string | undefined;
  onChange: (checks: Checks) => void;
  children?: ReactNode;
  run?: Run;
}

export function CommandField({ command, source, onChange, children, run }: FieldProps) {
  const id = `command-${command.slot}`;
  const result = run && run.command === command.value ? run : undefined;
  return (
    <div className="field">
      <label htmlFor={id}>{command.label}</label>
      {command.hint && <p className="hint">{command.hint}</p>}
      <div className="command-line">
        <input
          id={id}
          spellCheck={false}
          autoComplete="off"
          value={command.value}
          onChange={(event) => onChange(command.change(event.target.value))}
        />
        {children}
      </div>
      <div className="command-status">
        <p className="hint">
          {command.found && source && (
            <>
              Found in <code>{source}</code>
            </>
          )}
        </p>
        <p role="status" className={`run-state ${result?.state ?? ''}`}>
          {result?.state === 'running' && 'Running'}
          {result?.state === 'passed' && (
            <>
              <Icon name="done" size={16} />
              Passed
            </>
          )}
          {result?.state === 'failed' && (
            <>
              <Icon name="close" size={16} />
              Failed
            </>
          )}
        </p>
      </div>
      {result?.state === 'failed' && (
        <pre
          ref={toEnd}
          className="output"
          tabIndex={0}
          aria-label={`What "${command.label}" printed`}
        >
          {result.output}
        </pre>
      )}
    </div>
  );
}
