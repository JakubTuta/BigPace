import type { ReactNode } from 'react';

/** `code` and **bold** inside a line. Everything else stays as it is written. */
function inline(text: string): ReactNode[] {
  return text.split(/(`[^`]+`|\*\*[^*]+\*\*)/).map((part, index) => {
    if (/^`[^`]+`$/.test(part)) return <code key={index}>{part.slice(1, -1)}</code>;
    if (/^\*\*[^*]+\*\*$/.test(part)) return <strong key={index}>{part.slice(2, -2)}</strong>;
    return part;
  });
}

interface Item {
  text: string;
  nested: boolean;
}

/**
 * The headings, lists, paragraphs and code of a note or an answer. What agents write is only ever
 * shown as text: nothing in it becomes HTML or a link.
 */
export function Markdown({ text }: { text: string }) {
  const blocks: ReactNode[] = [];
  let items: Item[] = [];
  let numbered = false;
  // the lines of a code block that is open
  let code: string[] | null = null;
  const endList = () => {
    if (items.length === 0) return;
    const List = numbered ? 'ol' : 'ul';
    blocks.push(
      <List key={blocks.length}>
        {items.map((item, index) => (
          <li key={index} className={item.nested ? 'nested' : undefined}>
            {inline(item.text)}
          </li>
        ))}
      </List>,
    );
    items = [];
  };
  const endCode = () => {
    if (code === null) return;
    blocks.push(
      <pre key={blocks.length}>
        <code>{code.join('\n')}</code>
      </pre>,
    );
    code = null;
  };
  for (const line of text.split(/\r?\n/)) {
    if (/^\s*```/.test(line)) {
      if (code === null) {
        endList();
        code = [];
      } else {
        endCode();
      }
      continue;
    }
    if (code !== null) {
      code.push(line);
      continue;
    }
    const item = /^(\s*)(?:([-*])|\d+\.) (.*)$/.exec(line);
    if (item) {
      const nested = item[1].length >= 2;
      // a list of another kind starts its own, unless it is inside this one
      if (!nested && numbered !== !item[2]) endList();
      if (items.length === 0) numbered = !item[2];
      items.push({ text: item[3], nested });
      continue;
    }
    // an indented line goes on with the item above it
    if (items.length > 0 && /^\s{2,}\S/.test(line)) {
      items[items.length - 1].text += ` ${line.trim()}`;
      continue;
    }
    endList();
    const heading = /^(#{1,6}) (.*)$/.exec(line);
    if (heading) {
      const Tag = heading[1].length === 1 ? 'h1' : 'h2';
      blocks.push(<Tag key={blocks.length}>{inline(heading[2])}</Tag>);
    } else if (line.trim()) {
      blocks.push(<p key={blocks.length}>{inline(line)}</p>);
    }
  }
  endList();
  endCode();
  return <article className="note">{blocks}</article>;
}
