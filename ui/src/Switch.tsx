interface Props {
  name: string;
  hint: string;
  on: boolean;
  locked?: boolean;
  onChange: (on: boolean) => void;
}

/** A named on/off choice, with what it means underneath. */
export function Switch({ name, hint, on, locked, onChange }: Props) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      className="switch-row"
      disabled={locked}
      onClick={() => onChange(!on)}
    >
      <span>
        <span className="switch-name">{name}</span>
        <span className="hint">{hint}</span>
      </span>
      <span className="switch" />
    </button>
  );
}
