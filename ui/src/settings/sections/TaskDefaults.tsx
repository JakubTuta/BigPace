import type { Finish } from '../../api';
import { autoMergeHint, finishes } from '../../shared/finish';
import { Switch } from '../../shared/Switch';
import type { Change } from './change';

interface PickProps {
  name: string;
  hint?: string;
  value: number;
  most: number;
  onChange: (value: number) => void;
}

function Count({ name, hint, value, most, onChange }: PickProps) {
  return (
    <label className="setting">
      <span>
        <span className="switch-name">{name}</span>
        <br />
        {hint && <span className="hint">{hint}</span>}
      </span>
      <select value={value} onChange={(event) => onChange(Number(event.target.value))}>
        {Array.from({ length: most }, (_, index) => (
          <option key={index + 1}>{index + 1}</option>
        ))}
      </select>
    </label>
  );
}

export function TaskDefaults({ values, change }: Change) {
  return (
    <>
      <div className="panel-head">
        <h1>Task defaults</h1>
        <p className="panel-note">Projects and single tasks can override these.</p>
      </div>
      <Switch
        name="Approve the plan"
        hint="Nothing is written until you do"
        on={values.plan_first}
        onChange={(plan_first) => change({ plan_first })}
      />
      <label className="setting">
        <span>
          <span className="switch-name">When a task is done</span>
          <br />
          <span className="hint">Projects can override this</span>
          {values.finish === 'auto_merge' && (
            <>
              <br />
              <span className="hint">{autoMergeHint}</span>
            </>
          )}
        </span>
        <select
          value={values.finish}
          onChange={(event) => change({ finish: event.target.value as Finish })}
        >
          {finishes.map((finish) => (
            <option key={finish.value} value={finish.value}>
              {finish.label}
            </option>
          ))}
        </select>
      </label>
      <Count
        name="Fix rounds"
        hint="Shared by test fixes and review fixes"
        value={values.max_rounds}
        most={5}
        onChange={(max_rounds) => change({ max_rounds })}
      />
      <Switch
        name="Pause the queue on failure"
        hint="Also when you stop a task yourself, or take one over"
        on={values.pause_queue}
        onChange={(pause_queue) => change({ pause_queue })}
      />
      <Switch
        name="Limit parallel tasks"
        hint="Parallel tasks use the 5-hour window faster"
        on={values.limit_parallel}
        onChange={(limit_parallel) => change({ limit_parallel })}
      />
      {values.limit_parallel && (
        <Count
          name="Most tasks at once"
          value={values.parallel}
          most={4}
          onChange={(parallel) => change({ parallel })}
        />
      )}
    </>
  );
}
