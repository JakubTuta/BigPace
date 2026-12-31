// What a new install sees first. The notes folder is not asked for here: it is chosen in
// Settings.
import { useState } from 'react';

import { finishSetup, type Found } from '../api';
import { ErrorLine } from '../shared/ErrorLine';
import { Icon } from '../shared/Icon';
import { FirstProjectStep } from './FirstProjectStep';
import { steps } from './Page';
import { SignInStep } from './SignInStep';
import { StartupStep } from './StartupStep';
import { ToolsStep } from './ToolsStep';

export function Setup({ onDone }: { onDone: () => void }) {
  const [step, setStep] = useState(0);
  const [atLogin, setAtLogin] = useState(true);
  const [shortcut, setShortcut] = useState(true);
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
        <ErrorLine error={error} />
      </div>
      {step === 0 && <ToolsStep step={step} onNext={next} />}
      {step === 1 && <SignInStep step={step} onBack={back} onNext={next} />}
      {step === 2 && (
        <StartupStep
          step={step}
          atLogin={atLogin}
          onAtLogin={setAtLogin}
          shortcut={shortcut}
          onShortcut={setShortcut}
          onBack={back}
          onNext={next}
        />
      )}
      {step === 3 && (
        <FirstProjectStep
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
