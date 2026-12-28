import { listen } from '@tauri-apps/api/event';
import { useEffect, useRef, useState } from 'react';

import { quit } from '../api';
import { Dialog } from '../shared/Dialog';

/** What the tray asks of the window: a new task, or whether to quit. */
export function useTray(onNewTask: () => void) {
  const [quitting, setQuitting] = useState<string | null>(null);
  const newTask = useRef(onNewTask);
  newTask.current = onNewTask;
  useEffect(() => {
    const asked = [
      listen('new-task', () => newTask.current()),
      listen<string>('quit-asked', (event) => setQuitting(event.payload)),
    ];
    return () => {
      asked.forEach((stop) => void stop.then((unlisten) => unlisten()));
    };
  }, []);
  return { quitting, keepRunning: () => setQuitting(null) };
}

/** Asks before quitting, saying what would be cut off. */
export function QuitDialog({ quitting, keepRunning }: ReturnType<typeof useTray>) {
  return (
    <Dialog open={quitting !== null} labelledBy="quit" className="quit" onClose={keepRunning}>
      <h2 id="quit">Quit Big Pace?</h2>
      <p>{quitting}</p>
      <div className="actions">
        <button type="button" className="button light" onClick={() => void quit()}>
          Quit
        </button>
        <button type="button" className="button quiet layered" data-focus onClick={keepRunning}>
          Keep running
        </button>
      </div>
    </Dialog>
  );
}
