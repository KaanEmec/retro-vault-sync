<script lang="ts">
  import { api } from '../../lib/api'
  import { app, everyGame } from '../../lib/app.svelte'
  import { versionOf } from '../../lib/format'
  import { errorText, text } from '../../lib/text'
  import type { GamePage, GameQuery } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Select from '../../parts/Select.svelte'
  import TextField from '../../parts/TextField.svelte'
  import Tick from '../../parts/Tick.svelte'

  /** Names a new list, by hand with the ticked `games`, or by a rule whose games it shows. */
  let {
    games,
    way = 'hand',
    onclose,
  }: { games: number[]; way?: 'hand' | 'rule'; onclose: () => void } = $props()
  const t = text.lists
  const preview = 8

  let name = $state('')
  let error = $state<string>()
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

<Dialog title={t.newTitle} width={games.length ? 500 : 760} {onclose}>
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
      <div class="methods">
        {#each ['hand', 'rule'] as const as value (value)}
          <label class={{ selected: way === value }}>
            <Icon name={value === 'hand' ? 'list' : 'filter'} size={22} />
            <span>
              <b>{value === 'hand' ? t.hand : t.ruleWay}</b>
              <small>{value === 'hand' ? t.handText : t.ruleText}</small>
            </span>
            <input type="radio" name="way" checked={way === value} onchange={() => (way = value)} />
          </label>
        {/each}
      </div>
    </fieldset>
  {/if}
  {#if byRule}
    <div class="builder">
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
      <section aria-label={matches ? t.matches(matches.total) : text.common.loading}>
        <p aria-live="polite"><b>{matches ? t.matches(matches.total) : text.common.loading}</b></p>
        {#if matches && !matches.total}
          <small>{text.vault.noMatch}</small>
        {:else if matches}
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
        {/if}
      </section>
    </div>
  {/if}
  {#snippet actions()}
    <Button kind="plain" onclick={onclose}>{text.common.cancel}</Button>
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
    margin-bottom: 8px;
  }
  .methods,
  .builder {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 255px), 1fr));
    gap: 12px;
  }
  label {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }
  label:hover {
    background: var(--soft);
  }
  label.selected {
    border-color: var(--accent);
    color: var(--accent);
    background: var(--tint);
  }
  label span {
    display: grid;
    flex: 1;
    gap: 3px;
  }
  input {
    flex: none;
    accent-color: var(--accent);
  }
  .builder {
    align-items: start;
    gap: 20px;
    padding-top: 18px;
    margin-top: 18px;
    border-top: 1px solid var(--line);
  }
  .rule {
    display: grid;
    gap: 12px;
  }
  .rule > :global(div) {
    margin-block: 0;
  }
  section {
    background: var(--bar);
    padding: 14px 16px;
    border-radius: var(--radius);
  }
  section p {
    color: var(--accent);
    margin-bottom: 6px;
  }
  ol {
    margin: 0 0 6px;
    padding-left: 20px;
  }
  li {
    padding: 5px 0;
    border-bottom: 1px solid var(--line);
  }
  li::marker {
    color: var(--muted);
    font-size: 12px;
  }
  @media (max-width: 610px) {
    .rule {
      grid-template-columns: repeat(auto-fit, minmax(min(100%, 165px), 1fr));
    }
    .methods {
      gap: 6px;
    }
    label {
      padding: 10px 12px;
    }
  }
</style>
