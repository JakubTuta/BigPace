import type { Card, Link } from '../../api';
import { Icon } from '../../shared/Icon';
import { Words } from './Words';

/** What the card shows for the state. The answer box is with the buttons. */
export function CardPiece({ piece, onLink }: { piece: Card; onLink: (link: Link) => void }) {
  switch (piece.kind) {
    case 'agent':
      return (
        <ul className="agent-lines">
          {piece.lines.slice(-3).map((line, index) => (
            <li key={index}>{line.replaceAll('`', '')}</li>
          ))}
        </ul>
      );
    case 'text':
      return (
        <div className="card-part">
          <h3>{piece.heading}</h3>
          <p>
            <Words text={piece.text} />
          </p>
        </div>
      );
    case 'question':
      return (
        <p className="card-question">
          <Words text={piece.text} />
        </p>
      );
    case 'files':
      return (
        <div className="card-part">
          <h3>{piece.heading}</h3>
          <pre className="code-box" tabIndex={0}>
            {piece.files.join('\n')}
          </pre>
        </div>
      );
    case 'command':
      return (
        <div className="card-part">
          <h3>{piece.heading}</h3>
          <pre className="code-box command" tabIndex={0}>
            {piece.command}
          </pre>
        </div>
      );
    case 'links':
      return (
        <div className="card-links">
          {piece.links.map((link) => (
            <button key={link.title} type="button" onClick={() => onLink(link)}>
              <span>
                <strong>{link.title}</strong> <span>{link.note.replaceAll('`', '')}</span>
              </span>
              <Icon name="chevron-down" />
            </button>
          ))}
        </div>
      );
  }
}
