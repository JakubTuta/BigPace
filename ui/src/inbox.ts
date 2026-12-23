import { readInbox, type Inbox } from './api';
import { usePolled } from './polled';

/** The issues waiting to be made into tasks. */
export function useInbox(projects: string | undefined) {
  const { found, reload } = usePolled<Inbox>(projects, readInbox, (reason) => ({
    issues: [],
    problems: [reason],
  }));
  return { issues: found?.issues ?? [], problems: found?.problems ?? [], reload };
}
