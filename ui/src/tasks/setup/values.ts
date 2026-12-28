// What the setup form holds, and what those choices add up to. Nothing here draws anything.
import type {
  Advance,
  Confirm,
  Efforts,
  Finish,
  Models,
  SetupForm,
  Size,
  When,
} from '../../api';

export type Start = 'now' | 'queue' | 'reset' | 'time';

/** Stands for a queue that doesn't exist yet; no queue can be called this. */
export const NEW_QUEUE = '';

export interface Values {
  criteria: string[];
  size: Size;
  plan: boolean;
  approve: boolean;
  testsFirst: boolean;
  models: Models;
  efforts: Efforts;
  rounds: number;
  finish: Finish;
  start: Start;
  /** An existing queue, or `NEW_QUEUE`. */
  queue: string;
  queueName: string;
  advance: Advance;
  time: string;
}

/** What each group of choices is given. */
export interface ChoiceProps {
  values: Values;
  /** The values the form opened with, to tell what has been changed. */
  first: Values;
  change: (part: Partial<Values>) => void;
}

export function initial(form: SetupForm): Values {
  return {
    criteria: form.done_when.length ? form.done_when : [''],
    size: form.size,
    plan: form.plan,
    approve: form.approve_plan,
    testsFirst: form.tests_first,
    models: form.models,
    efforts: form.efforts,
    rounds: form.max_rounds,
    finish: form.finish,
    start: form.queue ? 'queue' : form.after_reset ? 'reset' : form.time ? 'time' : 'now',
    queue: form.queue ?? form.queues[0]?.name ?? NEW_QUEUE,
    queueName: '',
    advance: 'after_merge',
    time: form.time ?? '18:00',
  };
}

/** "Done when" without the fields left empty. */
export const filledIn = (criteria: string[]) => criteria.map((item) => item.trim()).filter(Boolean);

/** Each size has its usual models and effort; the suggested one keeps what the form opened with. */
export const usual = (form: SetupForm, size: Size) => (size === form.size ? form : form.usual[size]);

/** What the choices mean for the task: what will happen, and what is still missing. */
export function meaning(values: Values, form: SetupForm) {
  // a choice that no longer fits gives way to the first that does
  const finish =
    form.finishes.find((f) => f.value === values.finish && !f.unavailable) ??
    form.finishes.find((f) => !f.unavailable);
  const plan = values.plan;
  // otherwise whoever writes the change writes its tests
  const tester = form.sets_up_tests || (form.has_tests && values.size === 'critical');
  const approve = plan && values.approve;
  const keepFixing = values.rounds > 1;
  const criteria = filledIn(values.criteria);
  const existing = form.queues.find((q) => q.name === values.queue);
  // without a known reset there is a time to pick instead
  const byTime = values.start === 'time' || (values.start === 'reset' && !form.reset);
  const when: When = byTime
    ? { kind: 'at', time: values.time }
    : values.start === 'reset'
      ? { kind: 'after_reset' }
      : values.start === 'queue'
        ? {
            kind: 'queue',
            name: existing?.name ?? values.queueName,
            advance: existing ? null : values.advance,
          }
        : { kind: 'now' };
  const missing = {
    criteria: criteria.length ? null : 'Add at least one. Tests and the review go by these.',
    queue:
      values.start === 'queue' && !existing && !values.queueName.trim() ? 'Name the queue' : null,
    time: byTime && !values.time ? 'Pick a time' : null,
  };
  return { finish, plan, tester, approve, keepFixing, criteria, existing, byTime, when, missing };
}

export type Meaning = ReturnType<typeof meaning>;

/** What is sent to start the task. */
export function confirmation(values: Values, means: Meaning, finish: Finish): Confirm {
  const { criteria, plan, approve, keepFixing, when } = means;
  return {
    done_when: criteria,
    size: values.size,
    plan,
    approve_plan: approve,
    tests_first: values.testsFirst,
    // one attempt is made with the model chosen for implementing
    models: keepFixing
      ? values.models
      : { ...values.models, last_round: values.models.implementer },
    efforts: keepFixing
      ? values.efforts
      : { ...values.efforts, last_round: values.efforts.implementer },
    max_rounds: values.rounds,
    finish,
    start: when,
  };
}

const outcomes: Record<Finish, string> = {
  pull_request: 'opens a PR',
  auto_merge: 'merges when checks pass',
  dev_branch: 'merges into your integration branch',
  keep_branch: 'keeps the branch',
};

/** The choices in one line, under the button. */
export function summary(values: Values, form: SetupForm, means: Meaning) {
  const { finish, plan, approve, keepFixing, existing, byTime } = means;
  const startsWhen = byTime
    ? `Starts at ${values.time}`
    : values.start === 'reset'
      ? `Starts after the reset at ${form.reset}`
      : values.start !== 'queue'
        ? 'Starts now'
        : existing?.last
          ? `Starts after “${existing.last}”`
          : `Starts now, first in ${existing ? `“${existing.name}”` : 'the new queue'}`;
  return [
    startsWhen,
    !plan ? 'no plan step' : approve ? 'you approve the plan' : 'plans first',
    keepFixing ? `up to ${values.rounds} rounds` : 'one attempt',
    finish && outcomes[finish.value],
  ]
    .filter(Boolean)
    .join(' · ');
}
