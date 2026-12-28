import { useState } from 'react';

/** A command to run in a terminal, with a button that copies it. */
export function RunThis({ command }: { command: string }) {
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
