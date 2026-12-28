import { Switch } from '../../shared/Switch';
import { Choice } from './Choice';
import type { ChoiceProps } from './values';

type Props = ChoiceProps & { hasTests: boolean; tester: boolean };

export function PlanChoice({ values, first, change, hasTests, tester }: Props) {
  const plan = values.plan;
  const approve = plan && values.approve;
  return (
    <Choice
      name="Plan"
      changed={
        values.plan !== first.plan ||
        (plan ? values.approve !== first.approve : values.testsFirst !== first.testsFirst)
      }
    >
      <Switch
        name="Write a plan"
        hint={
          plan ? 'A planner reads the code first' : 'Straight to the change, from what setup saw'
        }
        on={plan}
        onChange={(on) => change({ plan: on })}
      />
      {plan ? (
        <Switch
          name="Approve the plan"
          hint={approve ? 'Nothing is written until you do' : 'It is applied as soon as it is written'}
          on={approve}
          onChange={(on) => change({ approve: on })}
        />
      ) : (
        hasTests && (
          <Switch
            name="New tests"
            hint={
              tester
                ? 'A tester writes failing tests before the change'
                : 'The app checks that they fail without the change'
            }
            on={values.testsFirst}
            onChange={(testsFirst) => change({ testsFirst })}
          />
        )
      )}
    </Choice>
  );
}
