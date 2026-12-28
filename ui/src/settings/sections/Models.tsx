import type { Model, OwnModels, SettingsPage } from '../../api';
import { effortNames } from '../../shared/models';
import type { Change } from './change';

/** The steps a model can be chosen for, and the rows of the table each decides. */
const steps: { key: keyof OwnModels; label: string; rows: string[] }[] = [
  { key: 'planner', label: 'Planner', rows: ['Planner'] },
  { key: 'tester', label: 'Tester', rows: ['Tester'] },
  { key: 'implementer', label: 'Implementer', rows: ['Implementer', 'Implementer, last round'] },
  { key: 'reviewer', label: 'Reviewer', rows: ['Reviewer'] },
];

export function Models({ values, change, models }: Change & { models: SettingsPage['models'] }) {
  const own = (role: string) => {
    const step = steps.find((step) => step.rows.includes(role));
    return step ? values.models[step.key] : null;
  };
  return (
    <>
      <div className="panel-head">
        <h1>Models</h1>
        <p className="panel-note">
          Big Pace chooses by the size of a task. A model you choose here is always used for that
          step. You can still change it on a task.
        </p>
      </div>
      <div className="overrides">
        {steps.map((step) => (
          <div key={step.key} className="field">
            <label htmlFor={`model-${step.key}`}>{step.label}</label>
            <select
              id={`model-${step.key}`}
              value={values.models[step.key] ?? ''}
              onChange={(event) =>
                change({
                  models: { ...values.models, [step.key]: (event.target.value || null) as Model | null },
                })
              }
            >
              <option value="">By size</option>
              <option value="haiku">Always Haiku</option>
              <option value="sonnet">Always Sonnet</option>
              <option value="opus">Always Opus</option>
            </select>
          </div>
        ))}
      </div>
      <p className="hint">Opus uses more of your plan's limits than Sonnet.</p>
      <table>
        <thead>
          <tr>
            <td />
            <th scope="col">Small</th>
            <th scope="col">Normal</th>
            <th scope="col">Critical</th>
          </tr>
        </thead>
        <tbody>
          {models.map((row) => (
            <tr key={row.role}>
              <th scope="row">{row.role}</th>
              {[row.small, row.normal, row.critical].map((choice, size) => (
                <td key={size}>
                  <span className="model">{own(row.role) ?? choice.model}</span> ·{' '}
                  {effortNames[choice.effort]}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}
