<script lang="ts">
  import { tick } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { text } from '../../lib/text'
  import type { Alternative, Field, GameDetails } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import PickNote from './PickNote.svelte'
  import { fromOf, pickedOf } from './picked.svelte'
  import { fieldText } from './values'

  /** A detail's values, each with where it came from (J22.8). One click uses another, the bin
   *  removes one. */
  let { game, field }: { game: GameDetails; field: Field } = $props()

  let all = $state.raw<Alternative[]>([])
  let list = $state<HTMLElement>()
  const name = $derived(text.fields[field])
  const of = $derived({ of: 'detail', name: field } as const)
  const picked = $derived(pickedOf(game.id, of))
  $effect(() => {
    const left = picked
    return () => left.leave()
  })

  $effect(() => {
    let current = true
    // Again after every change of the game.
    void game
    api.alternatives(game.id, of).then(
      (found) => current && (all = found),
      (error) => current && app.fail(error),
    )
    return () => (current = false)
  })

  const from = (value: Alternative) => fromOf(value, text.choose.yours)

  async function use(value: Alternative) {
    if (value.current) return
    const was = all.find((other) => other.current)
    const after = await picked.choose(api.chooseAlternative(game.id, of, value.pick), () => ({
      said: text.choose.valueInUse(name, from(value)),
      detail: text.choose.valueOther,
      back: was ? text.choose.valueAgain(name, fieldText(field, was.value)) : '',
    }))
    if (after) all = after
  }

  async function remove(value: Alternative) {
    const at = all.indexOf(value)
    const after = await picked.remove(api.removeAlternative(game.id, of, value.pick), () => ({
      said: text.choose.valueRemoved(name, from(value)),
      detail: text.choose.removedValue,
      back: text.choose.valueBack(name, from(value)),
    }))
    if (!after) return
    all = after
    // Focus goes on to the next value, or to Undo when one is left.
    await tick()
    const values = list?.querySelectorAll<HTMLElement>('.value')
    if (after.length > 1) values?.[Math.min(at, after.length - 1)]?.focus()
    else list?.querySelector<HTMLElement>('.note button')?.focus()
  }

  async function undo() {
    await picked.undo()
    all = await api.alternatives(game.id, of).catch((error) => (app.fail(error), all))
    // Focus stays on Undo while there is more to undo.
    if (picked.last) return
    await tick()
    list?.querySelector<HTMLElement>('.value[aria-pressed="true"]')?.focus()
  }

  function onkeydown(event: KeyboardEvent, value: Alternative) {
    const values = [...(list?.querySelectorAll<HTMLElement>('.value') ?? [])]
    const step = { ArrowUp: -1, ArrowDown: 1 }[event.key]
    const at = all.indexOf(value)
    if (step) values[(at + step + values.length) % values.length]?.focus()
    else if ((event.key === 'Delete' || event.key === 'Backspace') && !value.current) {
      void remove(value)
    } else return
    // Arrows move here, not through the game list.
    event.preventDefault()
    event.stopPropagation()
  }
</script>

<div class="choices" bind:this={list}>
  {#if all.length > 1}
    <div role="group" aria-label={text.choose.values(name, all.length)}>
      {#each all as value (value.value)}
        <div class={['option', { current: value.current }]}>
          <button
            type="button"
            class="value"
            aria-pressed={value.current}
            aria-keyshortcuts={value.current ? undefined : 'Delete'}
            onclick={() => use(value)}
            onkeydown={(event) => onkeydown(event, value)}
          >
            <Icon name={value.current ? 'check' : 'dash'} size={13} />
            <span>
              <b>{fieldText(field, value.value)}</b>
              <small>{value.current ? `${text.choose.inUse} · ` : ''}{from(value)}</small>
            </span>
          </button>
          {#if !value.current}
            <Button
              kind="icon"
              icon="remove"
              label={text.choose.removeValue(name, from(value), value.value)}
              onclick={() => remove(value)}
            />
          {/if}
        </div>
      {/each}
    </div>
  {/if}
  <PickNote {picked} onundo={undo} />
</div>

<style>
  .choices {
    width: 100%;
    margin-bottom: 6px;
  }
  .option {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 4px;
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  /* Not by colour alone: a check, the words and a thicker ring. */
  .current {
    border: 2px solid var(--accent);
  }
  .value {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    flex: 1;
    min-width: 0;
    padding: 5px 7px;
    text-align: left;
    font-size: 12px;
  }
  .value > :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .current .value > :global(svg) {
    color: var(--accent);
  }
  b {
    display: block;
    font-weight: 510;
    white-space: pre-line;
    color: var(--text);
  }
  small {
    color: var(--muted);
  }
</style>
