// A picture an agent took: small until it is pressed.
import { useId, useState } from 'react';

import { Dialog } from './Dialog';

export function Picture({ src, name }: { src: string; name: string }) {
  const [open, setOpen] = useState(false);
  const title = useId();
  // "done-2-open-menu" is what the second "Done when" item's picture of the open menu is called
  const caption = name.replace(/^done-\d+-/, '').replace(/[-_]+/g, ' ');
  return (
    <>
      <button
        type="button"
        className="picture layered"
        aria-label={`Show "${caption}" full size`}
        onClick={() => setOpen(true)}
      >
        <img src={src} alt="" />
        <span className="hint">{caption}</span>
      </button>
      <Dialog
        open={open}
        labelledBy={title}
        className="picture-full"
        onClose={() => setOpen(false)}
      >
        <h2 id={title}>{caption}</h2>
        <img src={src} alt={caption} />
        <div className="actions">
          <button
            type="button"
            className="button quiet layered"
            data-focus
            onClick={() => setOpen(false)}
          >
            Close
          </button>
        </div>
      </Dialog>
    </>
  );
}
