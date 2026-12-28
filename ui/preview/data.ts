// Made-up answers for preview.html, shaped by the same types as the real ones.
import type {
  ChatRow,
  ChatView,
  Detail,
  Overview,
  Project,
  Rule,
  RulesPage,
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
  tabs: [
    {
      id: 'task',
      title: 'Task',
      new: false,
      parts: [
        {
          id: 'done_when',
          title: 'Done when',
          summary: '1 of 1 met',
          time: null,
          changed: 0,
          new: false,
          blocks: [
            {
              kind: 'criteria',
              criteria: [
                {
                  text: 'The header links to the new Talks page',
                  met: true,
                  evidence: 'Opened the home page and pressed Talks; the page lists 3 talks.',
                  pictures: ['done-1-home-page', 'done-1-talks'],
                },
              ],
            },
          ],
        },
      ],
      empty: null,
    },
  ],
  opens_on: 'task',
  issue: null,
  comments: false,
  asks_tests: false,
};

/** A stand-in for a picture of a page. */
function drawn(words: string) {
  const svg =
    '<svg xmlns="http://www.w3.org/2000/svg" width="640" height="400">' +
    '<rect width="640" height="400" fill="#f4f1ea"/><rect width="640" height="56" fill="#2b2a4c"/>' +
    `<text x="32" y="140" font-size="40" font-family="sans-serif">${words}</text></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

const commands = { setup: 'npm ci', test: 'npm test', others: [] };

function project(name: string, lookup: boolean): Project {
  return {
    name,
    screen: lookup ? { start: 'npm run dev', address: 'http://localhost:3000' } : null,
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
    suggestions: lookup
      ? [
          {
            id: 1,
            kind: 'check',
            mistake: 'A card used a hex colour instead of a theme colour.',
            title: 'Lint hard-coded colours',
            text: "Add a lint rule that rejects hex colours in .tsx files. Its message says to use the theme's colour classes.",
          },
          {
            id: 2,
            kind: 'rule',
            mistake: 'A second confirm dialog was written beside the one in components/.',
            title: 'Reuse the existing dialog',
            text: 'Before writing a dialog, look in components/ and reuse the one there.',
          },
        ]
      : [],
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
    starting_point: '- TypeScript with React and Vite\n- npm, and tests with Vitest',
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

const chats: ChatRow[] = [
  {
    id: 3,
    project: 'shop',
    title: 'How should receipts be sent?',
    time: 'just now',
    running: true,
    tasks: 0,
    model: 'opus',
    effort: 'medium',
  },
  {
    id: 2,
    project: 'shop',
    title: 'Why is checkout slow on mobile?',
    time: '2 days',
    running: false,
    tasks: 1,
    model: 'sonnet',
    effort: 'high',
  },
];

const chat: ChatView = {
  id: 3,
  project: 'shop',
  title: 'How should receipts be sent?',
  model: 'opus',
  effort: 'medium',
  running: true,
  doing: 'Reading pyproject.toml',
  made: [],
  turns: [
    {
      who: 'you',
      text: "After a payment I want the customer to get a receipt by email. What's the cleanest way to do that here?",
    },
    {
      who: 'agent',
      answer:
        "Payments are confirmed in one place, `payments/confirm.py:48`, and the app already sends mail through `mail/send.py`. Two things to watch:\n\n- The confirm call can arrive twice for one payment, so the receipt has to be sent once only.\n- Mail is sent inside the request today. A slow mail server would slow down checkout.\n\nI'd do it in two steps.",
      looked_up: [],
      unreached: [],
      tasks: [
        {
          title: 'Send mail in the background',
          description: 'Move sending out of the request, with retries when the mail server fails.',
          done_when: ['Confirming a payment returns without waiting for the mail server'],
          task: null,
        },
        {
          title: 'Send a receipt after a payment',
          description: 'Email the customer the amount, date and items once the payment is confirmed.',
          done_when: ['The receipt is sent once, even if the confirmation arrives twice'],
          task: null,
        },
      ],
    },
    { who: 'you', text: 'Could the receipt also be a PDF?' },
  ],
};

/** The New project screens: `?step=2` and `?step=3` show the later steps. */
function newProject() {
  const step = new URLSearchParams(location.search).get('step');
  const draft = step && {
    form: {
      idea: 'A place to keep our family recipes, searched by ingredient.',
      name: 'recipes',
      parent: 'C:\\code',
      like: null,
      github: true,
      model: 'opus',
      effort: 'medium',
    },
    questions: [
      {
        question: 'Who uses it?',
        answers: ['Just our family, with one shared sign-in', 'Each person signs in'],
      },
      {
        question: 'Where should it run?',
        answers: ['A website that works well on a phone', 'A phone app'],
      },
    ],
    answers: ['', ''],
    plan:
      step === '3'
        ? {
            tools: 'TypeScript, React and Vite, a small Node server with SQLite, Vitest.',
            setup: 'npm ci',
            test: 'npm test',
            claude_md: '# recipes\n\nA website for our recipes.\n\n- Every change has tests.',
            tasks: [
              {
                title: 'Set up the app with tests',
                description: 'The frame: server, page, database and one passing test.',
                done_when: ['npm test passes', 'The page opens and says recipes'],
              },
              {
                title: 'Add and read recipes',
                description: 'A form that is quick on a phone, and a page per recipe.',
                done_when: ['A saved recipe is there after a restart'],
              },
            ],
          }
        : null,
    failed: null,
  };
  return {
    draft,
    running: false,
    doing: null,
    parent: 'C:\\code',
    projects: ['shop', 'blog'],
    finishes: [
      { value: 'pull_request', label: 'Open a PR, I merge it', unavailable: null },
      { value: 'keep_branch', label: 'Keep the branch, no PR', unavailable: null },
    ],
    finish: 'pull_request',
  };
}

const rule = (part: Partial<Rule>): Rule => ({
  id: 0,
  name: '',
  description: '',
  text: '',
  on: true,
  when: 'always',
  steps: ['planning', 'writing', 'review', 'chat', 'claude_code'],
  projects: [],
  files: {},
  source: null,
  ...part,
});

const design = 'https://github.com/anthropics/skills/tree/main/skills/frontend-design';

const rulesPage: RulesPage = {
  rules: [
    rule({
      id: 1,
      name: 'Find the cause before fixing a bug',
      description: 'For bug fixes: reproduce it, name the cause, then fix',
      text: 'When the task fixes something broken: reproduce it first.',
      steps: ['planning', 'writing', 'claude_code'],
    }),
    rule({
      id: 2,
      name: 'frontend-design',
      description: 'Visual design when building or reshaping a screen',
      text: 'Choose a direction before writing any markup.',
      when: 'fits',
      projects: ['shop'],
      files: { 'LICENSE.txt': 'the licence' },
      source: design,
    }),
  ],
  suggestions: [
    rule({
      name: 'Short answers',
      description: 'Answers without preamble or recap',
      text: 'Answer in as few words as carry the meaning.',
      steps: ['chat', 'claude_code'],
    }),
  ],
  always_length: 640,
  always_limit: 8000,
  projects: ['shop', 'blog'],
};

export const answers: Record<string, (args: Record<string, unknown>) => unknown> = {
  read_rules: () => rulesPage,
  save_rule: () => rulesPage,
  remove_rule: () => rulesPage,
  read_skill: () => ({ rule: { ...rulesPage.rules[1], id: 0 }, left_out: ['scripts/check.py'] }),
  setup_needed: () => false,
  refresh_usage: () => null,
  overview: () => overview,
  detail: () => detail,
  see_tab: () => null,
  project_views: () => [project('shop', true), project('blog', false)],
  change_screen: () => null,
  try_screen: () => ({ passed: true, output: '', seconds: 183, picture: drawn('Home') }),
  read_picture: (args) => drawn(String(args.name)),
  accept_suggestion: () => 'Added to Rules and skills',
  dismiss_suggestion: () => null,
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
  read_new_project: () => newProject(),
  read_chats: () => chats,
  read_chat: () => chat,
  list_notes: () => [],
  new_task_options: () => options,
};
