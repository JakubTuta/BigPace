import type { ReactNode } from 'react';

interface Props {
  name: string;
  changed: boolean;
  /** Its fields need the whole width: the name goes above them. */
  wide?: boolean;
  children: ReactNode;
}

/** One choice: its name, and everything there is to set for it. */
export function Choice({ name, changed, wide, children }: Props) {
  return (
    <div className={wide ? 'setup-row wide' : 'setup-row'}>
      <div className="setup-name">
        <h3>{name}</h3>
        {changed && <span>Changed by you</span>}
      </div>
      <div className="setup-fields">{children}</div>
    </div>
  );
}
