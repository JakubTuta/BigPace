import { useEffect, useRef, type ReactNode } from 'react';

interface Props {
  open: boolean;
  /** The id of the dialog's title. */
  labelledBy: string;
  className: string;
  onClose: () => void;
  children: ReactNode;
}

/**
 * A dialog over a dimmed window. The browser's own keeps the focus inside and gives it back.
 * Its content stays when it closes, so that a half-filled form is still there.
 */
export function Dialog({ open, labelledBy, className, onClose, children }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
      dialog.querySelector<HTMLElement>('[data-focus]')?.focus();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);
  return (
    <dialog
      ref={ref}
      className={`dialog ${className}`}
      aria-labelledby={labelledBy}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      // the dialog has no padding, so only the dimmed part around it is the dialog itself
      onMouseDown={(event) => {
        if (event.target === ref.current) onClose();
      }}
    >
      {children}
    </dialog>
  );
}
