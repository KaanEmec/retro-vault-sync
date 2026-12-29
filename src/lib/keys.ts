/** Whether a key press in the window is free for shortcuts: nobody is typing or answering. */
export function isFree(event: KeyboardEvent): boolean {
  if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return false
  const target = event.target
  if (target instanceof Element && target.closest('input:not([type=checkbox]), select, textarea')) {
    return false
  }
  return !document.querySelector('dialog[open]')
}
