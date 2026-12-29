/** Moves the focus to the heading of a new step, so that it is read and Tab goes on from there. */
export function arrive(heading: HTMLElement) {
  heading.tabIndex = -1
  heading.focus()
}
