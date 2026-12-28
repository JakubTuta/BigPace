import { Icon, type IconName } from '../shared/Icon';

export type Page = 'today' | 'tasks' | 'chat' | 'projects' | 'notes' | 'settings';

const items: { page: Page; label: string; icon: IconName }[] = [
  { page: 'today', label: 'Today', icon: 'nav-today' },
  { page: 'tasks', label: 'Tasks', icon: 'nav-tasks' },
  { page: 'chat', label: 'Chat', icon: 'nav-chat' },
  { page: 'projects', label: 'Projects', icon: 'nav-projects' },
  { page: 'notes', label: 'Notes', icon: 'nav-notes' },
  { page: 'settings', label: 'Settings', icon: 'nav-settings' },
];

export function Menu({ page, onOpen }: { page: Page; onOpen: (page: Page) => void }) {
  return (
    <nav aria-label="Main" className="menu">
      {items.map((item) => (
        <button
          key={item.page}
          type="button"
          className={item.page === 'settings' ? 'menu-item layered last' : 'menu-item layered'}
          aria-current={page === item.page ? 'page' : undefined}
          onClick={() => onOpen(item.page)}
        >
          <Icon name={item.icon} />
          {item.label}
        </button>
      ))}
    </nav>
  );
}
