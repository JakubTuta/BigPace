import type { Billing } from '../api';

const CHOICES = [
  { billing: 'plan', label: 'claude.ai plan' },
  { billing: 'credits', label: 'API credits' },
] as const;

interface Props {
  /** Undefined while the settings are being read. */
  value: Billing | undefined;
  disabled: (billing: Billing) => boolean;
  onChange: (billing: Billing) => void;
}

/** What agents are paid with, as Settings and first-run setup ask it. */
export function BillingChoice({ value, disabled, onChange }: Props) {
  return (
    <div className="choices" role="group" aria-label="What agents are paid with">
      {CHOICES.map((choice) => (
        <button
          key={choice.billing}
          type="button"
          className="chip layered"
          aria-pressed={value === choice.billing}
          disabled={disabled(choice.billing)}
          onClick={() => onChange(choice.billing)}
        >
          {choice.label}
        </button>
      ))}
    </div>
  );
}
