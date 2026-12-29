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
  const names = $derived(first.map((game) => game.title).join(', '))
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
    <small>{text.attention.affected(problem.games, names, problem.games - first.length)}</small>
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
  .missing {
    color: var(--bad);
  }
  .changed {
    color: var(--warn);
  }
</style>
