// The two settings that are a text of your own.
import { saveSettings, type Settings as Values } from '../../api';
import { Instructions } from '../../shared/Instructions';

interface Props {
  values: Values;
  /** The settings as they were kept. */
  onSaved: (settings: Values) => void;
}

export function YourInstructions({ values, onSaved }: Props) {
  return (
    <>
      <div className="panel-head">
        <h1>Your instructions</h1>
        <p className="panel-note">
          Told to the agents of every project, along with what each repository says. A project can
          have more on its own page. They stay on this PC.
        </p>
      </div>
      <Instructions
        id="own-instructions"
        label="For every project"
        kept={values.instructions}
        onSave={(instructions) => saveSettings({ ...values, instructions }).then(onSaved)}
      />
    </>
  );
}

export function StartingPoint({ values, onSaved }: Props) {
  return (
    <>
      <div className="panel-head">
        <h1>Starting point</h1>
        <p className="panel-note">
          How you like to start a project: your rules, the tools you choose and the commands you
          use. New project reads it, so you only have to say what the app should be.
        </p>
      </div>
      <Instructions
        id="starting-point"
        label="For new projects"
        placeholder={
          '- TypeScript with React and Vite\n- npm, and tests with Vitest\n' +
          '- Keep the README short'
        }
        kept={values.starting_point}
        onSave={(starting_point) => saveSettings({ ...values, starting_point }).then(onSaved)}
      />
    </>
  );
}
