import type { Checks, Overrides, Project, Screen } from '../../api';
import { Icon } from '../../shared/Icon';
import { useAttempt } from '../../shared/useAttempt';
import type { Run, Scout } from '../CommandFields';
import { OnScreen, type ScreenTry } from '../OnScreen';
import { Suggested } from '../Suggested';
import { AgentNotes } from './AgentNotes';
import { Branches } from './Branches';
import { EnvFile } from './EnvFile';
import { Lookup } from './Lookup';
import { OwnChoices } from './OwnChoices';
import { RemoveProject } from './RemoveProject';
import { TestCommands } from './TestCommands';
import { Trust } from './Trust';

interface Props {
  project: Project;
  draft: Checks;
  runs: Record<string, Run>;
  /** Some command, of any project, is being tried. */
  trying: boolean;
  onDraft: (checks: Checks) => void;
  onRun: (slot: string, command: string) => void;
  onConfirm: () => Promise<void>;
  onUndo: () => void;
  onOverrides: (overrides: Overrides) => Promise<void>;
  /** Something was saved by a part of the page itself. */
  onSaved: () => Promise<void>;
  /** A suggestion was added or dismissed. */
  onAnswered: (said: string | null) => Promise<void>;
  onRemove: () => Promise<void>;
  scout: Scout | undefined;
  onScout: () => void;
  screenTry: ScreenTry | undefined;
  onTryScreen: (screen: Screen) => void;
}

/** Everything about one project. */
export function ProjectPanel(props: Props) {
  const { project, onSaved } = props;
  const { error, attempt } = useAttempt();

  return (
    <main className="panel project">
      <div className="panel-head">
        <h1>{project.name}</h1>
        <p className="project-where">
          <code>{project.repo}</code>
          {project.github && <code>{project.github}</code>}
          <span>
            Tasks start from <code>{project.base}</code>
          </span>
        </p>
        {project.missing && (
          <p className="caution-line">
            <Icon name="caution" size={18} />
            The folder isn't there.
          </p>
        )}
      </div>

      <Suggested project={project} onAnswered={props.onAnswered} />

      <TestCommands
        project={project}
        draft={props.draft}
        runs={props.runs}
        trying={props.trying}
        scout={props.scout}
        onScout={props.onScout}
        onDraft={props.onDraft}
        onRun={props.onRun}
        onConfirm={() => attempt(props.onConfirm())}
        onUndo={props.onUndo}
        error={error}
      />

      <OnScreen
        key={`${project.name} ${project.screen?.start} ${project.screen?.address}`}
        project={project}
        suggested={props.scout?.screen}
        attempt={props.screenTry}
        onTry={props.onTryScreen}
        onSaved={onSaved}
      />

      <Branches
        key={`${project.base} ${project.dev_branch}`}
        project={project}
        onSaved={onSaved}
      />

      <EnvFile project={project} onSaved={onSaved} />

      <Trust project={project} onSaved={onSaved} />

      <Lookup project={project} onSaved={onSaved} />

      <AgentNotes project={project} onSaved={onSaved} />

      <OwnChoices
        project={project}
        onChange={(part) => attempt(props.onOverrides({ ...project.overrides, ...part }))}
      />

      <RemoveProject name={project.name} onRemove={props.onRemove} />
    </main>
  );
}
