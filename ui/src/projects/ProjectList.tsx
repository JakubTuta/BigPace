import type { Gate, Project } from '../api';
import { Icon } from '../shared/Icon';
import { moveFocus } from '../shared/moveFocus';

const gateLabel: Record<Gate, string> = {
  tests: 'Tests confirmed',
  set_up: 'No tests yet',
  open: 'No test gate',
};

interface Props {
  projects: Project[];
  /** The one whose page is shown, unless one is being added. */
  current: string | undefined;
  /** How many of a project's tasks are being worked on. */
  running: (name: string) => number;
  onPick: (name: string) => void;
  onNew: () => void;
  onAdd: () => void;
}

export function ProjectList({ projects, current, running, onPick, onNew, onAdd }: Props) {
  return (
    <div className="list-column">
      <div className="task-list project-list" onKeyDown={moveFocus}>
        {projects.map((project) => (
          <button
            key={project.name}
            type="button"
            className="row layered"
            aria-current={current === project.name ? 'true' : undefined}
            onClick={() => onPick(project.name)}
          >
            <span className={project.missing ? 'row-icon caution-icon' : 'row-icon'}>
              <Icon name={project.missing ? 'caution' : 'nav-projects'} />
            </span>
            <span className="row-text">
              <span className="row-title">{project.name}</span>
              <span className="row-meta">
                {project.missing ? 'Folder not found' : gateLabel[project.gate]} ·{' '}
                {running(project.name)} running
                {project.suggestions.length > 0 && ` · ${project.suggestions.length} suggested`}
              </span>
            </span>
          </button>
        ))}
      </div>
      <button type="button" className="button light add-project" onClick={onNew}>
        New project
      </button>
      <button type="button" className="button outline layered add-project" onClick={onAdd}>
        Add project
      </button>
    </div>
  );
}
