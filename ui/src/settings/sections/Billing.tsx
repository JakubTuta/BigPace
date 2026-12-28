import { useEffect, useState } from 'react';

import { apiKeySaved, checkSignIn, type Settings as Values, type Spend } from '../../api';
import { ApiKey } from '../../shared/ApiKey';
import { BillingChoice } from '../../shared/BillingChoice';
import { ErrorLine } from '../../shared/ErrorLine';
import { Icon } from '../../shared/Icon';
import type { Change } from './change';

interface BillingProps extends Change {
  spent: Spend;
  /** The settings were changed elsewhere, by removing the key. */
  replace: (settings: Values) => void;
}

export function Billing({ values, change, spent, replace }: BillingProps) {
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
      <BillingChoice
        value={values.billing}
        disabled={(billing) => billing === 'credits' && !keySaved && plan}
        onChange={(billing) => change({ billing })}
      />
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
