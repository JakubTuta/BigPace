import type { Models, SetupForm, Size } from '../../api';
import { Choice } from './Choice';
import { modelName } from './ModelsChoice';
import { usual, type ChoiceProps } from './values';

const sizes: { value: Size; label: string }[] = [
  { value: 'small', label: 'Small' },
  { value: 'normal', label: 'Normal' },
  { value: 'critical', label: 'Critical' },
];

/** Who does what, in a few words, where the choice is that simple. */
function split(chosen: Models, plan: boolean, tester: boolean) {
  const writes = chosen.implementer;
  const reviews = chosen.reviewer;
  if ((tester && chosen.tester !== writes) || (plan && chosen.planner !== reviews)) return null;
  return { writes: modelName(writes), reviews: modelName(reviews) };
}

function sizeHint(chosen: Models, plan: boolean, tester: boolean) {
  const simple = split(chosen, plan, tester);
  if (!simple) return 'Each size has its usual models and effort.';
  const last = modelName(chosen.last_round);
  const later = last === simple.writes ? '' : `, with ${last} in the last round`;
  const reviews = plan ? 'plans and reviews' : 'reviews';
  return `${simple.reviews} ${reviews}. ${simple.writes} writes${later}.`;
}

type Props = ChoiceProps & { form: SetupForm; tester: boolean };

export function SizeChoice({ values, first, change, form, tester }: Props) {
  return (
    <Choice name="Size" changed={values.size !== first.size}>
      <div role="group" aria-label="Size" className="choices">
        {sizes.map((size) => (
          <button
            key={size.value}
            type="button"
            className="chip layered"
            aria-pressed={values.size === size.value}
            onClick={() =>
              change({
                size: size.value,
                models: usual(form, size.value).models,
                efforts: usual(form, size.value).efforts,
                // what isn't small is planned, unless the plan is switched off again
                ...(size.value !== 'small' && { plan: true }),
              })
            }
          >
            {size.label}
          </button>
        ))}
      </div>
      <p className="hint">{sizeHint(values.models, values.plan, tester)}</p>
    </Choice>
  );
}
