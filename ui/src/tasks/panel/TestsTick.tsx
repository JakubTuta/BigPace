/** Goes with a change asked of a pull request: the tester then goes first. */
export function TestsTick({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="tick">
      <input type="checkbox" checked={on} onChange={(event) => onChange(event.target.checked)} />
      <span>
        <strong>Tests need to change too</strong>
        <span className="hint">The tester writes or changes them before the implementer starts.</span>
      </span>
    </label>
  );
}
