import { useEffect, useState } from 'react';

import { checkSystem, type Tool } from '../api';
import { Icon } from '../shared/Icon';
import { Page, type StepProps } from './Page';
import { RunThis } from './RunThis';

/** What to say above the command that puts a tool right. */
const before: Record<Tool['id'], (found: boolean) => string> = {
  sandbox: () =>
    'It needs WSL2: run "wsl --install" once and restart the PC. Then, in Git Bash in the Big Pace folder:',
  claude: () => 'In Git Bash, in the Big Pace folder:',
  gh: (found) => (found ? 'In a terminal:' : 'In a terminal, then quit and reopen Big Pace:'),
  git: () => 'In a terminal, then quit and reopen Big Pace:',
};

export function ToolsStep({ step, onNext }: StepProps) {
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
