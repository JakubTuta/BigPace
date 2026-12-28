import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react';

import type { Action } from '../api';

interface Props {
  /** Where the pointer was. */
  at: { x: number; y: number };
  actions: Action[];
  onChoose: (action: Action) => void;
  /** `back` is set when the keyboard should return to where the menu came from. */
  onClose: (back: boolean) => void;
}

/** A task's buttons where it was right-clicked. Choosing one does what the panel's button does. */
export function RowMenu({ at, actions, onChoose, onClose }: Props) {
  const menu = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState(at);

  // kept inside the window
  useLayoutEffect(() => {
    const box = menu.current?.getBoundingClientRect();
    if (!box) return;
    setPlace({
      x: Math.min(at.x, window.innerWidth - box.width - 8),
      y: Math.min(at.y, window.innerHeight - box.height - 8),
    });
    menu.current?.querySelector('button')?.focus();
  }, [at]);

  useEffect(() => {
    const away = (event: MouseEvent) => {
      if (!menu.current?.contains(event.target as Node)) onClose(false);
    };
    const gone = () => onClose(false);
    window.addEventListener('mousedown', away);
    window.addEventListener('resize', gone);
    window.addEventListener('blur', gone);
    return () => {
      window.removeEventListener('mousedown', away);
      window.removeEventListener('resize', gone);
      window.removeEventListener('blur', gone);
    };
  }, [onClose]);

  const keys = (event: KeyboardEvent) => {
    if (event.key === 'Escape' || event.key === 'Tab') {
      event.preventDefault();
      onClose(true);
      return;
    }
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    const items = [...(menu.current?.querySelectorAll('button') ?? [])];
    const now = items.indexOf(document.activeElement as HTMLButtonElement);
    items[(now + step + items.length) % items.length]?.focus();
  };

  return (
    <div
      ref={menu}
      role="menu"
      className="row-menu"
      style={{ left: place.x, top: place.y }}
      onKeyDown={keys}
    >
      {actions.map((action) => (
        <button
          key={action.kind}
          type="button"
          role="menuitem"
          className="layered"
          onClick={() => onChoose(action)}
        >
          {action.label}
        </button>
      ))}
    </div>
  );
}
