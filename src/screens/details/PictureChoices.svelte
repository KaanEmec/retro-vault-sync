<script lang="ts">
  import { tick } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { mediaName } from '../../lib/media'
  import { text } from '../../lib/text'
  import type { Alternative, GameDetails, MediaType } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import PickNote from './PickNote.svelte'
  import { fromOf, pickedOf } from './picked.svelte'

  /** A game's pictures of one kind side by side, when it has more than one (J22.8). One click
   *  uses another, the bin removes one. */
  let { game, kind }: { game: GameDetails; kind: MediaType } = $props()

  let all = $state.raw<Alternative[]>([])
  let strip = $state<HTMLElement>()
  const name = $derived(mediaName(kind, game.system))
  const of = $derived({ of: 'media', name: kind } as const)
  const picked = $derived(pickedOf(game.id, of))
  $effect(() => {
    const left = picked
    return () => left.leave()
  })
  const inUse = $derived(all.find((picture) => picture.current))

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

  const from = (picture: Alternative) => fromOf(picture, text.choose.yoursAdded)
  function nameOf(picture: Alternative, list = all) {
    const about = [picture.region, from(picture), picture.madeSmaller && text.choose.madeSmaller]
    const at = list.indexOf(picture) + 1
    return text.choose.picture(name, at, list.length, about.filter(Boolean).join(' · '))
  }

  async function use(picture: Alternative) {
    if (picture.current) return
    const was = inUse
    const after = await picked.choose(api.chooseAlternative(game.id, of, picture.pick), () => ({
      said: text.choose.nowInUse(nameOf(picture)),
      detail: text.choose.others,
      back: was ? text.choose.inUseAgain(nameOf(was)) : '',
    }))
    if (after) all = after
  }

  async function remove(picture: Alternative) {
    const at = all.indexOf(picture)
    const said = nameOf(picture)
    const after = await picked.remove(api.removeAlternative(game.id, of, picture.pick), (left) => {
      const now = picture.current ? left.find((other) => other.current) : undefined
      return {
        said: text.choose.removed(said, now ? nameOf(now, left) : null),
        detail: text.choose.removedPicture,
        back: text.choose.back(said),
      }
    })
    if (!after) return
    all = after
    // Focus goes on to the next picture, or to Undo when one is left.
    await tick()
    const thumbs = strip?.querySelectorAll<HTMLElement>('.thumb')
    if (after.length > 1) thumbs?.[Math.min(at, after.length - 1)]?.focus()
    else strip?.querySelector<HTMLElement>('.note button')?.focus()
  }

  async function undo() {
    await picked.undo()
    all = await api.alternatives(game.id, of).catch((error) => (app.fail(error), all))
    // Focus stays on Undo while there is more to undo.
    if (picked.last) return
    await tick()
    strip?.querySelector<HTMLElement>('.thumb[aria-pressed="true"]')?.focus()
  }

  function onkeydown(event: KeyboardEvent, picture: Alternative) {
    const thumbs = [...(strip?.querySelectorAll<HTMLElement>('.thumb') ?? [])]
    const at = all.indexOf(picture)
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key]
    if (step) thumbs[(at + step + thumbs.length) % thumbs.length]?.focus()
    else if (event.key === 'Delete' || event.key === 'Backspace') void remove(picture)
    else return
    event.preventDefault()
  }
</script>

<div class="choices" bind:this={strip}>
  {#if all.length > 1}
    <div
      class={['picks', { wide: kind !== 'cover' }]}
      role="group"
      aria-label={text.choose.pictures(name, all.length)}
    >
      {#each all as picture (JSON.stringify(picture.pick))}
        {const pictureName = $derived(nameOf(picture))}
        <div class="pick">
          <button
            type="button"
            class={['thumb', { current: picture.current }]}
            aria-pressed={picture.current}
            aria-keyshortcuts="Delete"
            aria-label={pictureName + (picture.current ? text.choose.inUseName : '')}
            onclick={() => use(picture)}
            onkeydown={(event) => onkeydown(event, picture)}
          >
            {#if picture.fileId !== null}
              <img alt="" src={api.pictureUrl(picture.fileId, 'small')} />
            {/if}
            {#if picture.current}
              <span class="used"><Icon name="check" size={11} />{text.choose.inUse}</span>
            {/if}
          </button>
          <small>
            {#if picture.region}<b>{picture.region}</b>{/if}
            {from(picture)}
            {#if picture.madeSmaller}<em>{text.choose.smaller}</em>{/if}
          </small>
          <span class="bin">
            <Button
              kind="icon"
              icon="remove"
              label={text.choose.removePicture(pictureName)}
              onclick={() => remove(picture)}
            />
          </span>
        </div>
      {/each}
    </div>
    {#if inUse}
      <p class="info">
        <b>{text.choose.inUseLine}</b>
        {[from(inUse), inUse.size && `${inUse.size[0]} × ${inUse.size[1]}`]
          .filter(Boolean)
          .join(' · ')}
        {#if inUse.madeSmaller}
          · <Icon name="warn" size={12} />{text.choose.madeSmaller}
        {/if}
      </p>
    {/if}
  {/if}
  <PickNote {picked} onundo={undo} />
</div>

<style>
  .picks {
    margin-top: 9px;
    display: flex;
    gap: 8px;
    overflow-x: auto;
    padding: 3px 3px 2px;
  }
  .pick {
    display: grid;
    grid-template-columns: 62px var(--compact);
    align-content: start;
    gap: 5px;
    flex: none;
    width: 110px;
  }
  .wide .pick {
    grid-template-columns: 96px var(--compact);
    width: 136px;
  }
  .thumb {
    position: relative;
    height: 80px;
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--soft);
  }
  .wide .thumb {
    height: 62px;
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  /* Not by colour alone: a thicker ring, a check and the words. */
  .current {
    border: 2px solid var(--accent);
  }
  .used {
    position: absolute;
    inset: auto 0 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 3px;
    padding: 2px;
    font-size: 11px;
    font-weight: 600;
    color: var(--on-accent);
    background: var(--accent);
  }
  small {
    grid-column: 1 / -1;
    font-size: 11px;
    line-height: 1.3;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  small b {
    display: block;
    font-weight: 600;
    color: var(--text);
  }
  em {
    display: block;
  }
  .bin {
    grid-row: 1;
    grid-column: 2;
  }
  .bin :global(button) {
    min-height: 0;
    padding: 3px;
    border-radius: 4px;
    color: var(--muted);
    border: 1px solid var(--line);
    background: var(--raised);
  }
  .info {
    margin: 6px 0 0;
    font-size: 11px;
    color: var(--muted);
  }
  .info b {
    font-weight: 600;
    color: var(--text);
  }
  .info :global(svg) {
    vertical-align: -2px;
    color: var(--warn);
  }
</style>
