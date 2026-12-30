/** Moves the focus to the heading of a new step, so that it is read and Tab goes on from there. */
export function arrive(heading: HTMLElement) {
  heading.tabIndex = -1
  heading.focus()
}

/**
 * Keeps the keyboard and screen readers in place when the button they are on goes away or is
 * switched off for a moment. They go on with the next line of the list, the heading above, or the
 * new screen. Without this they would start again at the top of the window.
 */
export function holdFocus(main: HTMLElement) {
  let last: HTMLElement | null = null
  /** Lines beside `last` and the headings above it, nearest first. */
  let near: HTMLElement[] = []
  /** The long list around `last`, which draws only what is in view. */
  let long: Element | null = null
  let keyboard = false

  function remember({ target }: FocusEvent) {
    last = target as HTMLElement
    keyboard = last.matches(':focus-visible')
    long = last.closest('[role=presentation]')
    const line = last.closest('li')
    const lines = [line?.nextElementSibling, line?.previousElementSibling]
    const above = [...main.querySelectorAll<HTMLElement>('h2, h3, h4')].filter(
      (heading) => heading.compareDocumentPosition(last!) & Node.DOCUMENT_POSITION_FOLLOWING,
    )
    near = [...lines.filter((one) => one instanceof HTMLElement), ...above.reverse()]
  }
  /** A click beside everything leaves the last button on purpose. */
  const forget = () => (last = null)

  function next(): HTMLElement | null | undefined {
    if (last!.isConnected) return last!.matches(':disabled') ? null : last
    // The line only scrolled out of view.
    if (long?.isConnected) return null
    return (
      near.find((one) => one.isConnected) ??
      main.querySelector<HTMLElement>('[role=row][tabindex="0"]') ??
      main.querySelector<HTMLElement>('h2')
    )
  }

  function check() {
    if (!last || document.activeElement !== document.body) return
    const there = next()
    if (!there) return
    if (there.tabIndex < 0) there.tabIndex = -1
    there.focus({ preventScroll: !keyboard })
  }

  const observer = new MutationObserver(check)
  observer.observe(document.body, { subtree: true, childList: true, attributeFilter: ['disabled'] })
  document.addEventListener('focusin', remember)
  document.addEventListener('pointerdown', forget, true)
  return () => {
    observer.disconnect()
    document.removeEventListener('focusin', remember)
    document.removeEventListener('pointerdown', forget, true)
  }
}
