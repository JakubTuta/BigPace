// The app's screens in an ordinary browser, with made-up data in place of the Rust side: for
// looking at a screen while working on it. `npm run dev`, then open /preview.html. It is no part
// of the built app. `?open=Settings|Documentation` presses those buttons, one after the other.
import { answers } from './data';

let callbacks = 0;

Object.assign(window, {
  __TAURI_INTERNALS__: {
    invoke: async (command: string, args: Record<string, unknown> = {}) => {
      // events never come here
      if (command.startsWith('plugin:')) return 0;
      const answer = answers[command];
      if (!answer) {
        console.warn(`preview: nothing to answer "${command}" with`);
        return null;
      }
      return structuredClone(answer(args));
    },
    transformCallback: () => ++callbacks,
    unregisterCallback: () => {},
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
  },
  __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
});

/** The button that says this: exactly, or else one that starts with it. */
function button(words: string): HTMLElement | undefined {
  const buttons = [...document.querySelectorAll<HTMLElement>('button')];
  const said = (element: HTMLElement) => element.textContent?.trim() ?? '';
  return (
    buttons.find((element) => said(element) === words) ??
    buttons.find((element) => said(element).startsWith(words))
  );
}

async function press(path: string[]) {
  for (const words of path) {
    for (let tries = 0; tries < 100; tries += 1) {
      const found = button(words);
      if (found) {
        found.click();
        break;
      }
      await new Promise((done) => setTimeout(done, 50));
    }
  }
}

void import('../src/main').then(() => {
  const path = new URLSearchParams(location.search).get('open');
  if (path) void press(path.split('|'));
});
