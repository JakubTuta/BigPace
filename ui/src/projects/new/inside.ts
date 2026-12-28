/** `folder` in `parent`, as Windows writes it. */
export function inside(parent: string, folder: string) {
  return `${parent.replace(/[\\/]+$/, '')}\\${folder}`;
}
