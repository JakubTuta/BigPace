import { useState } from 'react';

import {
  scoutProject,
  tryCommand,
  tryScreen,
  type Checks,
  type Project,
  type Screen,
} from '../api';
import { merged, type Run, type Scout } from './CommandFields';
import type { ScreenTry } from './OnScreen';

/**
 * The commands typed and not yet confirmed, and what was tried out: commands run once, the scout
 * and the app on screen. Kept for every project, so that looking at another one loses nothing.
 */
export function useProjectTries() {
  const [drafts, setDrafts] = useState<Record<string, Checks>>({});
  const [runs, setRuns] = useState<Record<string, Run>>({});
  const [scouts, setScouts] = useState<Record<string, Scout>>({});
  const [screens, setScreens] = useState<Record<string, ScreenTry>>({});

  const setDraft = (name: string, checks: Checks) =>
    setDrafts((now) => ({ ...now, [name]: checks }));
  const forget = (name: string) =>
    setDrafts((now) => Object.fromEntries(Object.entries(now).filter(([key]) => key !== name)));

  const runOnce = async (project: Project, slot: string, command: string) => {
    const key = `${project.name}/${slot}`;
    const set = (state: Run['state'], output = '') =>
      setRuns((now) => ({ ...now, [key]: { command, state, output } }));
    set('running');
    const setup = (drafts[project.name] ?? project.checks).setup;
    try {
      const tried = await tryCommand(project.name, {
        setup,
        command: slot === 'setup' ? null : command,
      });
      set(tried.passed ? 'passed' : 'failed', tried.output);
    } catch (reason) {
      set('failed', String(reason));
    }
  };

  const tryOnScreen = async (project: Project, screen: Screen) => {
    const set = (attempt: ScreenTry) =>
      setScreens((now) => ({ ...now, [project.name]: attempt }));
    set({ busy: true });
    try {
      set({ busy: false, tried: await tryScreen(project.name, screen.start, screen.address) });
    } catch (reason) {
      set({ busy: false, error: String(reason) });
    }
  };

  const askScout = async (project: Project) => {
    const set = (scout: Scout) => setScouts((now) => ({ ...now, [project.name]: scout }));
    set({ busy: true });
    try {
      const said = await scoutProject(project.repo, project.base);
      // suggestions only fill the fields: the person still confirms them
      setDrafts((now) => ({
        ...now,
        [project.name]: merged(now[project.name] ?? project.checks, said.checks),
      }));
      set({ busy: false, why: said.why, screen: said.screen });
    } catch (reason) {
      set({ busy: false, error: String(reason) });
    }
  };

  return {
    drafts,
    setDraft,
    forget,
    runs,
    trying: Object.values(runs).some((run) => run.state === 'running'),
    runOnce,
    scouts,
    askScout,
    screens,
    tryOnScreen,
  };
}
