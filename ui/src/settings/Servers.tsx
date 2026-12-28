// Settings > Connected tools: remote MCP servers, and which of their tools agents may use.
import { useState, type FormEvent } from 'react';

import { serverTools, type McpServer, type RemoteTool } from '../api';
import { ErrorLine } from '../shared/ErrorLine';

/** What a tool's line says under its name. */
function about(tool: RemoteTool) {
  const first = tool.description.split(/(?<=\.)\s|\n/)[0].slice(0, 160);
  if (tool.reads === false) return `Can change things, so agents never get it. ${first}`;
  if (tool.reads === null) return `Doesn't say whether it only reads. ${first}`;
  return first;
}

interface OneProps {
  server: McpServer;
  onTools: (tools: string[]) => void;
  onRemove: () => void;
}

function Server({ server, onTools, onRemove }: OneProps) {
  // what the server offers, once asked
  const [offered, setOffered] = useState<RemoteTool[] | null>(null);
  const [asking, setAsking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const ask = () => {
    setAsking(true);
    setError(null);
    serverTools(server)
      .then(setOffered, (reason) => setError(String(reason)))
      .finally(() => setAsking(false));
  };
  const tick = (name: string, on: boolean) =>
    onTools(on ? [...server.tools, name] : server.tools.filter((one) => one !== name));
  return (
    <section className="server">
      <div>
        <h2>{server.name}</h2>
        <p className="hint">
          <code>{server.url}</code>
          {server.token_env && (
            <>
              {' '}
              · token from <code>{server.token_env}</code>
            </>
          )}
        </p>
        <p className="hint">
          {server.tools.length
            ? `Agents may use: ${server.tools.join(', ')}`
            : 'No tool is ticked yet, so agents get nothing from it.'}
        </p>
      </div>
      {offered?.map((tool) => (
        <label key={tool.name} className="tick">
          <input
            type="checkbox"
            checked={tool.reads !== false && server.tools.includes(tool.name)}
            disabled={tool.reads === false}
            onChange={(event) => tick(tool.name, event.target.checked)}
          />
          <span>
            <strong>{tool.name}</strong>
            <span className="hint">{about(tool)}</span>
          </span>
        </label>
      ))}
      {offered?.length === 0 && <p className="hint">The server offers no tools.</p>}
      <ErrorLine error={error} />
      <div className="actions">
        <button type="button" className="button neutral" disabled={asking} onClick={ask}>
          {asking ? 'Asking the server…' : offered ? 'Ask again' : 'Choose tools'}
        </button>
        <button type="button" className="button quiet layered" onClick={onRemove}>
          Remove
        </button>
      </div>
    </section>
  );
}

const empty = { name: '', url: '', token_env: '' };

interface Props {
  servers: McpServer[];
  onChange: (servers: McpServer[]) => void;
}

export function Servers({ servers, onChange }: Props) {
  const [typed, setTyped] = useState(empty);
  const field = (name: keyof typeof empty) => ({
    value: typed[name],
    onChange: (event: { target: { value: string } }) =>
      setTyped((now) => ({ ...now, [name]: event.target.value })),
  });
  const add = (event: FormEvent) => {
    event.preventDefault();
    const name = typed.name.trim().toLowerCase();
    const url = typed.url.trim();
    if (!name || !url) return;
    onChange([...servers, { name, url, token_env: typed.token_env.trim() || null, tools: [] }]);
    setTyped(empty);
  };
  return (
    <>
      <div className="panel-head">
        <h1>Connected tools</h1>
        <p className="panel-note">
          Remote MCP servers, such as an issue tracker or an error monitor. Agents use them only in
          the projects you turn them on for, and only the tools you tick.
        </p>
        <p className="panel-note">
          What a server returns may hold text that others wrote. Where a project also lets agents
          look things up, such text could talk one into searching for what it read.
        </p>
      </div>
      {servers.map((server) => (
        <Server
          key={server.name}
          server={server}
          onTools={(tools) =>
            onChange(servers.map((one) => (one.name === server.name ? { ...one, tools } : one)))
          }
          onRemove={() => onChange(servers.filter((one) => one.name !== server.name))}
        />
      ))}
      <form className="server form" onSubmit={add}>
        <h2>Add a server</h2>
        <label className="field">
          <span className="field-label">Name</span>
          <input spellCheck={false} maxLength={20} placeholder="sentry" {...field('name')} />
        </label>
        <label className="field">
          <span className="field-label">Address</span>
          <input spellCheck={false} placeholder="https://…/mcp" {...field('url')} />
        </label>
        <label className="field">
          <span className="field-label">Token variable</span>
          <input spellCheck={false} placeholder="None" {...field('token_env')} />
          <span className="hint">
            The name of an environment variable that holds the token, if the server needs one. The
            token itself is never saved. Restart Big Pace after setting the variable.
          </span>
        </label>
        <div className="actions">
          <button
            type="submit"
            className="button neutral"
            disabled={!typed.name.trim() || !typed.url.trim()}
          >
            Add
          </button>
        </div>
      </form>
    </>
  );
}
