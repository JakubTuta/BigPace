// How long the agents keep fixing, and where the work goes when they are done.
import type { Finish, FinishOption, SetupForm } from '../../api';
import { autoMergeHint } from '../../shared/finish';
import { Switch } from '../../shared/Switch';
import { Choice } from './Choice';
import type { ChoiceProps } from './values';

export function RoundsChoice({ values, first, change, form }: ChoiceProps & { form: SetupForm }) {
  const keepFixing = values.rounds > 1;
  return (
    <Choice name="Fix rounds" changed={values.rounds !== first.rounds}>
      <Switch
        name="Keep fixing"
        hint={keepFixing ? 'Until tests and review pass' : 'One attempt only'}
        on={keepFixing}
        onChange={(on) => change({ rounds: on ? Math.max(form.max_rounds, 3) : 1 })}
      />
      {keepFixing && (
        <label className="stop-after">
          Stop after
          <select
            value={values.rounds}
            onChange={(event) => change({ rounds: Number(event.target.value) })}
          >
            {[2, 3, 4, 5].map((count) => (
              <option key={count} value={count}>
                {count} rounds
              </option>
            ))}
          </select>
        </label>
      )}
    </Choice>
  );
}

type FinishProps = ChoiceProps & {
  finishes: FinishOption[];
  /** The one that will be used, which may not be the one that was picked. */
  finish: FinishOption | undefined;
};

export function FinishChoice({ values, first, change, finishes, finish }: FinishProps) {
  return (
    <Choice name="When it's done" changed={values.finish !== first.finish}>
      <select
        aria-label="When it's done"
        value={finish?.value ?? ''}
        onChange={(event) => change({ finish: event.target.value as Finish })}
      >
        {finishes.map((f) => (
          <option key={f.value} value={f.value} disabled={f.unavailable !== null}>
            {f.unavailable ? `${f.label} (${f.unavailable})` : f.label}
          </option>
        ))}
      </select>
      {finish?.value === 'auto_merge' && <p className="hint">{autoMergeHint}</p>}
    </Choice>
  );
}
