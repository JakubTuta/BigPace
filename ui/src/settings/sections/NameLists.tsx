// The two settings that are a list of short names.
import { useState, type FormEvent } from 'react';

import { Icon } from '../../shared/Icon';
import type { Change } from './change';

interface NamesProps {
  names: string[];
  /** What the field under the list is called. */
  add: string;
  longest: number;
  onChange: (names: string[]) => void;
}

/** A list of short names that can be added to and taken from. */
function Names({ names, add, longest, onChange }: NamesProps) {
  const [name, setName] = useState('');
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!name.trim()) return;
    onChange([...names, name]);
    setName('');
  };
  return (
    <>
      <ul className="areas">
        {names.map((one) => (
          <li key={one}>
            {one}
            <button
              type="button"
              className="icon-button layered"
              aria-label={`Remove ${one}`}
              onClick={() => onChange(names.filter((other) => other !== one))}
            >
              <Icon name="close" size={16} />
            </button>
          </li>
        ))}
      </ul>
      <form className="field" onSubmit={submit}>
        <label htmlFor="new-name">{add}</label>
        <div className="command-line">
          <input
            id="new-name"
            type="text"
            spellCheck={false}
            maxLength={longest}
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
          <button type="submit" className="button neutral">
            Add
          </button>
        </div>
      </form>
    </>
  );
}

export function RiskyAreas({ values, change }: Change) {
  return (
    <>
      <div className="panel-head">
        <h1>Risky areas</h1>
        <p className="panel-note">A task that touches one of these always waits for you to approve its plan.</p>
      </div>
      <Names
        names={values.risky_areas}
        add="Add an area"
        longest={80}
        onChange={(risky_areas) => change({ risky_areas })}
      />
    </>
  );
}

export function Documentation({ values, change }: Change) {
  return (
    <>
      <div className="panel-head">
        <h1>Documentation</h1>
        <p className="panel-note">
          Where a project lets agents look things up, these are the sites whose pages they can
          read, subdomains included. Add only sites you trust: what an agent reads can mislead it.
        </p>
      </div>
      <Names
        names={values.doc_sites}
        add="Add a site"
        longest={100}
        onChange={(doc_sites) => change({ doc_sites })}
      />
    </>
  );
}
