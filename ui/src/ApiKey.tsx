import { useState } from 'react';
import type { FormEvent } from 'react';
import { removeApiKey, saveApiKey } from './api';
import type { Settings } from './api';
import { Icon } from './Icon';

interface Props {
  /** Null while asking the sandbox. */
  saved: boolean | null;
  onSaved: () => void;
  /** With the settings as they are without a key. */
  onRemoved: (settings: Settings) => void;
}

/** The API key that pays with pre-paid credits. It is kept in the sandbox and never shown. */
export function ApiKey({ saved, onSaved, onRemoved }: Props) {
  const [key, setKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [unchecked, setUnchecked] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const ask = <T,>(asked: Promise<T>, then: (answer: T) => void) => {
    setBusy(true);
    setError(null);
    asked.then(then, (reason) => setError(String(reason))).finally(() => setBusy(false));
  };
  const save = (event: FormEvent) => {
    event.preventDefault();
    ask(saveApiKey(key), (checked) => {
      setKey('');
      setUnchecked(!checked);
      onSaved();
    });
  };

  return (
    <div className="api-key">
      <h2 id="api-key-name">API key</h2>
      <p role="status" className={`status ${saved ? 'good' : ''}`}>
        {saved === null && 'Asking the sandbox'}
        {saved === false && 'None saved'}
        {saved && (
          <>
            <Icon name="done" size={16} />
            {unchecked
              ? 'Saved, but Anthropic could not be reached to check it'
              : 'Saved in the sandbox'}
          </>
        )}
      </p>
      <form className="key-form" onSubmit={save}>
        <input
          type="password"
          aria-labelledby="api-key-name"
          autoComplete="off"
          spellCheck={false}
          placeholder={saved ? 'Paste a new key to replace it' : 'sk-ant-api…'}
          value={key}
          onChange={(event) => setKey(event.target.value)}
        />
        <button type="submit" className="button outline layered" disabled={busy || !key.trim()}>
          {busy ? 'Checking' : 'Save key'}
        </button>
        {saved && (
          <button
            type="button"
            className="button quiet layered"
            disabled={busy}
            onClick={() => ask(removeApiKey(), onRemoved)}
          >
            Remove key
          </button>
        )}
      </form>
      <p className="hint">
        Create one in the Claude Console and buy credits there. It stays inside the sandbox, where
        agents' commands can't read it.
      </p>
      {error && (
        <p role="alert" className="action-error">
          {error}
        </p>
      )}
    </div>
  );
}
