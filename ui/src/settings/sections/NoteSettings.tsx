import { useState } from 'react';

import { chooseNotesFolder, type NoteTime, type Settings as Values } from '../../api';
import { ErrorLine } from '../../shared/ErrorLine';
import { Switch } from '../../shared/Switch';
import type { Change } from './change';

const weekdays = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];

interface ScheduleProps {
  name: string;
  hint: string;
  when: NoteTime;
  /** What the day can be, where there is one to choose. */
  days?: { value: number; label: string }[];
  onChange: (when: NoteTime) => void;
}

/** One kind of note: whether it writes itself, and when. */
function Schedule({ name, hint, when, days, onChange }: ScheduleProps) {
  // kept here, so that a half-typed time isn't taken back
  const [time, setTime] = useState(when.time);
  return (
    <div className="schedule">
      <Switch name={name} hint={hint} on={when.on} onChange={(on) => onChange({ ...when, on })} />
      {when.on && (
        <div className="schedule-when">
          {days && (
            <select
              aria-label={`Day of the ${name.toLowerCase()} note`}
              value={when.day}
              onChange={(event) => onChange({ ...when, day: Number(event.target.value) })}
            >
              {days.map((day) => (
                <option key={day.value} value={day.value}>
                  {day.label}
                </option>
              ))}
            </select>
          )}
          <input
            type="time"
            aria-label={`Time of the ${name.toLowerCase()} note`}
            value={time}
            onChange={(event) => {
              setTime(event.target.value);
              if (event.target.value) onChange({ ...when, time: event.target.value });
            }}
          />
        </div>
      )}
    </div>
  );
}

export function NoteSettings({ values, change, documents }: Change & { documents: string }) {
  const notes = values.notes;
  const set = (part: Partial<Values['notes']>) => change({ notes: { ...notes, ...part } });
  const [error, setError] = useState<string | null>(null);
  const choose = () => {
    setError(null);
    chooseNotesFolder().then(
      (folder) => folder && set({ folder }),
      (reason) => setError(String(reason)),
    );
  };
  return (
    <>
      <div className="panel-head">
        <h1>Notes</h1>
        <p className="panel-note">
          For your meetings: what's done, what's left and what holds it up. Haiku words them, which
          uses a little of your plan or API credits.
        </p>
      </div>
      <div className="choices" role="group" aria-label="How notes are written">
        {[
          { automatic: false, label: 'Manual' },
          { automatic: true, label: 'Automatic' },
        ].map((choice) => (
          <button
            key={choice.label}
            type="button"
            className="chip layered"
            aria-pressed={notes.automatic === choice.automatic}
            onClick={() => set({ automatic: choice.automatic })}
          >
            {choice.label}
          </button>
        ))}
      </div>
      <p className="hint">
        {notes.automatic
          ? 'Written at these times while Big Pace is running. You can still write one yourself.'
          : 'Written only when you ask, on the Notes page.'}
      </p>
      {notes.automatic && (
        <>
          <Schedule
            name="Daily"
            hint="On workdays"
            when={notes.daily}
            onChange={(daily) => set({ daily })}
          />
          <Schedule
            name="Weekly"
            hint="The last 7 days"
            when={notes.weekly}
            days={weekdays.map((label, index) => ({ value: index + 1, label }))}
            onChange={(weekly) => set({ weekly })}
          />
          <Schedule
            name="Monthly"
            hint="The last month, on this day of the month"
            when={notes.monthly}
            days={Array.from({ length: 28 }, (_, index) => ({
              value: index + 1,
              label: String(index + 1),
            }))}
            onChange={(monthly) => set({ monthly })}
          />
        </>
      )}
      <div>
        <h2>Folder</h2>
        <code className="notes-folder">{notes.folder ?? documents}</code>
      </div>
      <div className="actions">
        <button type="button" className="button outline layered" onClick={choose}>
          Choose folder
        </button>
        {notes.folder && (
          <button type="button" className="button quiet layered" onClick={() => set({ folder: null })}>
            Back to Documents
          </button>
        )}
      </div>
      <ErrorLine error={error} />
    </>
  );
}
