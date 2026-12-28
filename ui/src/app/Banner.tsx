import { useState } from 'react';

import { checkSignIn } from '../api';
import { Icon } from '../shared/Icon';

interface Props {
  /** Why agents are blocked. */
  blocked: string | null;
  /** GitHub's command line isn't signed in. */
  signedOut: boolean;
  onFix: () => void;
  onChecked: (message: string) => void;
  onSignedIn: () => void;
}

/** The one thing wrong with the whole app, the worst first. */
export function Banner({ blocked, signedOut, onFix, onChecked, onSignedIn }: Props) {
  const [checking, setChecking] = useState(false);
  if (!blocked && !signedOut) return null;

  const check = () => {
    setChecking(true);
    checkSignIn()
      .then(
        () => onChecked('The sign-in is fine. Press Try again on the blocked task.'),
        (reason) => onChecked(String(reason)),
      )
      .finally(() => setChecking(false));
  };

  return (
    <div role="alert" className="banner">
      <span className="state-needs">
        <Icon name="needs" />
      </span>
      {blocked ? (
        <>
          <p>
            <strong>Agents are blocked.</strong>
            {blocked}
          </p>
          <button type="button" className="button quiet layered" onClick={onFix}>
            How to fix
          </button>
          <button type="button" className="button quiet layered" disabled={checking} onClick={check}>
            Re-check
          </button>
        </>
      ) : (
        <>
          <p>
            <strong>GitHub CLI isn't signed in.</strong>
            Run <code>gh auth login</code> in a terminal.
          </p>
          <button type="button" className="button quiet layered" onClick={onSignedIn}>
            Re-check
          </button>
        </>
      )}
    </div>
  );
}
