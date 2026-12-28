import { useEffect, useState } from 'react';

import { apiKeySaved, checkSignIn, readSettings, saveSettings, type Settings } from '../api';
import { ApiKey } from '../shared/ApiKey';
import { BillingChoice } from '../shared/BillingChoice';
import { ErrorLine } from '../shared/ErrorLine';
import { Icon } from '../shared/Icon';
import { Page, type StepProps } from './Page';
import { RunThis } from './RunThis';

/** Signs the sandbox in with a claude.ai plan. API credits use a key instead, given in the app. */
const SIGN_IN = 'wsl -d bigpace --cd "~" claude auth login --claudeai';

export function SignInStep({ step, onBack, onNext }: StepProps) {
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
        <BillingChoice
          value={settings?.billing}
          disabled={() => !settings}
          onChange={(billing) => change({ billing })}
        />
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
        <ErrorLine error={error} />
      </div>
    </Page>
  );
}
