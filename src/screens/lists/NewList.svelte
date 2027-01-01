<script lang="ts">
  import { api } from '../../lib/api'
  import { app, everyGame } from '../../lib/app.svelte'
  import { versionOf } from '../../lib/format'
  import { errorText, text } from '../../lib/text'
  import type { GamePage, GameQuery } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Select from '../../parts/Select.svelte'
  import TextField from '../../parts/TextField.svelte'
  import Tick from '../../parts/Tick.svelte'

  /** Names a new list, by hand with the ticked `games`, or by a rule whose games it shows. */
  let { games, onclose }: { games: number[]; onclose: () => void } = $props()
  const t = text.lists
  const preview = 8

  let name = $state('')
  let error = $state<string>()
  let way = $state<'hand' | 'rule'>('hand')
  let rule = $state<GameQuery>({ ...everyGame })
  let matches = $state.raw<GamePage | null>(null)

  const summary = $derived(app.summary!)
  const byRule = $derived(way === 'rule')

  $effect(() => {
    if (!byRule) return
    const query = { ...rule }
    api.listGames(query, 0, preview).then(
      (page) => JSON.stringify(query) === JSON.stringify(rule) && (matches = page),
      (error) => app.fail(error),
    )
  })

  async function make() {
    try {
      const id = await api.newGameList(name, byRule ? rule : null, byRule ? [] : games)
      onclose()
      app.go({ name: 'lists', list: id })
    } catch (refused) {
      error = errorText(refused).text
    }
  }
</script>

<Dialog title={t.newTitle} width={580} {onclose}>
  <TextField
    label={t.name}
    bind:value={name}
    {error}
    oninput={() => (error = undefined)}
    maxlength={64}
  />
  {#if games.length}
    <p>{t.ticked(games.length)}</p>
  {:else}
    <fieldset>
      <legend>{t.how}</legend>
      {#each [['hand', t.hand, t.handText], ['rule', t.ruleWay, t.ruleText]] as const as [value, label, hint] (value)}
        <label>
          <input type="radio" name="way" checked={way === value} onchange={() => (way = value)} />
          <span><b>{label}</b><small>{hint}</small></span>
        </label>
      {/each}
    </fieldset>
  {/if}
  {#if byRule}
    <div class="rule">
      <TextField label={t.words} bind:value={rule.text} />
      <Select
        titled
        label={t.system}
        value={rule.system}
        options={[
          { value: null, label: t.anySystem },
          ...summary.systems.map(({ id, name }) => ({ value: id, label: name })),
        ]}
        onchoose={(system) => (rule.system = system)}
      />
      <Select
        titled
        label={text.vault.tag}
        value={rule.tag}
        options={[
          { value: null, label: t.anyTag },
          ...summary.tags.map(({ id, name }) => ({ value: id, label: name })),
        ]}
        onchoose={(tag) => (rule.tag = tag)}
      />
      <Select
        titled
        label={text.vault.region}
        value={rule.region}
        options={[
          { value: null, label: t.anyRegion },
          ...summary.regions.map((value) => ({ value, label: value })),
        ]}
        onchoose={(region) => (rule.region = region)}
      />
      <Tick label={t.favorites} checked={rule.favorites} ontick={(on) => (rule.favorites = on)} />
    </div>
    {#if matches}
      <section aria-label={t.matches(matches.total)}>
        <p aria-live="polite"><b>{t.matches(matches.total)}</b></p>
        <ol>
          {#each matches.rows as game (game.id)}
            <li>
              {game.title}{#if versionOf(game)}{' '}<small>{versionOf(game)}</small>{/if}
            </li>
          {/each}
        </ol>
        {#if matches.total > matches.rows.length}
          <small>{t.more(matches.total - matches.rows.length)}</small>
        {/if}
      </section>
    {/if}
  {/if}
  {#snippet actions()}
    <Button kind="primary" icon="plus" disabled={!name.trim()} onclick={make}>{t.make}</Button>
  {/snippet}
</Dialog>

<style>
  fieldset {
    margin: 16px 0 0;
    padding: 0;
    border: 0;
  }
  legend {
    font-weight: 600;
    margin-bottom: 6px;
  }
  label {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 6px 0;
  }
  label span {
    display: grid;
  }
  .rule {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 190px), 1fr));
    align-items: end;
    gap: 14px;
    margin-top: 14px;
  }
  .rule > :global(div) {
    margin-block: 0;
  }
  section {
    padding-top: 12px;
    margin-top: 16px;
    border-top: 1px solid var(--line);
  }
  ol {
    margin: 6px 0;
    padding-left: 22px;
  }
</style>
