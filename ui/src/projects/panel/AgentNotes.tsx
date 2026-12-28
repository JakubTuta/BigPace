import { changeInstructions, changeMemory, type Project } from '../../api';
import { Instructions } from '../../shared/Instructions';

/** What this project's agents are told: what you wrote, and what the app keeps. */
export function AgentNotes({
  project,
  onSaved,
}: {
  project: Project;
  onSaved: () => Promise<void>;
}) {
  return (
    <>
      <section className="commands">
        <div>
          <h2>Your instructions</h2>
          <p>
            Told to this project's agents, along with what the repository says and your
            instructions in Settings. "Remember this" on a task adds a line here.
          </p>
        </div>
        <Instructions
          id="project-instructions"
          label="For this project"
          kept={project.instructions}
          onSave={(text) => changeInstructions(project.name, text).then(onSaved)}
        />
      </section>

      <section className="commands">
        <div>
          <h2>What agents remember</h2>
          <p>
            Notes the app keeps about this project from one task to the next. Its agents read them.
            They are rewritten after each task, so you never have to edit them. A rewrite starts
            from what you saved.
          </p>
        </div>
        <Instructions
          id="project-memory"
          label={project.memory_updated ? `Notes, written ${project.memory_updated}` : 'Notes'}
          kept={project.memory}
          placeholder="Nothing yet. The app writes the first notes from the code by itself."
          longest={6000}
          onSave={(text) => changeMemory(project.name, text).then(onSaved)}
        />
      </section>
    </>
  );
}
