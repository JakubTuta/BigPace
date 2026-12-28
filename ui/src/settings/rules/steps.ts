import type { RuleStep } from '../../api';

/** The steps a rule can be for. */
export const steps: { value: RuleStep; label: string }[] = [
  { value: 'planning', label: 'Planning' },
  { value: 'writing', label: 'Writing' },
  { value: 'review', label: 'Review' },
  { value: 'chat', label: 'Chat' },
  { value: 'claude_code', label: 'Claude Code' },
];
