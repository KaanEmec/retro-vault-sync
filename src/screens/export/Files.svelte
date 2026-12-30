<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes, number } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { ExportPlan, PlannedFile, PlannedFileState } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Losses from '../../parts/Losses.svelte'

  /** Every file of the plan with its path, or `only` those of one state. */
  interface Props {
    plan: ExportPlan
    only?: PlannedFileState
    onclose: () => void
  }
  let { plan, only, onclose }: Props = $props()

  const PAGE = 100
  const states = Object.keys(text.export.states) as PlannedFileState[]
  // svelte-ignore state_referenced_locally
  let shown = $state<PlannedFileState>(only ?? states.find((one) => plan.files[one]) ?? 'new')
  let rows = $state.raw<PlannedFile[]>([])
  let total = $state(0)

  async function load(wanted: PlannedFileState, offset: number) {
    try {
      const page = await api.plannedFiles(plan.id, wanted, offset, PAGE)
      if (wanted !== shown) return
      rows = offset ? [...rows, ...page.rows] : page.rows
      total = page.total
    } catch (error) {
      app.fail(error)
      onclose()
    }
  }
  $effect(() => void load(shown, 0))
</script>

<Dialog title={only ? text.export.excludedGames : text.export.files} {onclose}>
  {#if !only}
    <p>{plan.request.path} · {plan.target.name}</p>
    {#if plan.losses.length}
      <section class="part">
        <div class="kicker">{text.export.staysBehind}</div>
        <Losses losses={plan.losses} />
      </section>
    {/if}
    {#if plan.systemFiles.length}
      <section class="part">
        <div class="kicker">{text.export.systemFiles}</div>
        <p class="mono">{plan.systemFiles.join(', ')}</p>
      </section>
    {/if}
    {#if plan.covers.total}
      <section class="part">
        <div class="kicker">{text.export.covers} · {number(plan.covers.total)}</div>
        <ul>
          {#each plan.covers.rows as { game, cover, chosen }, i (i)}
            <li>
              <b>{game}</b>
              <span class="mono">{cover}</span>
              <small>{chosen ? text.export.coverChosen : text.export.coverOther}</small>
            </li>
          {/each}
        </ul>
        {#if plan.covers.total > plan.covers.rows.length}
          <small>{text.export.andMore(plan.covers.total - plan.covers.rows.length)}</small>
        {/if}
      </section>
    {/if}
    {#if plan.notKnown.length}
      <section class="part">
        <div class="kicker">{text.export.notKnown}</div>
        {#each plan.notKnown as { text: fact, games }, i (i)}
          <p>{fact} · {text.common.games(games)}</p>
        {/each}
      </section>
    {/if}
    <div class="line states">
      {#each states as option (option)}
        <Button aria-pressed={option === shown} onclick={() => (shown = option)}>
          {text.export.states[option]} · {number(plan.files[option])}
        </Button>
      {/each}
    </div>
  {/if}
  <ul>
    {#each rows as file, i (i)}
      <li>
        <div class="between">
          <b>{file.title ?? ''}</b>
          <small>
            {file.bytesBefore === null
              ? bytes(file.bytes)
              : text.export.change(file.bytesBefore, file.bytes)}
          </small>
        </div>
        <span class="mono">{file.path}</span>
        {#if file.reason}<small>{file.reason}</small>{/if}
      </li>
    {:else}
      <li><p>{text.export.noFiles}</p></li>
    {/each}
  </ul>
  {#if rows.length < total}
    <Button kind="link" onclick={() => load(shown, rows.length)}>{text.export.more}</Button>
  {/if}
</Dialog>

<style>
  .states {
    margin-top: 18px;
  }
  ul {
    margin: 10px 0 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: grid;
    gap: 3px;
    padding-block: 9px;
    border-bottom: 1px solid var(--line);
  }
</style>
