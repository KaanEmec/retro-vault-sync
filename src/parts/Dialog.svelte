<script lang="ts">
  import type { Snippet } from 'svelte'
  import { text } from '../lib/text'
  import Button from './Button.svelte'

  interface Props {
    title: string
    /** Room for a large picture. */
    wide?: boolean
    /** The content shows its own title. This one is only read aloud. */
    titleHidden?: boolean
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
    titleHidden = false,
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
  class={{ wide }}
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
    <h2 {id} class={{ 'sr-only': titleHidden }}>{title}</h2>
    {@render children()}
    {#if actions}<div class="actions">{@render actions()}</div>{/if}
    <div class="close">
      <Button kind="icon" icon="close" label={text.common.close} onclick={onclose} />
    </div>
  </div>
</dialog>

<style>
  dialog {
    width: min(100% - 24px, 480px);
    max-height: calc(100vh - 48px);
    margin: 36px auto auto;
    padding: 0;
    color: var(--text);
    background: var(--raised);
    border: 1px solid var(--line);
    border-radius: 14px;
    box-shadow: 0 20px 70px #080b1840;
    overflow: auto;
  }
  .wide {
    width: min(100% - 24px, 980px);
  }
  dialog::backdrop {
    background: #0b10235c;
    backdrop-filter: blur(3px);
  }
  .inside {
    position: relative;
    padding: 24px;
  }
  h2 {
    padding-right: 26px;
  }
  .inside > :global(p) {
    margin: 14px 0;
  }
  .close {
    position: absolute;
    top: 6px;
    right: 7px;
  }
  @media (max-width: 675px) {
    .inside {
      padding: 18px;
    }
    dialog {
      margin-top: 14px;
    }
  }
</style>
