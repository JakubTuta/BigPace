import type { Settings as Values } from '../../api';

/** What a section is given to show the settings and change them. */
export interface Change {
  values: Values;
  change: (part: Partial<Values>) => void;
}
