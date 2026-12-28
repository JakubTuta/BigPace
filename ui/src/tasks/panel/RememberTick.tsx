/** Goes with what you tell the agents of one task, to tell the project's later ones too. */
export function RememberTick({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="tick">
      <input type="checkbox" checked={on} onChange={(event) => onChange(event.target.checked)} />
      <span>
        <strong>Remember this for the project</strong>
        <span className="hint">Later tasks are told it too. The list is on the project's page.</span>
      </span>
    </label>
  );
}
