import { changeTrusted, type Project } from '../../api';
import { ErrorLine } from '../../shared/ErrorLine';
import { Switch } from '../../shared/Switch';
import { useAttempt } from '../../shared/useAttempt';

/** Whether the project's tasks run without waiting for the person. */
export function Trust({ project, onSaved }: { project: Project; onSaved: () => Promise<void> }) {
  const { error, attempt } = useAttempt();
  return (
    <section className="commands">
      <div>
        <h2>Trust</h2>
        <p>
          For a project whose code, issues and teammates you trust. Agents still work only in the
          sandbox: they can't see your Windows files, logins or other projects, and they never
          push. With the internet open to them, code from this project can leave this PC.
        </p>
      </div>
      <Switch
        name="Trust this project"
        hint="Tasks start when you add them, with no setup or plan to confirm. Their commands can reach the internet, each one checked first, and agents can look things up. You are still asked about a Critical task, a risky area, someone else's issue, a question or a failure."
        on={project.trusted}
        onChange={(on) => attempt(changeTrusted(project.name, on).then(onSaved))}
      />
      <ErrorLine error={error} />
    </section>
  );
}
