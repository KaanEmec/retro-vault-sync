<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes, date } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { GameDetails, SaveCopy } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Disclosure from './Disclosure.svelte'

  /** The copies of a game's saves in the vault (D-113), the latest backup first. */
  interface Props {
    game: GameDetails
    onchange: (game: GameDetails) => void
  }
  let { game, onchange }: Props = $props()
  const t = text.saves

  async function remove(copy: SaveCopy) {
    try {
      await api.removeSaveCopy(copy.id)
      onchange(await api.gameDetails(game.id))
    } catch (error) {
      app.fail(error)
    }
  }
</script>

{#if game.saves.length}
  <div class="saves">
    <Disclosure icon="shield" label={`${t.title} · ${game.saves.length}`}>
      <ul>
        {#each game.saves as copy (copy.id)}
          <li>
            <div>
              <b>{copy.name}</b>
              <small>
                {t.kinds[copy.kind]} · {bytes(copy.size)}{copy.newest ? ` · ${t.newest}` : ''}
              </small>
              <small>{t.from(copy.cameFrom, date(copy.broughtAt))}</small>
              {#if copy.asked}<small class="warn">{t.question}</small>{/if}
              <small class="mono">{copy.path}</small>
            </div>
            <Button kind="link" title={t.removeText} onclick={() => remove(copy)}>
              {t.remove(copy.name)}
            </Button>
          </li>
        {/each}
      </ul>
    </Disclosure>
  </div>
{/if}

<style>
  .saves {
    border-top: 1px solid var(--line);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 12px;
    line-height: 1.45;
  }
  li {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 9px;
  }
  li + li {
    margin-top: 12px;
  }
  b {
    font-weight: 520;
  }
  small {
    display: block;
    margin-top: 3px;
    font-size: 11px;
  }
  .warn {
    color: var(--warn);
  }
</style>
