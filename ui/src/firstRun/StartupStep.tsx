import { useState } from 'react';

import { setStartAtLogin } from '../api';
import { ErrorLine } from '../shared/ErrorLine';
import { Switch } from '../shared/Switch';
import { Page, type StepProps } from './Page';

interface StartupProps extends StepProps {
  atLogin: boolean;
  onChoose: (atLogin: boolean) => void;
}

/** On to begin with, and nothing is changed before Continue. */
export function StartupStep({ step, atLogin, onChoose, onBack, onNext }: StartupProps) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const apply = async () => {
    setBusy(true);
    setError(null);
    try {
      await setStartAtLogin(atLogin);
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
          on={atLogin}
          onChange={onChoose}
        />
        <ErrorLine error={error} />
      </div>
    </Page>
  );
}
