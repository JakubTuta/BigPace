import { useEffect, useRef, useState } from 'react';

import { changeTask, createTask, handOffNew, readTaskOptions, type TaskOptions } from '../api';
import { Criteria } from '../shared/Criteria';
import { Dialog } from '../shared/Dialog';
import { copyHandoff } from '../shared/handoff';
import { Icon } from '../shared/Icon';
import { empty, filled, issueOf, missingFrom, toTask, type Draft, type Seed } from './draft';
import { FormFooter } from './FormFooter';
import { IssueFields } from './IssueFields';
import { WhereFields } from './WhereFields';

interface Props {
  open: boolean;
  /** The project the list is filtered to, to start from. */
  project: string | null;
  /** Set to start from an issue or a task; what was typed otherwise is kept apart. */
  seed: Seed | null;
  onClose: () => void;
  onCreated: (task: { id: number; title: string }, project: string, changed: boolean) => void;
}

export function NewTask({ open, project, seed, onClose, onCreated }: Props) {
  // stays when the dialog closes
  const [own, setOwn] = useState(empty);
  const [quoted, setQuoted] = useState(empty);
  const [used, setUsed] = useState<Seed | null>(null);
  const draft = seed ? quoted : own;
  const setDraft = seed ? setQuoted : setOwn;
  const editing = seed?.mode === 'edit' ? seed : null;
  const issue = issueOf(seed);
  const [projects, setProjects] = useState<TaskOptions['projects']>([]);
  const [tried, setTried] = useState(false);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [added, setAdded] = useState<string | null>(null);
  const title = useRef<HTMLInputElement>(null);

  const change = (part: Partial<Draft>) => setDraft((now) => ({ ...now, ...part }));

  // each seed starts the form afresh, before anything is shown
  if (seed !== used) {
    setUsed(seed);
    setTried(false);
    if (seed) {
      setQuoted(filled(seed));
    }
  }

  useEffect(() => {
    if (!open) return;
    setAdded(null);
    setError(null);
    if (project) {
      setOwn((now) =>
        now.title || now.project === project ? now : { ...now, project, from: '' },
      );
    }
    readTaskOptions().then(
      (options) => setProjects(options.projects),
      (reason) => setError(String(reason)),
    );
  }, [open, project]);

  const chosen = projects.find((option) => option.name === draft.project);
  const starts = !editing && !!chosen?.trusted;
  const missing = missingFrom(draft, !!chosen, issue);
  const shown = (name: keyof typeof missing) => (tried ? missing[name] : null);
  const invalid = (name: keyof typeof missing) =>
    shown(name) ? { 'aria-invalid': true, 'aria-describedby': `${name}-error` } : {};
  const problem = (name: keyof typeof missing) =>
    shown(name) && (
      <p id={`${name}-error`} role="alert" className="field-error">
        {shown(name)}
      </p>
    );

  const fields = (name: string) => toTask(draft, name, issue, seed);

  // what is in the form, for Claude Code: nothing is saved
  const copy = async () => {
    setError(null);
    setAdded(null);
    if (!chosen) return setTried(true);
    try {
      setAdded(await copyHandoff(await handOffNew(fields(chosen.name))));
    } catch (reason) {
      setError(String(reason));
    }
  };

  const send = async (another: boolean) => {
    setTried(true);
    setError(null);
    setAdded(null);
    if (!chosen || Object.values(missing).some(Boolean)) return;
    setSending(true);
    try {
      const task = await (editing
        ? changeTask(editing.id, fields(chosen.name))
        : createTask(fields(chosen.name)));
      setTried(false);
      if (!seed) change({ from: '', title: '', description: '', criteria: [''] });
      if (another) {
        setAdded(`Created "${task.title}"`);
        title.current?.focus();
      } else {
        onClose();
      }
      onCreated(task, chosen.name, !!editing);
    } catch (reason) {
      setError(String(reason));
    }
    setSending(false);
  };

  return (
    <Dialog open={open} labelledBy="new-task" className="new-task form" onClose={onClose}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          void send(false);
        }}
      >
        <header>
          <h2 id="new-task">
            {editing
              ? 'Edit task'
              : seed?.mode === 'copy'
                ? 'Duplicate task'
                : issue
                  ? `New task from issue #${issue.number}`
                  : 'New task'}
          </h2>
          <button type="button" className="icon-button layered" aria-label="Close" onClick={onClose}>
            <Icon name="close" />
          </button>
        </header>
        <div className="fields">
          <div className="fields-column">
            <WhereFields
              draft={draft}
              change={change}
              projects={projects}
              fromIssue={!!issue}
              invalid={invalid('project')}
              problem={problem('project')}
            />
            <div className="field">
              <label htmlFor="title">Title</label>
              <input
                id="title"
                ref={title}
                data-focus
                value={draft.title}
                onChange={(event) => change({ title: event.target.value })}
                {...invalid('title')}
              />
              {problem('title')}
            </div>
            {issue ? (
              <IssueFields draft={draft} issue={issue} change={change} onError={setError} />
            ) : (
              <div className="field">
                <label htmlFor="description">Description</label>
                <textarea
                  id="description"
                  value={draft.description}
                  onChange={(event) => change({ description: event.target.value })}
                  {...invalid('description')}
                />
                {problem('description')}
              </div>
            )}
            <Criteria
              items={draft.criteria}
              onChange={(items) => change({ criteria: items })}
              hint={
                issue &&
                !issue.listed && (
                  <p className="hint">
                    The issue has no "Done when" list. Write one, or leave it for setup to suggest.
                  </p>
                )
              }
              invalid={invalid('criteria')}
              problem={problem('criteria')}
            />
          </div>
        </div>
        <FormFooter
          editing={!!editing}
          seeded={!!seed}
          starts={starts}
          sending={sending}
          added={added}
          error={error}
          onCopy={() => void copy()}
          onAnother={() => void send(true)}
        />
      </form>
    </Dialog>
  );
}
