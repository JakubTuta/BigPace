import type { Detail, Row } from '../../api';

const stages = ['Setup', 'Plan', 'Tests', 'Implement', 'Review', 'Merge'];

/** How far the task has come. */
export function Stages({ stage, icon }: { stage: Detail['stage']; icon: Row['icon'] }) {
  const { finished, current } = stage;
  const said =
    current !== null
      ? `Stage ${current + 1} of ${stages.length}: ${stages[current]}`
      : `${finished} of ${stages.length} stages finished`;
  return (
    <ol className="stages" aria-label={said}>
      {stages.map((name, index) => {
        const now = index === current;
        const kind = now ? `current state-${icon}` : index < finished ? 'finished' : '';
        return (
          <li key={name} className={kind} aria-current={now ? 'step' : undefined}>
            <span className="stage-bar" />
            {name}
          </li>
        );
      })}
    </ol>
  );
}
