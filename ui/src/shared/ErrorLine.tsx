/** Why something that was asked for could not be done. */
export function ErrorLine({ error }: { error: string | null | undefined }) {
  if (!error) return null;
  return (
    <p role="alert" className="action-error">
      {error}
    </p>
  );
}
