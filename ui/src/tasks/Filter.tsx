import type { Overview } from '../api';

interface Props {
  overview: Overview;
  /** The project shown, or null for all. */
  project: string | null;
  onChoose: (project: string | null) => void;
}

export function Filter({ overview, project, onChoose }: Props) {
  const open = overview.tasks.filter((task) => task.group !== 'done').length;
  const chips = [
    { name: null as string | null, label: 'All', open },
    ...overview.projects.map((p) => ({ name: p.name, label: p.name, open: p.open })),
  ];
  return (
    <div role="group" aria-label="Filter by project" className="chips">
      {chips.map((chip) => (
        <button
          key={chip.name ?? ''}
          type="button"
          className="chip layered"
          aria-pressed={chip.name === project}
          onClick={() => onChoose(chip.name)}
        >
          {chip.label}
          <span className="chip-count">{chip.open}</span>
        </button>
      ))}
    </div>
  );
}
