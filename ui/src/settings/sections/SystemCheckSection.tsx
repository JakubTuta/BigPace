import { useEffect, useState } from 'react';

import { checkSystem, type SystemCheck } from '../../api';
import { ErrorLine } from '../../shared/ErrorLine';
import { Icon } from '../../shared/Icon';

export function SystemCheckSection() {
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
