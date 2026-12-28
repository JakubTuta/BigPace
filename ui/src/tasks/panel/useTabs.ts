import { useEffect, useState } from 'react';

import { seeTab, type Detail, type Part, type Tab, type TabId } from '../../api';

/** New content in the open tab counts as seen after this long with the window in front. */
const SEEN_AFTER = 5000;

/** When the newest thing in a tab that hasn't been seen came in; 0 when there is nothing. */
const newest = (tab: Tab) =>
  Math.max(0, ...tab.parts.filter((part) => part.new).map((part) => part.changed));

/** Which tab is open, and what in the tabs the person has yet to see. */
export function useTabs(id: number, detail: Detail | undefined, current: boolean) {
  const [selected, setSelected] = useState<TabId | null>(null);
  // what has been looked at here, ahead of the next reading of the task
  const [seen, setSeen] = useState<Partial<Record<TabId, number>>>({});
  const found = detail?.tabs.find((tab) => tab.id === selected);
  const latest = found ? newest(found) : 0;
  const unseen = !!selected && latest > (seen[selected] ?? 0);

  const look = (tab: TabId) => {
    const there = detail?.tabs.find((other) => other.id === tab);
    if (there) setSeen((now) => ({ ...now, [tab]: newest(there) }));
    // if this can't be saved, the tab says "New" again next time, which is no harm
    void seeTab(id, tab).catch(() => {});
  };
  const select = (tab: TabId) => {
    setSelected(tab);
    look(tab);
  };

  // opening a task opens one tab, which counts as looking at it; after that only the person
  // changes the tab
  const opensOn = detail?.opens_on;
  useEffect(() => {
    // a remembered reading may open on a tab the task has since moved past
    if (current && opensOn && selected === null) select(opensOn);
  }, [current, opensOn]);

  useEffect(() => {
    if (!unseen || !selected) return;
    let timer: number | undefined;
    const stop = () => window.clearTimeout(timer);
    const start = () => {
      stop();
      timer = window.setTimeout(() => look(selected), SEEN_AFTER);
    };
    if (document.hasFocus()) start();
    window.addEventListener('focus', start);
    window.addEventListener('blur', stop);
    return () => {
      stop();
      window.removeEventListener('focus', start);
      window.removeEventListener('blur', stop);
    };
  }, [selected, latest, unseen]);

  const isFresh = (tab: TabId, part: Part) => part.new && part.changed > (seen[tab] ?? 0);
  return { selected: selected ?? opensOn ?? 'task', select, isFresh };
}
