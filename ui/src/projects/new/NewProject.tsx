// A new project from an idea: the agent asks what it has to and plans the start, you read the
// plan, and only then does the app make the folder, the repository and the first tasks.
import { useState } from 'react';

import {
  answerNewProject,
  backNewProject,
  chooseParentFolder,
  createNewProject,
  discardNewProject,
  startNewProject,
  stopNewProject,
  type NewProjectChoices,
  type NewProjectForm,
  type NewProjectView,
} from '../../api';
import { ErrorLine } from '../../shared/ErrorLine';
import { Icon } from '../../shared/Icon';
import { Idea } from './Idea';
import { Plan } from './Plan';
import { Questions } from './Questions';
import { nothingTyped, type Typed } from './useNewProject';

interface Props {
  view: NewProjectView | null;
  unread: string | null;
  reload: () => void;
  typed: Typed;
  onTyped: (typed: Typed) => void;
  onClose: () => void;
  onCreated: (name: string) => void;
}

export function NewProject(props: Props) {
  const { view, unread, reload, typed, onTyped } = props;
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  if (!view) {
    return (
      <main className="panel project new-project">
        <ErrorLine error={unread} />
      </main>
    );
  }
  const draft = view.draft;
  const step = draft?.plan ? 3 : draft?.questions?.length ? 2 : 1;

  /** Does `work`, then reads the draft again. */
  const act = (work: () => Promise<void>) => {
    setError(null);
    setBusy(true);
    work()
      .catch((reason) => setError(String(reason)))
      .finally(() => {
        setBusy(false);
        reload();
      });
  };

  const form: NewProjectForm = {
    idea: '',
    name: '',
    parent: view.parent,
    like: null,
    github: true,
    model: 'opus',
    effort: 'medium',
    ...draft?.form,
    ...typed.form,
  };
  const change = (part: Partial<NewProjectForm>) =>
    onTyped({ ...typed, form: { ...typed.form, ...part } });
  // the agent's own choice of each is picked to begin with
  const answers =
    typed.answers ??
    draft?.questions?.map((asked, at) => draft.answers[at] || (asked.answers[0] ?? '')) ??
    [];
  const choices: NewProjectChoices | null = draft?.plan
    ? (typed.choices ?? {
        claude_md: draft.plan.claude_md,
        setup: draft.plan.setup,
        test: draft.plan.test,
        tasks: draft.plan.tasks,
        finish: view.finish,
        trusted: true,
      })
    : null;

  const working = view.running && (
    <p role="status" className="working">
      <span className="state-running">
        <Icon name="running" size={16} />
      </span>
      <span className="working-text">{view.doing ?? 'Getting ready'}</span>
      <button type="button" className="button quiet layered" onClick={() => void stopNewProject()}>
        Stop
      </button>
    </p>
  );
  const problem = (
    <ErrorLine error={error ?? unread ?? (!view.running && draft?.failed ? draft.failed : null)} />
  );
  const back = () =>
    act(async () => {
      await backNewProject();
      onTyped({ ...typed, answers: null, choices: null });
    });

  return (
    <main className="panel project new-project">
      <div className="panel-head">
        <h1>{step === 1 ? 'New project' : draft?.form.name}</h1>
        <p className="hint">
          {step === 1 && 'Step 1 of 3 · your idea'}
          {step === 2 &&
            'Step 2 of 3 · it asks only what changes the plan, three questions at most'}
          {step === 3 && 'Step 3 of 3 · nothing is created until you press the button at the end'}
        </p>
      </div>

      {step === 1 && (
        <Idea
          form={form}
          projects={view.projects}
          disabled={busy || view.running}
          onChange={change}
          onChoose={() =>
            act(async () => {
              const parent = await chooseParentFolder();
              if (parent) change({ parent });
            })
          }
          onNext={() =>
            act(async () => {
              await startNewProject(form);
              onTyped({ ...nothingTyped, form: typed.form });
            })
          }
          onCancel={() =>
            act(async () => {
              if (draft) await discardNewProject();
              onTyped(nothingTyped);
              props.onClose();
            })
          }
        />
      )}

      {step === 2 && draft?.questions && (
        <Questions
          questions={draft.questions}
          answers={answers}
          onAnswers={(said) => onTyped({ ...typed, answers: said })}
          disabled={busy || view.running}
          onNext={() =>
            act(async () => {
              await answerNewProject(answers);
              onTyped({ ...typed, answers, choices: null });
            })
          }
          onBack={back}
        />
      )}

      {step === 3 && draft?.plan && choices && (
        <Plan
          tools={draft.plan.tools}
          form={draft.form}
          choices={choices}
          finishes={view.finishes}
          busy={busy}
          onChange={(part) => onTyped({ ...typed, choices: { ...choices, ...part } })}
          onBack={back}
          onCreate={() =>
            act(async () => {
              const name = await createNewProject(choices);
              onTyped(nothingTyped);
              props.onCreated(name);
            })
          }
        />
      )}

      {working}
      {problem}
    </main>
  );
}
