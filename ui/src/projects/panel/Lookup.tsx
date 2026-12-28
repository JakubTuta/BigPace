import { changeLookup, changeServer, type Project } from '../../api';
import { ErrorLine } from '../../shared/ErrorLine';
import { Switch } from '../../shared/Switch';
import { useAttempt } from '../../shared/useAttempt';

/** Whether the project's agents may search the web and read documentation. */
export function Lookup({ project, onSaved }: { project: Project; onSaved: () => Promise<void> }) {
  const { error, attempt } = useAttempt();
  const save = (saved: Promise<void>) => attempt(saved.then(onSaved));
  return (
    <section className="commands">
      <div>
        <h2>Looking things up</h2>
        <p>
          Their searches and questions leave this PC. Think before turning this on for company
          code. Commands in the sandbox stay offline unless you trust the project.
        </p>
      </div>
      <Switch
        name="Let agents look things up"
        hint="Web search, library documentation from Context7, and pages of the sites in Settings."
        on={project.lookup}
        onChange={(on) => save(changeLookup(project.name, on))}
      />
      {project.servers.map((server) => (
        <Switch
          key={server.name}
          name={`Let agents use ${server.name}`}
          hint={
            server.tools
              ? `A server you connected. Ticked in Settings: ${server.tools} of its tools.`
              : 'No tool of this server is ticked in Settings yet.'
          }
          on={server.on}
          onChange={(on) => save(changeServer(project.name, server.name, on))}
        />
      ))}
      <ErrorLine error={error} />
    </section>
  );
}
