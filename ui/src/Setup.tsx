// What a new install sees first. The design's notes folder is not here: it is chosen in
// Settings.
import { useEffect, useRef, useState, type ReactNode } from 'react';

import {
  apiKeySaved,
  checkSignIn,
  checkSystem,
  finishSetup,
  readSettings,
  saveSettings,
  setStartAtLogin,
  type Found,
  type Settings,
  type Tool,
} from './api';
import { ApiKey } from './ApiKey';
import { Icon } from './Icon';
import { AddProjectForm } from './Projects';
import { Switch } from './Switch';

const steps = ['Tools', 'Sign-in check', 'Startup', 'First project'];

/** Signs the sandbox in with a claude.ai plan. API credits use a key instead, given in the app. */
const SIGN_IN = 'wsl -d bigpace --cd "~" claude auth login --claudeai';

/** What to say above the command that puts a tool right. */
const before: Record<Tool['id'], (found: boolean) => string> = {
  sandbox: () =>
    'It needs WSL2: run "wsl --install" once and restart the PC. Then, in Git Bash in the Big Pace folder:',
  claude: () => 'In Git Bash, in the Big Pace folder:',
  gh: (found) => (found ? 'In a terminal:' : 'In a terminal, then quit and reopen Big Pace:'),
  git: () => 'In a terminal, then quit and reopen Big Pace:',
};

function RunThis({ command }: { command: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="run-this">
      <code>{command}</code>
      <button
        type="button"
        className="button outline layered"
        aria-label={`Copy ${command}`}
        onClick={() => {
          void navigator.clipboard.writeText(command).then(() => setCopied(true));
        }}
      >
        {copied ? 'Copied' : 'Copy'}
      </button>
    </div>
  );
}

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
function Page(props: PageProps) {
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

interface StepProps {
  step: number;
  onBack?: () => void;
  onNext: () => void;
}

function Tools({ step, onNext }: StepProps) {
  const [tools, setTools] = useState<Tool[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [asking, setAsking] = useState(true);
  const check = () => {
    setAsking(true);
    setError(null);
    checkSystem()
      .then(
        (checked) => setTools(checked.tools),
        (reason) => setError(String(reason)),
      )
      .finally(() => setAsking(false));
  };
  useEffect(check, []);
  const missing = tools?.find((tool) => tool.needed && !tool.found);
  return (
    <Page
      step={step}
      title="Tools on this computer"
      intro="Agents can't work without these. GitHub CLI is only needed for projects on GitHub."
      blocked={
        asking ? 'Checking' : missing ? `${missing.name} is still missing` : tools ? null : error
      }
      onNext={onNext}
    >
      <ul className="tools">
        {tools?.map((tool) => {
          // signing Claude Code in is the next step; GitHub CLI is signed in here or not at all
          const fine = tool.id === 'gh' ? tool.ok : tool.found;
          return (
            <li key={tool.id} className="tool">
              <strong>{tool.name}</strong>
              <span className={fine ? 'found' : 'not-found'}>
                <Icon name={fine ? 'done' : 'caution'} size={18} />
                {fine
                  ? tool.version
                    ? `Found, ${tool.version}`
                    : 'Ready'
                  : tool.id === 'claude'
                    ? 'Not found'
                    : tool.status}
              </span>
              {!fine && (
                <button
                  type="button"
                  className="button outline layered"
                  disabled={asking}
                  onClick={check}
                >
                  Check again
                </button>
              )}
              {!fine && tool.fix && (
                <div className="tool-fix">
                  <p className="hint">{before[tool.id](tool.found)}</p>
                  <RunThis command={tool.fix} />
                </div>
              )}
            </li>
          );
        })}
      </ul>
      {error && (
        <div className="actions">
          <p role="alert" className="action-error">
            {error}
          </p>
          <button type="button" className="button outline layered" onClick={check}>
            Check again
          </button>
        </div>
      )}
    </Page>
  );
}

function SignIn({ step, onBack, onNext }: StepProps) {
  // null while asking
  const [signIn, setSignIn] = useState<{ why: string | null } | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [keySaved, setKeySaved] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  const check = () => {
    setSignIn(null);
    checkSignIn().then(
      () => setSignIn({ why: null }),
      (reason) => setSignIn({ why: String(reason) }),
    );
  };
  useEffect(() => {
    check();
    readSettings().then(
      (page) => setSettings(page.settings),
      (reason) => setError(String(reason)),
    );
    apiKeySaved().then(setKeySaved, (reason) => setError(String(reason)));
  }, []);
  const matches = signIn !== null && signIn.why === null;
  const plan = settings?.billing !== 'credits';
  const change = (part: Partial<Settings>) => {
    if (!settings) return;
    setError(null);
    saveSettings({ ...settings, ...part }).then(setSettings, (reason) => setError(String(reason)));
  };
  const blocked = plan
    ? !signIn
      ? 'Checking'
      : matches
        ? null
        : 'The sign-in has to match first'
    : keySaved
      ? null
      : 'Save your API key first';
  return (
    <Page
      step={step}
      title="Check your sign-in"
      intro="Agents run on your claude.ai plan, or on API credits you pay for in advance. You can change this later in Settings."
      blocked={blocked}
      onBack={onBack}
      onNext={onNext}
    >
      <div className="setup-group">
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
              aria-pressed={settings?.billing === choice.billing}
              disabled={!settings}
              onClick={() => change({ billing: choice.billing })}
            >
              {choice.label}
            </button>
          ))}
        </div>
        {plan ? (
          <>
            <dl className="setup-facts">
              <dt>Agents use</dt>
              <dd>
                <strong>Your claude.ai plan</strong>
              </dd>
              <dt>Signed in with</dt>
              <dd>
                <strong>
                  {!signIn ? 'Checking' : matches ? 'Your claude.ai plan' : 'No plan'}
                </strong>
              </dd>
            </dl>
            {matches && (
              <p className="found">
                <Icon name="done" size={18} />
                They match
              </p>
            )}
            {signIn?.why && (
              <>
                <p role="alert" className="not-found">
                  <Icon name="caution" size={18} />
                  {signIn.why}. Run this, then check again.
                </p>
                <RunThis command={SIGN_IN} />
                <button type="button" className="button outline layered" onClick={check}>
                  Check again
                </button>
              </>
            )}
            <label className="tick">
              <input
                type="checkbox"
                checked={settings?.credits_off ?? false}
                disabled={!settings}
                onChange={(event) => change({ credits_off: event.target.checked })}
              />
              <span>
                <strong>Usage credits are off in claude.ai</strong>
                <span className="hint">
                  The app can't check this. Have a look and tick it yourself.
                </span>
              </span>
            </label>
          </>
        ) : (
          <ApiKey
            saved={keySaved}
            onSaved={() => setKeySaved(true)}
            onRemoved={(without) => {
              setKeySaved(false);
              setSettings(without);
            }}
          />
        )}
        {error && (
          <p role="alert" className="action-error">
            {error}
          </p>
        )}
      </div>
    </Page>
  );
}

