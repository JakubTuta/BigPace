import { useEffect, useRef, useState } from 'react';

import { readDetail, type Detail, type Overview } from '../api';

/**
 * The open task's details, read again with every overview. Those read before are kept, so going
 * back to a task shows it at once.
 */
function useDetail(id: number | undefined, overview: Overview | null) {
  const read = useRef(new Map<number, Detail>());
  const [, setTimes] = useState(0);
  const [error, setError] = useState<string | null>(null);
  // the task that has been read since it was opened, and not only remembered
  const [readFor, setReadFor] = useState<number>();
  useEffect(() => setReadFor(undefined), [id]);
  useEffect(() => {
    if (id === undefined) return;
    let stale = false;
    readDetail(id).then(
      (detail) => {
        if (stale) return;
        read.current.set(id, detail);
        setReadFor(id);
        setError(null);
        setTimes((times) => times + 1);
      },
      (reason) => {
        if (!stale) setError(String(reason));
      },
    );
    return () => {
      stale = true;
    };
  }, [id, overview]);
  const detail = id === undefined ? undefined : read.current.get(id);
  return { detail, current: readFor === id, error };
}

/**
 * Which tasks the list shows and which one is open. Held above the pages, so that it is all still
 * there on coming back to Tasks.
 */
export function useTaskSelection(overview: Overview | null) {
  const [chosen, setChosen] = useState<string | null>(null);
  const [picked, setPicked] = useState<number | null>(null);
  const [doneOpen, setDoneOpen] = useState(false);
  const [query, setQuery] = useState('');
  // a task just made, to be opened as soon as the list has it
  const [made, setMade] = useState<number | null>(null);

  const all = overview?.tasks ?? [];
  // a project that has gone can't stay chosen
  const project = overview?.projects.some((p) => p.name === chosen) ? chosen : null;
  const inProject = project ? all.filter((task) => task.project === project) : all;
  const sought = query.trim().toLowerCase();
  const shown = sought
    ? inProject.filter((task) =>
        [task.title, task.project, task.queue ?? '', task.short].some((text) =>
          text.toLowerCase().includes(sought),
        ),
      )
    : inProject;
  // the list is in the order to open them in: needs you first. A search doesn't close what is open.
  const open = inProject.find((task) => task.id === picked) ?? shown[0];

  // once shown, a task stays open when the list changes around it
  const openId = open?.id;
  const { detail, current, error: detailError } = useDetail(openId, overview);
  useEffect(() => {
    if (openId !== undefined) setPicked(openId);
  }, [openId]);
  const arrived = made !== null && all.some((task) => task.id === made);
  useEffect(() => {
    if (!arrived) return;
    setPicked(made);
    setMade(null);
  }, [arrived, made]);

  /** Takes off a filter that would hide the tasks of `into`. */
  const unfilter = (into: string) => {
    if (project !== null && project !== into) setChosen(null);
  };
  /** Opens a task in the list, if the list still has it. */
  const reveal = (id: number) => {
    const task = all.find((one) => one.id === id);
    if (!task) return false;
    unfilter(task.project);
    if (task.group === 'done') setDoneOpen(true);
    setPicked(id);
    return true;
  };

  return {
    all,
    project,
    choose: setChosen,
    query,
    setQuery,
    searching: sought !== '',
    shown,
    open,
    pick: setPicked,
    /** Opens a task just made, as soon as the list has it. */
    openWhenListed: setMade,
    doneOpen,
    setDoneOpen,
    unfilter,
    reveal,
    detail,
    current,
    detailError,
  };
}

export type TaskSelection = ReturnType<typeof useTaskSelection>;
