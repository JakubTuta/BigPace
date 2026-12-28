import type { Checks, Project } from '../../api';
import { ErrorLine } from '../../shared/ErrorLine';
import { Icon } from '../../shared/Icon';
import {
  CommandField,
  commands,
  ScoutButton,
  ScoutSaid,
  type Run,
  type Scout,
} from '../CommandFields';

/** The commands as the engine would keep them, to tell whether anything changed. */
function tidy(checks: Checks): string {
  return JSON.stringify([
    checks.setup?.trim() || '',
    checks.test.trim(),
    checks.others.map((check) => check.command.trim()).filter(Boolean),
  ]);
}

interface Props {
  project: Project;
  /** The commands as they are in the fields, confirmed or not. */
  draft: Checks;
  runs: Record<string, Run>;
  /** Some command, of any project, is being tried. */
  trying: boolean;
  scout: Scout | undefined;
  onScout: () => void;
  onDraft: (checks: Checks) => void;
  onRun: (slot: string, command: string) => void;
  onConfirm: () => void;
  onUndo: () => void;
  error: string | null;
}

export function TestCommands(props: Props) {
  const { project, draft, runs, trying, onDraft, onRun, onConfirm, onUndo } = props;
  const changed = tidy(draft) !== tidy(project.checks);
  const gated = project.gate === 'tests';
  return (
    <section className="commands">
      <div className="section-head">
        <h2>Test commands</h2>
        {!changed && gated && (
          <span className="state-done confirmed">
            <Icon name="done" size={16} />
            Confirmed
          </span>
        )}
      </div>
      {!gated && (
        <p className="caution-line">
          <Icon name="caution" size={18} />
          {project.gate === 'set_up'
            ? 'No tests yet. The next task sets them up. Its test command becomes the project’s when its pull request is merged. If you keep the branch instead, give the command here.'
            : 'No test gate. Tasks get a warning badge. A test command turns the gate on.'}
        </p>
      )}
      <p>
        {changed
          ? 'Tasks keep using the confirmed commands until you confirm these.'
          : 'Agents run these after every round. An empty field means no such command.'}
      </p>
      {commands(draft, project.detected).map((command) => (
        <CommandField
          key={command.slot}
          command={command}
          source={project.sources[command.name]}
          run={runs[`${project.name}/${command.slot}`]}
          onChange={onDraft}
        >
          <button
            type="button"
            className="button outline layered"
            aria-label={`Run "${command.label}" once`}
            disabled={trying || project.missing || !command.value.trim()}
            onClick={() => onRun(command.slot, command.value)}
          >
            Run once
          </button>
        </CommandField>
      ))}
      <div className="actions">
        {changed && (
          <>
            <button
              type="button"
              className="button light"
              disabled={gated && !draft.test.trim()}
              onClick={onConfirm}
            >
              Confirm commands
            </button>
            <button type="button" className="button quiet layered" onClick={onUndo}>
              Undo changes
            </button>
          </>
        )}
        {!project.missing && <ScoutButton scout={props.scout} onAsk={props.onScout} />}
      </div>
      <ScoutSaid scout={props.scout} />
      <ErrorLine error={props.error} />
    </section>
  );
}
