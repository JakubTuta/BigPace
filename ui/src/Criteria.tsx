import type { ReactNode } from 'react';

import { Icon } from './Icon';

interface Props {
  items: string[];
  onChange: (items: string[]) => void;
  /** Said above the fields. */
  hint?: ReactNode;
  /** What makes the first field marked as wrong. */
  invalid?: Record<string, unknown>;
  problem?: ReactNode;
}

/** The "Done when" fields: at least one, each removable once there are more. */
export function Criteria({ items, onChange, hint, invalid, problem }: Props) {
  return (
    <fieldset className="field">
      <legend>Done when</legend>
      {hint}
      {items.map((item, index) => (
        <div key={index} className="criterion-field">
          <input
            aria-label={`Done when, ${index + 1}`}
            value={item}
            onChange={(event) =>
              onChange(items.map((old, at) => (at === index ? event.target.value : old)))
            }
            {...(index === 0 ? invalid : {})}
          />
          {items.length > 1 && (
            <button
              type="button"
              className="icon-button layered"
              aria-label={`Remove "Done when" ${index + 1}`}
              onClick={() => onChange(items.filter((_, at) => at !== index))}
            >
              <Icon name="close" />
            </button>
          )}
        </div>
      ))}
      {problem}
      <button
        type="button"
        className="button quiet layered add-another"
        onClick={() => onChange([...items, ''])}
      >
        <Icon name="plus" size={18} />
        Add another
      </button>
    </fieldset>
  );
}
