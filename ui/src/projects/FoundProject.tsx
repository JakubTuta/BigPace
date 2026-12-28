import type { Checks, Found, Gate } from '../api';
import { Icon } from '../shared/Icon';
import { CommandField, commands, ScoutButton, ScoutSaid, type Scout } from './CommandFields';

const gates: { value: Gate; label: string; hint: string }[] = [
  {
    value: 'set_up',
    label: 'Let the tester set up tests',
    hint: 'The first task starts by adding a test setup.',
  },
  {
    value: 'open',
    label: 'Run without a test gate',
    hint: 'Tasks in this project get a warning badge.',
  },
];

interface Props {
  found: Found;
  /** The commands as found, to tell them from what has been typed since. */
  detected: Checks | null;
  change: (part: Partial<Found>) => void;
  /** What to do where no test command is found. */
  gate: Gate | null;
  onGate: (gate: Gate) => void;
  scout: Scout | undefined;
  onScout: () => void;
}

/** What was found in the chosen folder, open to change before it is added. */
export function FoundProject({ found, detected, change, gate, onGate, scout, onScout }: Props) {
  const typed = Boolean(found.checks.test.trim());
  return (
    <>
      <div className="facts">
        <span>Folder</span>
        <code>{found.repo}</code>
        <span>GitHub repo</span>
        {found.github ? (
          <code>{found.github}</code>
        ) : (
          <span>None, so tasks end as a branch in your repository</span>
        )}
        <label htmlFor="project-name">Name</label>
        <input
          id="project-name"
          value={found.name}
          onChange={(event) => change({ name: event.target.value })}
        />
        <label htmlFor="project-base">Tasks start from</label>
        <select
          id="project-base"
          value={found.base}
          onChange={(event) => change({ base: event.target.value })}
        >
          {found.branches.map((branch) => (
            <option key={branch}>{branch}</option>
          ))}
        </select>
      </div>
      <section className="commands">
        {!detected?.test ? (
          <>
            <h2 className="with-caution">
              <Icon name="caution" />
              No tests found
            </h2>
            <div className="radio-boxes" role="radiogroup" aria-label="Without tests">
              {gates.map((choice) => (
                <label key={choice.value} className="radio-box">
                  <input
                    type="radio"
                    name="gate"
                    disabled={typed}
                    checked={!typed && gate === choice.value}
                    onChange={() => onGate(choice.value)}
                  />
                  <span>
                    <strong>{choice.label}</strong>
                    <span>{choice.hint}</span>
                  </span>
                </label>
              ))}
            </div>
            <p>Or type the command that runs the tests. Adding the project confirms it.</p>
          </>
        ) : (
          <>
            <h2>Test commands</h2>
            <p>Agents run these after every round. Adding the project confirms them.</p>
          </>
        )}
        {commands(found.checks, detected ?? found.checks).map((command) => (
          <CommandField
            key={command.slot}
            command={command}
            source={found.sources[command.name]}
            onChange={(checks) => change({ checks })}
          />
        ))}
        <div className="actions">
          <ScoutButton scout={scout} onAsk={onScout} />
        </div>
        <ScoutSaid scout={scout} />
      </section>
    </>
  );
}
