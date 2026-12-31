import { useState } from 'react';

import { setDesktopShortcut, setStartAtLogin } from '../api';
import { ErrorLine } from '../shared/ErrorLine';
import { Switch } from '../shared/Switch';
import { Page, type StepProps } from './Page';

interface StartupProps extends StepProps {
  atLogin: boolean;
  onAtLogin: (atLogin: boolean) => void;
  shortcut: boolean;
  onShortcut: (shortcut: boolean) => void;
}

/** Both on to begin with, and nothing is changed before Continue. */
export function StartupStep(props: StartupProps) {
  const { step, atLogin, onAtLogin, shortcut, onShortcut, onBack, onNext } = props;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const apply = async () => {
    setBusy(true);
    setError(null);
    try {
      await setStartAtLogin(atLogin);
      await setDesktopShortcut(shortcut);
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
          onChange={onAtLogin}
        />
        <Switch
          name="Desktop shortcut"
          hint="To open the app from your desktop"
          on={shortcut}
          onChange={onShortcut}
        />
        <ErrorLine error={error} />
      </div>
    </Page>
  );
}
