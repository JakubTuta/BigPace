// Made-up answers for preview.html, shaped by the same types as the real ones.
import type {
  Asked,
  Detail,
  Overview,
  Project,
  Waits,
  SettingsPage,
  TaskOptions,
} from '../src/api';

const overview: Overview = {
  tasks: [
    {
      id: 7,
      title: 'Send a receipt after a payment',
      project: 'shop',
      group: 'needs',
      icon: 'needs',
      short: 'Approve the plan',
      label: 'Plan ready',
      queue: null,
      time: '4 min',
    },
    {
      id: 8,
      title: 'Show the order history on the account page, newest first',
      project: 'shop',
      group: 'running',
      icon: 'running',
      short: 'Implementing, round 1',
      label: 'Implementing, round 1 of 3',
      queue: null,
      time: '12 min',
    },
    {
      id: 6,
      title: 'Fix the rounding of prices',
      project: 'shop',
      group: 'done',
      icon: 'done',
      short: 'Merged',
      label: 'Merged',
      queue: null,
      time: 'yesterday',
    },
  ],
  projects: [
    { name: 'shop', open: 2 },
    { name: 'blog', open: 0 },
  ],
  queues: [],
  counts: { needs: 1, running: 1, waiting: 0 },
  credits: null,
  usage: { five_hour: 0.34, resets: '17:40', weekly: 0.18, as_of: null },
  blocked: null,
};

const detail: Detail = {
  confirm_setup: false,
  seen: 'plan',
  label: null,
  since: '4 min',
  sentence: 'Read the plan, then approve it or ask for changes.',
  cautions: [],
  card: [{ kind: 'text', heading: 'Plan', text: 'Send a receipt once a payment is confirmed.' }],
  actions: [
    { kind: 'approve', label: 'Approve', ask: null },
    { kind: 'stop', label: 'Stop', ask: null },
  ],
  stage: { finished: 1, current: 1 },
  tabs: [{ id: 'task', title: 'Task', new: false, parts: [], empty: null }],
  opens_on: 'task',
  issue: null,
  comments: false,
  asks_tests: false,
};

const commands = { setup: 'npm ci', test: 'npm test', others: [] };

function project(name: string, lookup: boolean): Project {
  return {
    name,
    repo: `C:\\code\\${name}`,
    base: 'main',
    github: `me/${name}`,
    checks: commands,
    detected: commands,
    sources: { test: 'package.json' },
    finishes: [{ value: 'pull_request', label: 'Open a pull request, I merge', unavailable: null }],
    overrides: { finish: null, plan_first: null, max_rounds: null, risky_paths: [] },
    app: { finish: 'pull_request', plan_first: true, max_rounds: 3 },
    missing: false,
    env_file: null,
    gate: 'tests',
    trusted: false,
    lookup,
    servers: [{ name: 'errors', tools: 1, on: lookup }],
    instructions: lookup
      ? '- Use the components in ui/src before adding one\n- Errors are shown under the control that failed'
      : '',
    memory: lookup
      ? '## Layout\n- Screens are in ui/src, one file each\n- Money is kept in cents\n\n## Traps\n- Run `npm run build` before the tests: they read the built styles'
      : '',
    memory_updated: lookup ? '2026-12-27 18:04' : null,
    branches: ['main'],
    dev_branch: 'dev/me',
  };
}

const when = { on: true, time: '08:30', day: 1 };

const settings: SettingsPage = {
  settings: {
    plan_first: true,
    finish: 'pull_request',
    max_rounds: 3,
    parallel: 2,
    limit_parallel: true,
    pause_queue: true,
    risky_areas: ['Authentication and permissions', 'Payments'],
    doc_sites: ['developer.mozilla.org', 'docs.python.org', 'docs.rs', 'react.dev'],
    mcp_servers: [
      {
        name: 'errors',
        url: 'https://errors.example/mcp',
        token_env: 'ERRORS_TOKEN',
        tools: ['get_error'],
      },
    ],
    instructions: '- Keep functions small\n- Ask before adding a dependency',
    models: { planner: null, tester: null, implementer: 'opus', reviewer: null },
    credits_off: true,
    billing: 'plan',
    switch_at_limit: false,
    notes: { automatic: false, folder: null, daily: when, weekly: when, monthly: when },
  },
  models: ['Setup', 'Planner', 'Tester', 'Implementer', 'Implementer, last round', 'Reviewer'].map(
    (role) => {
      const choice = (model: 'sonnet' | 'opus') => ({ model, effort: 'high' as const });
      return { role, small: choice('sonnet'), normal: choice('sonnet'), critical: choice('opus') };
    },
  ),
  start_at_login: false,
  documents_notes: 'C:\\Users\\me\\Documents\\dev-notes',
  spent: { today: 0, month: 0 },
};

const waits: Waits = {
  needs: [],
  pulls: [
    {
      project: 'shop',
      number: 36,
      title: 'Show prices with their currency',
      draft: false,
      held: ['conflicts with its base branch'],
      task: null,
    },
    {
      project: 'blog',
      number: 12,
      title: 'Add an RSS feed',
      draft: true,
      held: [],
      task: null,
    },
  ],
  reviews: [
    {
      project: 'shop',
      number: 39,
      title: 'Cache the product list',
      author: 'sam',
      drafted: false,
      stale: false,
    },
  ],
  issues: [{ project: 'shop', number: 41, title: 'The search ignores accents' }],
  problems: ['blog: gh is not signed in: run gh auth login'],
};

const options: TaskOptions = {
  projects: [
    { name: 'shop', branches: ['main', 'receipts'], trusted: true },
    { name: 'blog', branches: ['main'], trusted: false },
  ],
};

const asked: Asked[] = [
  {
    id: 2,
    project: 'demo',
    question: 'Where is the login token checked, and what happens when it has expired?',
    answer: [
      'The token is checked in `src/auth/session.ts:42`, on every request.',
      '',
      'When it has expired:',
      '',
      '1. `refresh` is called once (`src/auth/session.ts:58`).',
      '2. If that fails, the person is signed out.',
      '',
      '```ts',
      'if (session.expired()) return refresh(session);',
      '```',
    ].join('\n'),
    files: ['src/auth/session.ts', 'src/auth/refresh.ts'],
    commit: '4fcc819a0c1e',
    looked_up: [],
    unreached: [],
    when: '2026-12-24 10:12',
  },
  {
    id: 1,
    project: 'demo',
    question: 'What would break if the export used UTC?',
    answer: 'Nothing that is tested.',
    files: [],
    commit: '908604c2b7d1',
    looked_up: [],
    unreached: [],
    when: '2026-12-22 16:40',
  },
];

export const answers: Record<string, (args: Record<string, unknown>) => unknown> = {
  setup_needed: () => false,
  refresh_usage: () => null,
  overview: () => overview,
  detail: () => detail,
  see_tab: () => null,
  project_views: () => [project('shop', true), project('blog', false)],
  change_lookup: () => null,
  read_settings: () => settings,
  save_settings: (args) => args.settings,
  api_key_saved: () => false,
  read_today: () => waits,
  server_tools: () => [
    { name: 'get_error', description: 'One error with its stack trace.', reads: true },
    { name: 'search_docs', description: 'Searches the docs.', reads: null },
    { name: 'resolve_error', description: 'Marks an error as resolved.', reads: false },
  ],
  read_review: () => null,
  read_questions: () => asked,
  list_notes: () => [],
  new_task_options: () => options,
};
