<script lang="ts">
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import SearchField from '../../parts/SearchField.svelte'
  import SystemRow from './SystemRow.svelte'
  import { task } from './task.svelte'

  /** Systems and their games to choose from. A search changes what is shown, never a tick. */
  let expanded = $state<string | null>(null)
  let typing: ReturnType<typeof setTimeout> | undefined

  const found = $derived(task.found)
  const shown = $derived(task.systems.filter(({ id }) => !found || found.ids[id]?.length))

  function search(value: string) {
    clearTimeout(typing)
    typing = setTimeout(() => void task.search(value), 120)
  }
  $effect(() => () => {
    clearTimeout(typing)
    void task.search('')
  })
</script>

<div class="between">
  <div class="kicker" aria-live="polite">{text.export.selected(task.selected)}</div>
  <Button kind="link" onclick={() => task.tickAll(true)}>{text.export.all}</Button>
  <Button kind="link" onclick={() => task.tickOnly({ favorites: true })}>
    {text.export.favorites}
  </Button>
  <Button kind="link" onclick={() => task.tickAll(false)}>{text.export.none}</Button>
</div>
<div class="find"><SearchField label={text.export.find} value="" onsearch={search} /></div>

{#each shown as system (system.id)}
  <SystemRow
    {system}
    expanded={expanded === system.id}
    onexpand={() => (expanded = expanded === system.id ? null : system.id)}
  />
{:else}
  <p>{text.export.noMatch}</p>
{/each}
<small class="hint">
  {#if found}{text.export.outside(task.hidden)}{/if}{text.export.leavingOut}
</small>

<style>
  .between .kicker {
    margin-bottom: 0;
  }
  .find {
    display: flex;
    margin: 10px 0;
  }
  .hint {
    display: block;
    margin-top: 10px;
  }
</style>
