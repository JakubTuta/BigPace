import { useEffect, useState } from 'react';

import {
  readSettings,
  saveSettings,
  setStartAtLogin,
  type Settings as Values,
  type SettingsPage,
} from '../api';
import { ErrorLine } from '../shared/ErrorLine';
import { Switch } from '../shared/Switch';
import { Rules } from './rules/Rules';
import { Billing } from './sections/Billing';
import { Models } from './sections/Models';
import { Documentation, RiskyAreas } from './sections/NameLists';
import { NoteSettings } from './sections/NoteSettings';
import { StartingPoint, YourInstructions } from './sections/OwnWords';
import { SystemCheckSection } from './sections/SystemCheckSection';
import { TaskDefaults } from './sections/TaskDefaults';
import { Servers } from './Servers';

const sections = [
  'Billing',
  'Task defaults',
  'Your instructions',
  'Rules and skills',
  'Starting point',
  'Models',
  'Risky areas',
  'Documentation',
  'Connected tools',
  'Notes',
  'App',
  'System check',
] as const;
type Section = (typeof sections)[number];

interface Props {
  shown: boolean;
  /** Open on the system check. */
  fixing: boolean;
  onShown: () => void;
}

/** Stays mounted when hidden, so that it opens on the section last looked at. */
export function Settings({ shown, fixing, onShown }: Props) {
  const [section, setSection] = useState<Section>('Billing');
  // sent here by "How to fix"
  if (fixing && section !== 'System check') setSection('System check');
  useEffect(() => {
    if (fixing) onShown();
  }, [fixing, onShown]);
  const [page, setPage] = useState<SettingsPage | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!shown) return;
    readSettings().then(setPage, (reason) => setError(String(reason)));
  }, [shown]);

  if (!shown) return null;

  /** Takes the settings as they were kept. */
  const replace = (settings: Values) => setPage((now) => now && { ...now, settings });

  // changes save at once; what comes back is what was kept
  const change = (part: Partial<Values>) => {
    if (!page) return;
    const settings = { ...page.settings, ...part };
    setError(null);
    setPage({ ...page, settings });
    saveSettings(settings).then(
      replace,
      (reason) => {
        setError(String(reason));
        replace(page.settings);
      },
    );
  };

  const startAtLogin = (on: boolean) => {
    setError(null);
    setStartAtLogin(on).then(
      (start_at_login) => setPage((now) => now && { ...now, start_at_login }),
      (reason) => setError(String(reason)),
    );
  };

  return (
    <div className="body">
      <nav aria-label="Settings" className="sections">
        {sections.map((name) => (
          <button
            key={name}
            type="button"
            className="section-item layered"
            aria-current={name === section ? 'true' : undefined}
            onClick={() => {
              setError(null);
              setSection(name);
            }}
          >
            {name}
          </button>
        ))}
      </nav>
      <main className="panel settings">
        {page && section === 'Billing' && (
          <Billing
            values={page.settings}
            change={change}
            spent={page.spent}
            replace={replace}
          />
        )}
        {page && section === 'Task defaults' && (
          <TaskDefaults values={page.settings} change={change} />
        )}
        {page && section === 'Your instructions' && (
          <YourInstructions values={page.settings} onSaved={replace} />
        )}
        {section === 'Rules and skills' && <Rules />}
        {page && section === 'Starting point' && (
          <StartingPoint values={page.settings} onSaved={replace} />
        )}
        {page && section === 'Models' && (
          <Models values={page.settings} change={change} models={page.models} />
        )}
        {page && section === 'Risky areas' && (
          <RiskyAreas values={page.settings} change={change} />
        )}
        {page && section === 'Documentation' && (
          <Documentation values={page.settings} change={change} />
        )}
        {page && section === 'Connected tools' && (
          <Servers
            servers={page.settings.mcp_servers}
            onChange={(mcp_servers) => change({ mcp_servers })}
          />
        )}
        {page && section === 'Notes' && (
          <NoteSettings
            values={page.settings}
            change={change}
            documents={page.documents_notes}
          />
        )}
        {page && section === 'App' && (
          <>
            <h1>App</h1>
            <Switch
              name="Start at login"
              hint="The app opens in the tray, and goes on with queued tasks"
              on={page.start_at_login}
              onChange={startAtLogin}
            />
          </>
        )}
        {section === 'System check' && <SystemCheckSection />}
        <ErrorLine error={error} />
      </main>
    </div>
  );
}
