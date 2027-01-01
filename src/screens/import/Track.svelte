<script lang="ts">
  import { text } from '../../lib/text'
  import type { KindRule } from '../../lib/types'

  /** A line with one stop for each rule. Click a stop, drag to it, or use the arrows, Home and
   *  End. A drag only shows where it would end and picks on release. */
  interface Props {
    label: string
    stops: KindRule[]
    /** `null` when the rows below differ. */
    value: KindRule | null
    names: Record<KindRule, string>
    describedby?: string
    onpick: (rule: KindRule) => void
    /** The stop under the pointer or with the focus. */
    onpoint: (rule: KindRule) => void
  }
  let { label, stops, value, names, describedby, onpick, onpoint }: Props = $props()

  const THRESHOLD = 5
  let track: HTMLElement
  let drag: { pointer: number; x: number; started: boolean; over: AbortController } | null = null
  /** The stop that a release would pick. */
  let preview = $state<number | null>(null)
  /** The release of a drag can be followed by a click of its own. Any new press ends that. */
  let skipClick = false

  function pick(at: number) {
    const stop = track.children[at] as HTMLElement
    onpick(stops[at]!)
    onpoint(stops[at]!)
    stop.focus({ preventScroll: true })
    stop.scrollIntoView?.({ block: 'nearest' })
  }
  function stopAt(x: number) {
    const box = track.getBoundingClientRect()
    const at = Math.floor(((x - box.left) * stops.length) / box.width)
    return Math.max(0, Math.min(stops.length - 1, at))
  }
  function end() {
    if (!drag) return
    skipClick = drag.started
    drag.over.abort()
    drag = null
    preview = null
  }
  $effect(() => end)

  function onpointerdown(event: PointerEvent) {
    if (drag) return
    skipClick = false
    if (event.button !== 0) return
    const over = new AbortController()
    drag = { pointer: event.pointerId, x: event.clientX, started: false, over }
    const { signal } = over
    // A fast pointer can be beside the track before its first move is heard.
    addEventListener('pointermove', move, { signal })
    addEventListener('pointerup', release, { signal })
    addEventListener('pointercancel', end, { signal })
    addEventListener('blur', end, { signal })
    // Before the page, where Escape goes a step back.
    addEventListener(
      'keydown',
      (key) => {
        if (key.key !== 'Escape' || !drag?.started) return
        key.preventDefault()
        key.stopPropagation()
        end()
      },
      { signal, capture: true },
    )
  }
  function move(event: PointerEvent) {
    if (drag?.pointer !== event.pointerId) return
    if (!drag.started) {
      if (Math.abs(event.clientX - drag.x) < THRESHOLD) return
      // A finger starts out captured by its stop, which now loses it to the track.
      track.setPointerCapture(event.pointerId)
      drag.started = true
    }
    preview = stopAt(event.clientX)
    onpoint(stops[preview]!)
  }
  function release(event: PointerEvent) {
    if (drag?.pointer !== event.pointerId) return
    const { started } = drag
    end()
    if (started) pick(stopAt(event.clientX))
  }
  function onclickcapture(event: MouseEvent) {
    // A click of the keyboard has no detail.
    if (skipClick && event.detail) event.stopPropagation()
    skipClick = false
  }
  function onkeydown(event: KeyboardEvent) {
    const at = [...track.children].indexOf(event.target as Element)
    const last = stops.length - 1
    const to = {
      ArrowLeft: at - 1,
      ArrowUp: at - 1,
      ArrowRight: at + 1,
      ArrowDown: at + 1,
      Home: 0,
      End: last,
    }[event.key]
    if (to === undefined || event.ctrlKey || event.metaKey || event.altKey) return
    event.preventDefault()
    pick(Math.max(0, Math.min(last, to)))
  }
</script>

<!-- svelte-ignore a11y_interactive_supports_focus, a11y_click_events_have_key_events -->
<div
  class={['track', { dragging: preview !== null }]}
  role="radiogroup"
  aria-label={label}
  aria-describedby={describedby}
  style:--n={stops.length}
  bind:this={track}
  {onpointerdown}
  onlostpointercapture={(event) => event.target === track && end()}
  {onclickcapture}
  {onkeydown}
>
  {#each stops as stop, i (stop)}
    <button
      type="button"
      role="radio"
      data-rule={stop}
      class={{ preview: preview === i }}
      aria-label={names[stop]}
      aria-checked={value === stop}
      title="{label} · {names[stop]}"
      tabindex={value === stop || (value === null && i === 0) ? 0 : -1}
      onclick={() => pick(i)}
      onfocus={() => onpoint(stop)}
      onpointerenter={() => preview === null && onpoint(stop)}
    ></button>
  {/each}
</div>
<span class="words">{value ? names[value] : text.import.mixed}</span>

<style>
  .track {
    position: relative;
    display: grid;
    grid-template-columns: repeat(var(--n), 1fr);
    align-items: center;
    height: 40px;
    cursor: pointer;
    /* The page still scrolls up and down under a finger. */
    touch-action: pan-y;
    user-select: none;
  }
  .track::before {
    content: '';
    position: absolute;
    inset-inline: calc(50% / var(--n));
    top: calc(50% - 1.5px);
    height: 3px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--field) 58%, var(--bg));
  }
  button {
    position: relative;
    display: grid;
    place-items: center;
    min-height: 38px;
    padding: 0;
    outline-offset: -2px;
    touch-action: pan-y;
  }
  button::before {
    content: '';
    box-sizing: content-box;
    width: 9px;
    height: 9px;
    border: 2px solid var(--bg);
    border-radius: 50%;
    background: var(--field);
  }
  button:hover {
    background: none;
  }
  button:hover::before,
  button.preview::before {
    background: var(--ink);
    box-shadow: 0 0 0 2px var(--ink);
  }
  button[aria-checked='true']::before {
    width: 11px;
    height: 11px;
    border-width: 3px;
    background: var(--ink);
    box-shadow:
      0 0 0 2px var(--ink),
      0 0 0 6px color-mix(in srgb, var(--ink) 12%, transparent);
  }
  .dragging button.preview::before {
    width: 15px;
    height: 15px;
  }
  .dragging button[aria-checked='true']:not(.preview)::before {
    width: 10px;
    height: 10px;
    box-shadow: none;
    opacity: 0.6;
  }
  .words {
    display: none;
  }
  @media (max-width: 640px) {
    .track {
      height: 36px;
    }
    button {
      min-height: 35px;
    }
    .words {
      display: block;
      margin-top: -3px;
      padding-bottom: 7px;
      font-size: 11.5px;
      line-height: 1;
      text-align: center;
      color: var(--muted);
    }
  }
  @media (forced-colors: active) {
    button::before {
      background: ButtonText;
    }
    button[aria-checked='true']::before {
      background: Highlight;
      outline: 2px solid Highlight;
    }
  }
</style>
