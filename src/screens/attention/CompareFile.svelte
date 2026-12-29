<script lang="ts">
  import { bytes, dateTime } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { FileFacts, Problem } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Info from '../../parts/Info.svelte'

  interface Props {
    problem: Problem
    /** Takes the file as it is now. */
    onaccept: () => void
    onlocate: () => void
    onclose: () => void
  }
  let { problem, onaccept, onlocate, onclose }: Props = $props()
  const t = text.attention
</script>

{#snippet facts(title: string, file: FileFacts)}
  <section class="part" aria-label={title}>
    <h3 class="kicker">{title}</h3>
    <Info name={t.file}><span class="mono">{file.path}</span></Info>
    <Info name={t.size} value={bytes(file.bytes)} />
    <Info name={t.fingerprint}><span class="mono">{file.sha256 ?? text.common.unknown}</span></Info>
    {#if file.changedAt}<Info name={t.changedAt} value={dateTime(file.changedAt)} />{/if}
  </section>
{/snippet}

<Dialog title={problem.name} {onclose}>
  <p>{problem.evidence} {problem.consequence}</p>
  {#if problem.expected}{@render facts(t.expected, problem.expected)}{/if}
  {#if problem.current}{@render facts(t.current, problem.current)}{/if}
  {#snippet actions()}
    <Button kind="plain" onclick={onclose}>{text.common.cancel}</Button>
    <Button icon="folder" onclick={onlocate}>{t.locateOriginal}</Button>
    <Button kind="primary" icon="check" onclick={onaccept}>{t.useCurrent}</Button>
  {/snippet}
</Dialog>
