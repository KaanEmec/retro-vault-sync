<script lang="ts">
  import { onMount } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { dateTime } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { Operation } from '../../lib/types'
  import Icon from '../../parts/Icon.svelte'
  import Row from '../../parts/Row.svelte'

  const t = text.activity
  const stateIcon = {
    done: 'verified',
    running: 'clock',
    discarded: 'dash',
    interrupted: 'warn',
    partial: 'warn',
  } as const
  let operations = $state.raw<Operation[] | null>(null)

  const load = (): Promise<unknown> =>
    api.operations().then(
      (all) => (operations = all),
      (error) => app.fail(error, load),
    )

  onMount(() => {
    void load()
    const listening = api.onOperation((next) => {
      const known = operations?.some((one) => one.id === next.id)
      if (known) operations = operations!.map((one) => (one.id === next.id ? next : one))
      else void load()
    })
    return () => void listening.then((stop) => stop())
  })

  const unfinished = (operation: Operation) => ['running', 'interrupted'].includes(operation.state)
  const groups = $derived(
    [
      { title: t.inProgress, rows: (operations ?? []).filter(unfinished) },
      { title: t.reports, rows: (operations ?? []).filter((one) => !unfinished(one)) },
    ].filter((group) => group.rows.length),
  )
</script>

<div class="page">
  <div class="heading">
    <div>
      <h2>{t.title}</h2>
      <p>{t.intro}</p>
    </div>
  </div>
  {#each groups as group (group.title)}
    <section class="part" aria-label={group.title}>
      <h3 class="kicker">{group.title}</h3>
      {#each group.rows as operation (operation.id)}
        <Row
          icon={operation.kind}
          title="{operation.place} · {operation.productName}"
          text={t.summary(operation)}
          onclick={() => app.go({ name: 'operation', id: operation.id })}
        >
          {#snippet end()}
            <small class={operation.state}>
              <Icon name={stateIcon[operation.state]} />
              {dateTime(operation.endedAt ?? operation.startedAt)}
            </small>
            <Icon name="next" />
          {/snippet}
        </Row>
      {/each}
    </section>
  {:else}
    {#if operations}<p>{t.empty}</p>{/if}
  {/each}
</div>

<style>
  .page {
    padding-inline: max(var(--panel), (100% - var(--task-width))/2);
  }
  small {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .done :global(svg) {
    color: var(--good);
  }
  .interrupted :global(svg),
  .partial :global(svg) {
    color: var(--warn);
  }
</style>
