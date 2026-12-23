/** Text from agents and tasks, shown as text. Backticks mark code. */
export function Words({ text }: { text: string }) {
  return text
    .split(/`([^`\n]+)`/)
    .map((part, index) => (index % 2 ? <code key={index}>{part}</code> : part));
}
