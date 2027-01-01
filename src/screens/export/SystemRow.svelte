<script lang="ts">
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { SystemCount } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Tick from '../../parts/Tick.svelte'
  import SystemGames from './SystemGames.svelte'
  import { task } from './task.svelte'

  /** One system to tick, and its games to choose from. A search opens it with the matches. */
  interface Props {
    system: SystemCount
    expanded: boolean
    onexpand: () => void
  }
  let { system, expanded, onexpand }: Props = $props()

  const found = $derived(task.found)
  const plan = $derived(task.plan?.systems.find((other) => other.system === system.id))
  const unsupported = $derived(plan?.unsupported ?? null)
  const chosen = $derived(unsupported ? 0 : task.count(system))
  /** Games in view, and how many of them are ticked. The tick is about these. */
  const total = $derived(found ? (found.ids[system.id]?.length ?? 0) : system.games)
  const ticked = $derived(found && !unsupported ? task.ticked(system.id, found.ids) : chosen)
  const open = $derived(!unsupported && (expanded || found !== null))
</script>

<div class="system">
  <div class="line">
    <span class="name">
      <Tick
        label={system.name}
        checked={!unsupported && ticked === total}
        partly={ticked > 0 && ticked < total}
        disabled={unsupported !== null}
        ontick={() => task.tickSystem(system.id, ticked < total)}
      />
    </span>
    <small>
      {text.export.some(chosen, system.games)}{chosen && plan ? ` · ${bytes(plan.bytes)}` : ''}
    </small>
    <Button
      kind="icon"
      icon={open ? 'down' : 'next'}
      label={text.export.chooseGames(system.name)}
      aria-expanded={open}
      disabled={unsupported !== null || found !== null}
      onclick={onexpand}
    />
  </div>
  {#if unsupported}
    <small class="reason">{unsupported}</small>
  {:else if open}
    {#key found}
      <SystemGames system={system.id} {total} search={found?.text ?? ''} />
    {/key}
  {/if}
</div>

<style>
  .system {
    padding-block: 4px;
    border-bottom: 1px solid var(--line);
  }
  .line > small {
    margin-left: auto;
  }
  .name {
    font-weight: 570;
  }
  .reason {
    display: block;
    margin: 4px 0 4px 24px;
  }
</style>
