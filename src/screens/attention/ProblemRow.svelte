<script lang="ts">
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { Problem } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'

  interface Props {
    problem: Problem
    /** Locate a missing file, or compare a changed one. */
    onfix: () => void
    onignore: () => void
  }
  let { problem, onfix, onignore }: Props = $props()
  const first = $derived(problem.examples.slice(0, 3))
  const more = $derived(problem.games - first.length)
</script>

<li aria-label={problem.name}>
  {#if problem.system}
    <SystemMark system={problem.system} name={app.systemName(problem.system)} />
  {:else}
    <Icon name="file" />
  {/if}
  <div>
    <b>{problem.name}</b>
    <small>
      <span class={problem.kind}>{text.status[problem.kind]}</span> · {problem.consequence}
    </small>
    <div class="line games">
      <small>{text.common.games(problem.games)}</small>
      {#each first as game (game.id)}
        <Button kind="link" onclick={() => app.openGame(game.id)}>{game.title}</Button>
      {/each}
      {#if more > 0}<small>{text.attention.more(more)}</small>{/if}
    </div>
    <small>{problem.evidence}</small>
  </div>
  <Button kind="link" onclick={onignore}>
    {problem.ignored ? text.attention.restore : text.attention.ignore}
  </Button>
  <Button onclick={onfix}>
    {problem.kind === 'missing' ? text.attention.locate : text.attention.compare}
  </Button>
</li>

<style>
  .games {
    align-items: baseline;
  }
  .missing {
    color: var(--bad);
  }
  .changed {
    color: var(--warn);
  }
</style>
