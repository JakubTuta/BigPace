import { useEffect, useState, type FormEvent } from 'react';

import {
  apiKeySaved,
  checkSignIn,
  checkSystem,
  chooseNotesFolder,
  readSettings,
  saveSettings,
  setStartAtLogin,
  type Finish,
  type Model,
  type OwnModels,
  type Settings as Values,
  type SettingsPage,
  type SystemCheck,
  type NoteTime,
  type Spend,
} from './api';
import { ErrorLine } from './ErrorLine';
import { ApiKey } from './ApiKey';
import { effortNames } from './effort';
import { autoMergeHint, finishes } from './finish';
import { Icon } from './Icon';
import { Instructions } from './Instructions';
import { Rules } from './Rules';
import { Servers } from './Servers';
import { Switch } from './Switch';

const sections = [
  'Billing',
  'Task defaults',
  'Your instructions',
  'Rules and skills',
  'Starting point',
  'Models',
  'Risky areas',
  'Documentation',
  'Connected tools',
  'Notes',
  'App',
  'System check',
] as const;
type Section = (typeof sections)[number];

interface Change {
  values: Values;
  change: (part: Partial<Values>) => void;
}

interface BillingProps extends Change {
  spent: Spend;
  /** The settings were changed elsewhere, by removing the key. */
  replace: (settings: Values) => void;
}

function Billing({ values, change, spent, replace }: BillingProps) {
  // null while asking
  const [signIn, setSignIn] = useState<{ why: string | null } | null>(null);
  const [keySaved, setKeySaved] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    checkSignIn().then(
      () => setSignIn({ why: null }),
      (reason) => setSignIn({ why: String(reason) }),
    );
    apiKeySaved().then(setKeySaved, (reason) => setError(String(reason)));
  }, []);
  const plan = values.billing === 'plan';
  return (
    <>
      <div className="panel-head">
        <h1>Billing</h1>
        <p className="panel-note">Money is spent only the way you set it here.</p>
      </div>
      <div className="choices" role="group" aria-label="What agents are paid with">
        {(
          [
            { billing: 'plan', label: 'claude.ai plan' },
            { billing: 'credits', label: 'API credits' },
          ] as const
        ).map((choice) => (
          <button
            key={choice.billing}
            type="button"
            className="chip layered"
            aria-pressed={values.billing === choice.billing}
            disabled={choice.billing === 'credits' && !keySaved && plan}
            onClick={() => change({ billing: choice.billing })}
          >
            {choice.label}
          </button>
        ))}
      </div>
      <p className="hint">
        {plan
          ? 'Agents use your plan. At its limit, tasks wait for the reset.'
          : 'Every agent run is paid from your pre-paid credits. A normal task takes 5 to 9 runs.'}
        {plan && keySaved === false && ' Save an API key below to use credits.'}
      </p>
      {plan && (
        <>
          <div className="setting">
            <div>
              <h2>claude.ai plan</h2>
              <p role="status" className={`status ${signIn ? (signIn.why ? 'bad' : 'good') : ''}`}>
                {!signIn && 'Checking your Claude Code sign-in'}
                {signIn && !signIn.why && (
                  <>
                    <Icon name="done" size={16} />
                    Matches your Claude Code sign-in
                  </>
                )}
                {signIn?.why}
              </p>
            </div>
          </div>
          <label className="tick">
            <input
              type="checkbox"
              checked={values.credits_off}
              onChange={(event) => change({ credits_off: event.target.checked })}
            />
            <span>
              <strong>Usage credits are off in claude.ai</strong>
              <span className="hint">The app can't check this. Tick it once you've looked.</span>
            </span>
          </label>
          <label className="tick">
            <input
              type="checkbox"
              checked={values.switch_at_limit}
              disabled={!keySaved && !values.switch_at_limit}
              onChange={(event) => change({ switch_at_limit: event.target.checked })}
            />
            <span>
              <strong>Switch to API credits at the plan's limit</strong>
              <span className="hint">
                Until the limit resets, instead of waiting. It spends money while you're away too.
              </span>
            </span>
          </label>
        </>
      )}
      <ApiKey
        saved={keySaved}
        onSaved={() => setKeySaved(true)}
        onRemoved={(settings) => {
          setKeySaved(false);
          replace(settings);
        }}
      />
      {(keySaved || spent.month > 0) && (
        <div>
          <h2>Spent on API credits</h2>
          <p>
            Today about ${spent.today.toFixed(2)}, this month about ${spent.month.toFixed(2)}
          </p>
          <p className="hint">Claude's estimate. The Claude Console has the exact figure.</p>
        </div>
      )}
      <ErrorLine error={error} />
    </>
  );
}

