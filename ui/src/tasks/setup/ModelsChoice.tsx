import type { Effort, Model, Models, SetupForm } from '../../api';
import { effortNames } from '../../shared/models';
import { Choice } from './Choice';
import { usual, type ChoiceProps } from './values';

const phases: { key: keyof Models; label: string }[] = [
  { key: 'planner', label: 'Plan' },
  { key: 'tester', label: 'Tests' },
  { key: 'implementer', label: 'Implement' },
  { key: 'last_round', label: 'Last round' },
  { key: 'reviewer', label: 'Review' },
];

const models: { value: Model; label: string }[] = [
  { value: 'haiku', label: 'Haiku' },
  { value: 'sonnet', label: 'Sonnet' },
  { value: 'opus', label: 'Opus' },
];

const efforts = Object.entries(effortNames) as [Effort, string][];

export const modelName = (model: Model) => models.find((m) => m.value === model)?.label ?? model;

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

type Props = ChoiceProps & { form: SetupForm; tester: boolean; keepFixing: boolean };

/** A model and an effort for each step the task will have. */
export function ModelsChoice({ values, change, form, tester, keepFixing }: Props) {
  return (
    <Choice
      name="Models"
      wide
      changed={
        !same(values.models, usual(form, values.size).models) ||
        !same(values.efforts, usual(form, values.size).efforts)
      }
    >
      <div className="setup-models">
        {phases
          .filter((phase) => values.plan || phase.key !== 'planner')
          .filter((phase) => tester || phase.key !== 'tester')
          .filter((phase) => keepFixing || phase.key !== 'last_round')
          .map((phase) => (
            <div key={phase.key}>
              <span>{phase.label}</span>
              <select
                aria-label={`${phase.label}: model`}
                value={values.models[phase.key]}
                onChange={(event) =>
                  change({
                    models: { ...values.models, [phase.key]: event.target.value as Model },
                  })
                }
              >
                {models.map((model) => (
                  <option key={model.value} value={model.value}>
                    {model.label}
                  </option>
                ))}
              </select>
              <select
                aria-label={`${phase.label}: effort`}
                value={values.efforts[phase.key]}
                onChange={(event) =>
                  change({
                    efforts: { ...values.efforts, [phase.key]: event.target.value as Effort },
                  })
                }
              >
                {efforts.map(([value, name]) => (
                  <option key={value} value={value}>
                    {name}
                  </option>
                ))}
              </select>
            </div>
          ))}
      </div>
      <p className="hint">Higher effort thinks longer and uses more of your plan.</p>
    </Choice>
  );
}
