import { readToday, type Waits } from './api';
import { usePolled } from './polled';

/** What GitHub has waiting: asked once for the whole app. */
export function useWaits(projects: string | undefined) {
  return usePolled<Waits>(projects, readToday, (reason) => ({
    needs: [],
    pulls: [],
    reviews: [],
    issues: [],
    problems: [`what waits on GitHub: ${reason}`],
  }));
}
