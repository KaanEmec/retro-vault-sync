<script lang="ts">
  import type { Snippet } from 'svelte'
  import { text } from '../lib/text'
  import Button from './Button.svelte'

  interface Props {
    title: string
    /** Full width for pictures and tables, or a specific width for a form. */
    wide?: boolean
    width?: number
    /** Focus starts on Close, so that the explanation is read before the choices. */
    closeFirst?: boolean
    /** Close button, Escape and a click beside the dialog. Ask here before a draft gets lost. */
    onclose: () => void
    children: Snippet
    /** Buttons at the end. */
    actions?: Snippet
  }
  let {
    title,
    wide = false,
    width = 480,
    closeFirst = false,
    onclose,
    children,
    actions,
  }: Props = $props()
  const id = $props.id()

  // The browser's own dialog keeps the focus inside. It would give it back too, but by the time it
  // closes it has already left the page.
  function show(dialog: HTMLDialogElement) {
    const before = document.activeElement
    dialog.showModal()
    if (closeFirst) dialog.querySelector<HTMLElement>('.close button')?.focus()
    return () => {
      dialog.close()
      if (before instanceof HTMLElement) before.focus({ preventScroll: true })
    }
  }
  function onkeydown(event: KeyboardEvent) {
    // Keys stay in the innermost dialog.
    event.stopPropagation()
    if (event.key !== 'Escape') return
    event.preventDefault()
    onclose()
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events -->
<dialog
  {@attach show}
  style:--width="{wide ? 980 : width}px"
  aria-labelledby={id}
  {onkeydown}
  oncancel={(event) => {
    event.preventDefault()
    event.stopPropagation()
    onclose()
  }}
  onclick={(event) => event.target === event.currentTarget && onclose()}
>
  <div class="inside">
    <h2 {id}>{title}</h2>
    <div class="content">{@render children()}</div>
    {#if actions}<div class="actions">{@render actions()}</div>{/if}
    <div class="close">
      <Button kind="icon" icon="close" label={text.common.close} onclick={onclose} />
    </div>
  </div>
</dialog>

<style>
  dialog {
    --gutter: clamp(14px, 3vw, 20px);
    width: min(100% - 24px, var(--width));
    max-height: calc(100vh - 24px);
    margin: auto;
    padding: 0;
    color: var(--text);
    background: var(--raised);
    border: 1px solid var(--line);
    border-radius: 12px;
    box-shadow: 0 18px 60px #07132235;
    overflow: auto;
    overscroll-behavior: contain;
  }
  dialog::backdrop {
    background: #08152c55;
  }
  .inside {
    position: relative;
    display: flex;
    flex-direction: column;
    max-height: calc(100vh - 26px);
  }
  h2 {
    flex: none;
    padding: 14px 52px 14px var(--gutter);
    border-bottom: 1px solid var(--line);
    font-size: 18px;
  }
  .content {
    padding: 16px var(--gutter);
    /* A long title and wrapped actions must still leave some space for the body. */
    min-height: 64px;
    overflow: auto;
    scroll-padding-block: 12px;
  }
  .content > :global(p) {
    margin: 14px 0;
  }
  .content > :global(:first-child) {
    margin-top: 0;
  }
  .content > :global(:last-child) {
    margin-bottom: 0;
  }
  .actions {
    flex: none;
    margin-top: 0;
    padding: 12px var(--gutter);
    border-top: 1px solid var(--line);
    background: var(--bar);
  }
  .close {
    position: absolute;
    top: 9px;
    right: 10px;
  }
  @media (max-height: 300px) {
    .inside {
      max-height: none;
    }
  }
</style>
