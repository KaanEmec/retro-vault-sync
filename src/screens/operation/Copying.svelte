<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { DiscardPreview, Operation } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Info from '../../parts/Info.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Progress from '../../parts/Progress.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import { percent } from './headline'

  /** A copy that runs, or was stopped and can go on. */
  let { operation, root }: { operation: Operation; root?: string } = $props()

  const running = $derived(operation.state === 'running')
  const title = $derived(text.operation.title[running ? operation.kind : 'stopped'])
  const now = $derived.by(() => {
    if (!running) return text.operation.safe
    const { stage, secondsLeft } = operation
    const step = stage ? text.progress[stage] : text.operation.comparing
    return [step, secondsLeft !== null && text.operation.left(secondsLeft)]
      .filter(Boolean)
      .join(' · ')
  })
  const why = $derived(
    operation.stopped
      ? text.operation.stopped[operation.stopped.reason](operation.stopped.detail)
      : text.operation.ended,
  )
  /** The systems of an import light up when they are done. */
  const doing = $derived(operation.system ? operation.systems.indexOf(operation.system) : -1)
  let waiting = $state(false)
  let discard = $state.raw<DiscardPreview | null>(null)

  async function act(command: () => Promise<unknown>) {
    waiting = true
    try {
      await command()
    } catch (error) {
      app.fail(error)
    }
    waiting = false
  }
  const askDiscard = () => act(async () => (discard = await api.discardPreview(operation.id)))
  function confirmDiscard() {
    discard = null
    void act(() => api.discardOperation(operation.id))
  }
</script>

<div class="stage welcome">
  <div class="symbol">
    <Icon name={running ? operation.kind : 'clock'} size={26} />
  </div>
  <h2>{title}</h2>
  <p>
    {text.operation.from(operation.place, operation.productName)}
    {#if root}<br />{root}{/if}
  </p>
  <Progress label={title} value={operation.doneBytes} total={operation.totalBytes} />
  {#if operation.systems.length > 1}
    <div class="marks" aria-hidden="true">
      {#each operation.systems as system, i (system)}
        <span class={{ waiting: i >= doing }}><SystemMark {system} /></span>
      {/each}
    </div>
  {/if}
  <div class="between">
    <b>{text.operation.percent(percent(operation))}</b>
    <small>{now}</small>
  </div>
  <section class="part">
    {#if operation.system}
      <Info name={text.operation.system} value={app.systemName(operation.system)} />
    {/if}
    <Info
      name={text.operation.checked}
      value={text.operation.of(operation.doneBytes, operation.totalBytes)}
    />
    {#if !running}
      {#if operation.lastFile}
        <Info name={text.operation.lastFile} value={operation.lastFile} />
      {/if}
      <Info
        name={text.operation.remaining}
        value={bytes(operation.totalBytes - operation.doneBytes)}
      />
    {/if}
  </section>
  {#if !running}
    <Notice icon="warn" tone="warn" title={why.title} text={why.text} />
    <Notice icon="shield" title={text.operation.resume} text={text.operation.resumeText} />
  {/if}
  <div class="actions">
    {#if running}
      <Button
        icon="pause"
        disabled={waiting}
        onclick={() => act(() => api.stopOperation(operation.id))}
      >
        {text.progress.stop}
      </Button>
    {:else}
      <Button disabled={waiting} onclick={askDiscard}>{text.operation.discard}</Button>
      <Button
        kind="primary"
        icon="arrow"
        disabled={waiting}
        onclick={() => act(() => api.continueOperation(operation.id))}
      >
        {text.operation.continue}
      </Button>
    {/if}
  </div>
</div>

{#if discard}
  <Dialog title={text.operation.discardTitle} onclose={() => (discard = null)}>
    <p>{text.operation.discardText}</p>
    {#if discard.offline}
      <Notice
        icon="drive"
        tone="warn"
        title={text.operation.discardOffline}
        text={text.operation.discardOfflineText}
      />
    {/if}
    <Info
      name={discard.offline
        ? text.operation.discardPlace
        : text.operation.discardFiles(discard.files, discard.bytes)}
    >
      {#each discard.places as place (place)}<span class="mono">{place}</span><br />{/each}
    </Info>
    {#snippet actions()}
      <Button kind="plain" onclick={() => (discard = null)}>{text.common.cancel}</Button>
      <Button kind="primary" icon="remove" onclick={confirmDiscard}>
        {text.operation.discardYes}
      </Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .symbol {
    width: 50px;
    height: 50px;
    display: grid;
    place-items: center;
    margin-bottom: 20px;
    color: var(--accent);
    background: var(--tint);
    border-radius: 13px;
  }
  .between {
    margin-top: 8px;
  }
  .marks {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 12px;
  }
  .waiting {
    opacity: 0.3;
  }
</style>
