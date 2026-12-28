import { useState } from 'react';

import type { Found } from '../api';
import { AddProjectForm } from '../projects/AddProject';
import { Icon } from '../shared/Icon';
import { Page, type StepProps } from './Page';

interface FirstProjectProps extends StepProps {
  added: Found | null;
  onAdded: (found: Found) => void;
}

export function FirstProjectStep({ step, added, onAdded, onBack, onNext }: FirstProjectProps) {
  const [pending, setPending] = useState(false);
  return (
    <Page
      step={step}
      title="Add your first project"
      intro="Optional. You can add projects at any time."
      action={added ? 'Open Big Pace' : 'Skip and open Big Pace'}
      aside={!added && pending}
      onBack={onBack}
      onNext={onNext}
    >
      {added ? (
        <div className="setup-group">
          <dl className="setup-facts">
            <dt>Folder</dt>
            <dd>
              <code>{added.repo}</code>
            </dd>
            <dt>GitHub repo</dt>
            <dd>{added.github ? <code>{added.github}</code> : 'None'}</dd>
            <dt>Test command</dt>
            <dd>
              <code>{added.checks.test}</code>
            </dd>
          </dl>
          <p role="status" className="found">
            <Icon name="done" size={18} />
            Project added
          </p>
        </div>
      ) : (
        <div className="project setup-form">
          <AddProjectForm onPending={setPending} onAdded={(_, found) => onAdded(found)} />
        </div>
      )}
    </Page>
  );
}