interface PickProps {
  name: string;
  hint?: string;
  value: number;
  most: number;
  onChange: (value: number) => void;
}

function Count({ name, hint, value, most, onChange }: PickProps) {
  return (
    <label className="setting">
      <span>
        <span className="switch-name">{name}</span>
        <br />
        {hint && <span className="hint">{hint}</span>}
      </span>
      <select value={value} onChange={(event) => onChange(Number(event.target.value))}>
        {Array.from({ length: most }, (_, index) => (
          <option key={index + 1}>{index + 1}</option>
        ))}
      </select>
    </label>
  );
}

function TaskDefaults({ values, change }: Change) {
  return (
    <>
      <div className="panel-head">
        <h1>Task defaults</h1>
        <p className="panel-note">Projects and single tasks can override these.</p>
      </div>
      <Switch
        name="Approve the plan"
        hint="Nothing is written until you do"
        on={values.plan_first}
        onChange={(plan_first) => change({ plan_first })}
      />
      <label className="setting">
        <span>
          <span className="switch-name">When a task is done</span>
          <br />
          <span className="hint">Projects can override this</span>
          {values.finish === 'auto_merge' && (
            <>
              <br />
              <span className="hint">{autoMergeHint}</span>
            </>
          )}
        </span>
        <select
          value={values.finish}
          onChange={(event) => change({ finish: event.target.value as Finish })}
        >
          {finishes.map((finish) => (
            <option key={finish.value} value={finish.value}>
              {finish.label}
            </option>
          ))}
        </select>
      </label>
      <Count
        name="Fix rounds"
        hint="Shared by test fixes and review fixes"
        value={values.max_rounds}
        most={5}
        onChange={(max_rounds) => change({ max_rounds })}
      />
      <Switch
        name="Pause the queue on failure"
        hint="Also when you stop a task yourself, or take one over"
        on={values.pause_queue}
        onChange={(pause_queue) => change({ pause_queue })}
      />
      <Switch
        name="Limit parallel tasks"
        hint="Parallel tasks use the 5-hour window faster"
        on={values.limit_parallel}
        onChange={(limit_parallel) => change({ limit_parallel })}
      />
      {values.limit_parallel && (
        <Count
          name="Most tasks at once"
          value={values.parallel}
          most={4}
          onChange={(parallel) => change({ parallel })}
        />
      )}
    </>
  );
}

/** The steps a model can be chosen for, and the rows of the table each decides. */
const steps: { key: keyof OwnModels; label: string; rows: string[] }[] = [
  { key: 'planner', label: 'Planner', rows: ['Planner'] },
  { key: 'tester', label: 'Tester', rows: ['Tester'] },
  { key: 'implementer', label: 'Implementer', rows: ['Implementer', 'Implementer, last round'] },
  { key: 'reviewer', label: 'Reviewer', rows: ['Reviewer'] },
];

