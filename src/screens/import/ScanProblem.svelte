<script lang="ts">
  import { arrive } from '../../lib/focus'
  import { errorText, text } from '../../lib/text'
  import type { ApiError } from '../../lib/types'
  import Button from '../../parts/Button.svelte'

  interface Props {
    name: string
    path: string
    problem: unknown
    onback: () => void
    onretry: () => void
  }
  let { name, path, problem, onback, onretry }: Props = $props()

  const kind = $derived((problem as Partial<ApiError>).kind)
  const message = $derived((kind && text.import.problems[kind]) || errorText(problem))
  /** Only a new look at the same place can help here. */
  const mayRetry = $derived(kind !== 'source_empty' && kind !== 'source_in_vault')
</script>

<div class="stage welcome">
  <div class="kicker">{name}</div>
  <h2 {@attach arrive}>{message.title}</h2>
  <p>{message.text} {text.import.unchanged}</p>
  <p class="mono">{path}</p>
  <div class="actions">
    <Button kind="plain" icon="prev" onclick={onback}>{text.import.another}</Button>
    {#if mayRetry}
      <Button kind="primary" icon="refresh" onclick={onretry}>{text.import.retry}</Button>
    {/if}
  </div>
</div>