interface Choices {
  atLogin: boolean;
  quickAdd: boolean;
}

interface StartupProps extends StepProps {
  choices: Choices;
  onChoose: (choices: Choices) => void;
}

/** Both are on to begin with, and nothing is changed before Continue. */
function Startup({ step, choices, onChoose, onBack, onNext }: StartupProps) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const apply = async () => {
    setBusy(true);
    setError(null);
    try {
      await setStartAtLogin(choices.atLogin);
      const page = await readSettings();
      await saveSettings({ ...page.settings, quick_add: choices.quickAdd });
      onNext();
    } catch (reason) {
      setError(String(reason));
      setBusy(false);
    }
  };
  return (
    <Page
      step={step}
      title="Starting up"
      intro="The app lives in the tray. Closing the window only hides it."
      blocked={busy ? 'Saving' : null}
      onBack={onBack}
      onNext={() => void apply()}
    >
      <div className="setup-group">
        <Switch
          name="Start at login"
          hint="So queued tasks keep moving"
          on={choices.atLogin}
          onChange={(atLogin) => onChoose({ ...choices, atLogin })}
        />
        <Switch
          name="Quick add from anywhere"
          hint="Ctrl + Shift + D opens a new task"
          on={choices.quickAdd}
          onChange={(quickAdd) => onChoose({ ...choices, quickAdd })}
        />
        {error && (
          <p role="alert" className="action-error">
            {error}
          </p>
        )}
      </div>
    </Page>
  );
}

interface FirstProjectProps extends StepProps {
  added: Found | null;
  onAdded: (found: Found) => void;
}

function FirstProject({ step, added, onAdded, onBack, onNext }: FirstProjectProps) {
  const [pending, setPending] = useState(false);
  return (
    <Page
      step={step}
      title="Add your first project"
      intro="Optional. You can add projects at any time."
      action={added ? 'Open Big Pace' : 'Skip and open Big Pace'}
      aside={!added && pending}
      onBack={onBack}
      onNext={onNext}
    >
      {added ? (
        <div className="setup-group">
          <dl className="setup-facts">
            <dt>Folder</dt>
            <dd>
              <code>{added.repo}</code>
            </dd>
            <dt>GitHub repo</dt>
            <dd>{added.github ? <code>{added.github}</code> : 'None'}</dd>
            <dt>Test command</dt>
            <dd>
              <code>{added.checks.test}</code>
            </dd>
          </dl>
          <p role="status" className="found">
            <Icon name="done" size={18} />
            Project added
          </p>
        </div>
      ) : (
        <div className="project setup-form">
          <AddProjectForm onPending={setPending} onAdded={(_, found) => onAdded(found)} />
        </div>
      )}
    </Page>
  );
}

export function Setup({ onDone }: { onDone: () => void }) {
  const [step, setStep] = useState(0);
  const [choices, setChoices] = useState<Choices>({ atLogin: true, quickAdd: true });
  const [added, setAdded] = useState<Found | null>(null);
  const [error, setError] = useState<string | null>(null);
  const back = () => setStep(step - 1);
  const next = () => setStep(step + 1);
  const finish = () => finishSetup().then(onDone, (reason) => setError(String(reason)));
  return (
    <div className="setup">
      <div className="setup-steps">
        <span className="setup-title">Set up Big Pace</span>
        <ol>
          {steps.map((name, at) => (
            <li
              key={name}
              className={at < step ? 'finished' : undefined}
              aria-current={at === step ? 'step' : undefined}
            >
              <span className="step-mark">
                {at < step ? <Icon name="done" size={16} /> : at + 1}
              </span>
              {name}
            </li>
          ))}
        </ol>
        {error && (
          <p role="alert" className="action-error">
            {error}
          </p>
        )}
      </div>
      {step === 0 && <Tools step={step} onNext={next} />}
      {step === 1 && <SignIn step={step} onBack={back} onNext={next} />}
      {step === 2 && (
        <Startup step={step} choices={choices} onChoose={setChoices} onBack={back} onNext={next} />
      )}
      {step === 3 && (
        <FirstProject
          step={step}
          added={added}
          onAdded={setAdded}
          onBack={back}
          onNext={() => void finish()}
        />
      )}
    </div>
  );
}