function Models({ values, change, models }: Change & { models: SettingsPage['models'] }) {
  const own = (role: string) => {
    const step = steps.find((step) => step.rows.includes(role));
    return step ? values.models[step.key] : null;
  };
  return (
    <>
      <div className="panel-head">
        <h1>Models</h1>
        <p className="panel-note">
          Big Pace chooses by the size of a task. A model you choose here is always used for that
          step. You can still change it on a task.
        </p>
      </div>
      <div className="overrides">
        {steps.map((step) => (
          <div key={step.key} className="field">
            <label htmlFor={`model-${step.key}`}>{step.label}</label>
            <select
              id={`model-${step.key}`}
              value={values.models[step.key] ?? ''}
              onChange={(event) =>
                change({
                  models: { ...values.models, [step.key]: (event.target.value || null) as Model | null },
                })
              }
            >
              <option value="">By size</option>
              <option value="haiku">Always Haiku</option>
              <option value="sonnet">Always Sonnet</option>
              <option value="opus">Always Opus</option>
            </select>
          </div>
        ))}
      </div>
      <p className="hint">Opus uses more of your plan's limits than Sonnet.</p>
      <table>
        <thead>
          <tr>
            <td />
            <th scope="col">Small</th>
            <th scope="col">Normal</th>
            <th scope="col">Critical</th>
          </tr>
        </thead>
        <tbody>
          {models.map((row) => (
            <tr key={row.role}>
              <th scope="row">{row.role}</th>
              {[row.small, row.normal, row.critical].map((choice, size) => (
                <td key={size}>
                  <span className="model">{own(row.role) ?? choice.model}</span> ·{' '}
                  {effortNames[choice.effort]}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}

interface NamesProps {
  names: string[];
  /** What the field under the list is called. */
  add: string;
  longest: number;
  onChange: (names: string[]) => void;
}

/** A list of short names that can be added to and taken from. */
function Names({ names, add, longest, onChange }: NamesProps) {
  const [name, setName] = useState('');
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!name.trim()) return;
    onChange([...names, name]);
    setName('');
  };
  return (
    <>
      <ul className="areas">
        {names.map((one) => (
          <li key={one}>
            {one}
            <button
              type="button"
              className="icon-button layered"
              aria-label={`Remove ${one}`}
              onClick={() => onChange(names.filter((other) => other !== one))}
            >
              <Icon name="close" size={16} />
            </button>
          </li>
        ))}
      </ul>
      <form className="field" onSubmit={submit}>
        <label htmlFor="new-name">{add}</label>
        <div className="command-line">
          <input
            id="new-name"
            type="text"
            spellCheck={false}
            maxLength={longest}
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
          <button type="submit" className="button neutral">
            Add
          </button>
        </div>
      </form>
    </>
  );
}

function RiskyAreas({ values, change }: Change) {
  return (
    <>
      <div className="panel-head">
        <h1>Risky areas</h1>
        <p className="panel-note">A task that touches one of these always waits for you to approve its plan.</p>
      </div>
      <Names
        names={values.risky_areas}
        add="Add an area"
        longest={80}
        onChange={(risky_areas) => change({ risky_areas })}
      />
    </>
  );
}

function Documentation({ values, change }: Change) {
  return (
    <>
      <div className="panel-head">
        <h1>Documentation</h1>
        <p className="panel-note">
          Where a project lets agents look things up, these are the sites whose pages they can
          read, subdomains included. Add only sites you trust: what an agent reads can mislead it.
        </p>
      </div>
      <Names
        names={values.doc_sites}
        add="Add a site"
        longest={100}
        onChange={(doc_sites) => change({ doc_sites })}
      />
    </>
  );
}

const weekdays = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];

interface ScheduleProps {
  name: string;
  hint: string;
  when: NoteTime;
  /** What the day can be, where there is one to choose. */
  days?: { value: number; label: string }[];
  onChange: (when: NoteTime) => void;
}

/** One kind of note: whether it writes itself, and when. */
function Schedule({ name, hint, when, days, onChange }: ScheduleProps) {
  // kept here, so that a half-typed time isn't taken back
  const [time, setTime] = useState(when.time);
  return (
    <div className="schedule">
      <Switch name={name} hint={hint} on={when.on} onChange={(on) => onChange({ ...when, on })} />
      {when.on && (
        <div className="schedule-when">
          {days && (
            <select
              aria-label={`Day of the ${name.toLowerCase()} note`}
              value={when.day}
              onChange={(event) => onChange({ ...when, day: Number(event.target.value) })}
            >
              {days.map((day) => (
                <option key={day.value} value={day.value}>
                  {day.label}
                </option>
              ))}
            </select>
          )}
          <input
            type="time"
            aria-label={`Time of the ${name.toLowerCase()} note`}
            value={time}
            onChange={(event) => {
              setTime(event.target.value);
              if (event.target.value) onChange({ ...when, time: event.target.value });
            }}
          />
        </div>
      )}
    </div>
  );
}

function NoteSettings({ values, change, documents }: Change & { documents: string }) {
  const notes = values.notes;
  const set = (part: Partial<Values['notes']>) => change({ notes: { ...notes, ...part } });
  const [error, setError] = useState<string | null>(null);
  const choose = () => {
    setError(null);
    chooseNotesFolder().then(
      (folder) => folder && set({ folder }),
      (reason) => setError(String(reason)),
    );
  };
  return (
    <>
      <div className="panel-head">
        <h1>Notes</h1>
        <p className="panel-note">
          For your meetings: what's done, what's left and what holds it up. Haiku words them, which
          uses a little of your plan or API credits.
        </p>
      </div>
      <div className="choices" role="group" aria-label="How notes are written">
        {[
          { automatic: false, label: 'Manual' },
          { automatic: true, label: 'Automatic' },
        ].map((choice) => (
          <button
            key={choice.label}
            type="button"
            className="chip layered"
            aria-pressed={notes.automatic === choice.automatic}
            onClick={() => set({ automatic: choice.automatic })}
          >
            {choice.label}
          </button>
        ))}
      </div>
      <p className="hint">
        {notes.automatic
          ? 'Written at these times while Big Pace is running. You can still write one yourself.'
          : 'Written only when you ask, on the Notes page.'}
      </p>
      {notes.automatic && (
        <>
          <Schedule
            name="Daily"
            hint="On workdays"
            when={notes.daily}
            onChange={(daily) => set({ daily })}
          />
          <Schedule
            name="Weekly"
            hint="The last 7 days"
            when={notes.weekly}
            days={weekdays.map((label, index) => ({ value: index + 1, label }))}
            onChange={(weekly) => set({ weekly })}
          />
          <Schedule
            name="Monthly"
            hint="The last month, on this day of the month"
            when={notes.monthly}
            days={Array.from({ length: 28 }, (_, index) => ({
              value: index + 1,
              label: String(index + 1),
            }))}
            onChange={(monthly) => set({ monthly })}
          />
        </>
      )}
      <div>
        <h2>Folder</h2>
        <code className="notes-folder">{notes.folder ?? documents}</code>
      </div>
      <div className="actions">
        <button type="button" className="button outline layered" onClick={choose}>
          Choose folder
        </button>
        {notes.folder && (
          <button type="button" className="button quiet layered" onClick={() => set({ folder: null })}>
            Back to Documents
          </button>
        )}
      </div>
      <ErrorLine error={error} />
    </>
  );
}

function SystemCheckSection() {
  const [check, setCheck] = useState<SystemCheck | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const run = () => {
    setAsking(true);
    setError(null);
    checkSystem()
      .then(setCheck, (reason) => setError(String(reason)))
      .finally(() => setAsking(false));
  };
  useEffect(run, []);
  return (
    <>
      <div className="panel-head">
        <h1>System check</h1>
        <p role="status" className="panel-note">
          {asking ? 'Checking' : check && `Checked today at ${check.at}`}
        </p>
      </div>
      {check && (
        <table>
          <thead>
            <tr>
              <th scope="col">Tool</th>
              <th scope="col">Version</th>
              <th scope="col">Status</th>
            </tr>
          </thead>
          <tbody>
            {check.tools.map((tool) => (
              <tr key={tool.name}>
                <th scope="row">{tool.name}</th>
                <td>
                  <code>{tool.version ?? '—'}</code>
                </td>
                <td>
                  <span className={`status ${tool.ok ? 'good' : 'bad'}`}>
                    <Icon name={tool.ok ? 'done' : 'close'} size={16} />
                    {tool.status}
                  </span>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <ErrorLine error={error} />
      <div className="actions">
        <button type="button" className="button outline layered" disabled={asking} onClick={run}>
          Check again
        </button>
      </div>
    </>
  );
}

interface Props {
  shown: boolean;
  /** Open on the system check. */
  fixing: boolean;
  onShown: () => void;
}

/** Stays mounted when hidden, so that it opens on the section last looked at. */
export function Settings({ shown, fixing, onShown }: Props) {
  const [section, setSection] = useState<Section>('Billing');
  // sent here by "How to fix"
  if (fixing && section !== 'System check') setSection('System check');
  useEffect(() => {
    if (fixing) onShown();
  }, [fixing, onShown]);
  const [page, setPage] = useState<SettingsPage | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!shown) return;
    readSettings().then(setPage, (reason) => setError(String(reason)));
  }, [shown]);

  if (!shown) return null;

  // changes save at once; what comes back is what was kept
  const change = (part: Partial<Values>) => {
    if (!page) return;
    const settings = { ...page.settings, ...part };
    setError(null);
    setPage({ ...page, settings });
    saveSettings(settings).then(
      (saved) => setPage((now) => now && { ...now, settings: saved }),
      (reason) => {
        setError(String(reason));
        setPage((now) => now && { ...now, settings: page.settings });
      },
    );
  };

  const startAtLogin = (on: boolean) => {
    setError(null);
    setStartAtLogin(on).then(
      (start_at_login) => setPage((now) => now && { ...now, start_at_login }),
      (reason) => setError(String(reason)),
    );
  };

  return (
    <div className="body">
      <nav aria-label="Settings" className="sections">
        {sections.map((name) => (
          <button
            key={name}
            type="button"
            className="section-item layered"
            aria-current={name === section ? 'true' : undefined}
            onClick={() => {
              setError(null);
              setSection(name);
            }}
          >
            {name}
          </button>
        ))}
      </nav>
      <main className="panel settings">
        {page && section === 'Billing' && (
          <Billing
            values={page.settings}
            change={change}
            spent={page.spent}
            replace={(settings) => setPage((now) => now && { ...now, settings })}
          />
        )}
        {page && section === 'Task defaults' && (
          <TaskDefaults values={page.settings} change={change} />
        )}
        {page && section === 'Your instructions' && (
          <>
            <div className="panel-head">
              <h1>Your instructions</h1>
              <p className="panel-note">
                Told to the agents of every project, along with what each repository says. A
                project can have more on its own page. They stay on this PC.
              </p>
            </div>
            <Instructions
              id="own-instructions"
              label="For every project"
              kept={page.settings.instructions}
              onSave={(instructions) =>
                saveSettings({ ...page.settings, instructions }).then((settings) =>
                  setPage((now) => now && { ...now, settings }),
                )
              }
            />
          </>
        )}
        {section === 'Rules and skills' && <Rules />}
        {page && section === 'Starting point' && (
          <>
            <div className="panel-head">
              <h1>Starting point</h1>
              <p className="panel-note">
                How you like to start a project: your rules, the tools you choose and the commands
                you use. New project reads it, so you only have to say what the app should be.
              </p>
            </div>
            <Instructions
              id="starting-point"
              label="For new projects"
              placeholder={
                '- TypeScript with React and Vite\n- npm, and tests with Vitest\n' +
                '- Keep the README short'
              }
              kept={page.settings.starting_point}
              onSave={(starting_point) =>
                saveSettings({ ...page.settings, starting_point }).then((settings) =>
                  setPage((now) => now && { ...now, settings }),
                )
              }
            />
          </>
        )}
        {page && section === 'Models' && (
          <Models values={page.settings} change={change} models={page.models} />
        )}
        {page && section === 'Risky areas' && (
          <RiskyAreas values={page.settings} change={change} />
        )}
        {page && section === 'Documentation' && (
          <Documentation values={page.settings} change={change} />
        )}
        {page && section === 'Connected tools' && (
          <Servers
            servers={page.settings.mcp_servers}
            onChange={(mcp_servers) => change({ mcp_servers })}
          />
        )}
        {page && section === 'Notes' && (
          <NoteSettings
            values={page.settings}
            change={change}
            documents={page.documents_notes}
          />
        )}
        {page && section === 'App' && (
          <>
            <h1>App</h1>
            <Switch
              name="Start at login"
              hint="The app opens in the tray, and goes on with queued tasks"
              on={page.start_at_login}
              onChange={startAtLogin}
            />
          </>
        )}
        {section === 'System check' && <SystemCheckSection />}
        <ErrorLine error={error} />
      </main>
    </div>
  );
}
