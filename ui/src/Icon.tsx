// The app's icons: 20 × 20 outlines in the current color.
const paths = {
  needs: 'M10 2.8 17.2 10 10 17.2 2.8 10zM10 6.8v3.9M10 13.1v.1',
  running: 'M10 2.8a7.2 7.2 0 1 0 0 14.4 7.2 7.2 0 0 0 0-14.4zM8.5 7.2 12.7 10l-4.2 2.8z',
  waiting: 'M5.5 3h9M5.5 17h9M6.8 3v2.8L10 10l3.2-4.2V3M6.8 17v-2.8L10 10l3.2 4.2V17',
  paused: 'M7 4.5v11M13 4.5v11',
  queued: 'M3.5 5.5h13M3.5 10h13M3.5 14.5h7.5',
  done: 'M4 10.6l4 4 8-9',
  stopped: 'M5 5h10v10H5z',
  close: 'M5 5l10 10M15 5 5 15',
  issue: 'M10 2.8a7.2 7.2 0 1 0 0 14.4 7.2 7.2 0 0 0 0-14.4zM10 9.9v.2',
  review:
    'M2.5 10S5.2 5 10 5s7.5 5 7.5 5-2.7 5-7.5 5-7.5-5-7.5-5zM10 8a2 2 0 1 0 0 4 2 2 0 0 0 0-4z',
  caution: 'M10 3.2 17.5 16.5h-15zM10 8v4M10 14.2v.1',
  plus: 'M10 4v12M4 10h12',
  'chevron-down': 'M5 7.5l5 5 5-5',
  'chevron-up': 'M5 12.5l5-5 5 5',
  'chevron-right': 'M7.5 5l5 5-5 5',
  pull: 'M5.5 3.5a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM5.5 7.5v5M5.5 12.5a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM14.5 12.5a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM14.5 12.5V8c0-1.4-1.1-2.5-2.5-2.5h-1.5M12.5 3l-2.3 2.5L12.5 8',
  'nav-today':
    'M10 6.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7zM10 2.5V4M10 16v1.5M2.5 10H4M16 10h1.5M4.7 4.7l1.1 1.1M14.2 14.2l1.1 1.1M4.7 15.3l1.1-1.1M14.2 5.8l1.1-1.1',
  'nav-tasks': 'M3.5 5.2l1.4 1.4 2.4-2.8M3.5 13.2l1.4 1.4 2.4-2.8M10.5 5.5h6.5M10.5 13.5h6.5',
  'nav-chat': 'M3 4h14v9.5H9.5L6 16.8v-3.3H3z',
  'nav-projects': 'M3 5.5h5l1.6 2H17V16H3z',
  'nav-notes': 'M5 3h7l3.5 3.5V17h-10.5zM12 3v3.5h3.5M7.5 10h5.5M7.5 13.5h5.5',
  'nav-settings': 'M3.5 6.5h7M14.5 6.5h2M3.5 13.5h2M9.5 13.5h7M12.5 4.5v4M7.5 11.5v4',
};

export type IconName = keyof typeof paths;

export function Icon({ name, size = 20 }: { name: IconName; size?: number }) {
  return (
    <svg
      aria-hidden="true"
      className="icon"
      width={size}
      height={size}
      viewBox="0 0 20 20"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={paths[name]} />
    </svg>
  );
}
