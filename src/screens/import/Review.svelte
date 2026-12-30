<script lang="ts">
  import { api } from '../../lib/api'
  import { arrive } from '../../lib/focus'
  import { bytes } from '../../lib/format'
  import { isFree } from '../../lib/keys'
  import { text } from '../../lib/text'
  import type { ImportMatch, MatchSide } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Dock from './Dock.svelte'
  import { acceptable, together, wizard, type MatchLine } from './wizard.svelte'

  /** The games of one line: a list on the left, and both games side by side. What differs is
   *  bold. Keys 1 and 2 answer, the arrows go on. */
  let { line, name }: { line: MatchLine; name: string } = $props()

  let at = $state(0)
  const matches = $derived(line.matches)
  const match = $derived(matches[Math.min(at, matches.length - 1)]!)
  const answer = $derived(wizard.decision(match.game))
  const mayAccept = $derived(acceptable(match.verdict))
  const open = $derived(
    matches.filter((one) => acceptable(one.verdict) && wizard.decision(one.game) === null),
  )
  const why = $derived(
    text.import.why[match.verdict](
      match.verdict === 'other_system'
        ? wizard.systemName(match.ours.system)
        : (match.ours.region ?? text.import.notNamed),
      match.verdict === 'other_system'
        ? wizard.systemName(match.theirs.system)
        : (match.theirs.region ?? text.import.notNamed),
    ),
  )
  const tone = $derived(
    match.verdict === 'same_file' || match.verdict === 'another_edition'
      ? 'info'
      : mayAccept
        ? 'warn'
        : 'bad',
  )
  const facts = $derived.by(() => {
    const side = (one: MatchSide) => [
      wizard.systemName(one.system),
      one.region ?? text.import.notNamed,
      one.file ?? text.import.onlyInList,
      one.bytes === null ? '–' : bytes(one.bytes),
      one.checksum ?? '–',
      one.known ?? text.import.notListed,
    ]
    const ours = side(match.ours)
    const theirs = side(match.theirs)
    return (['system', 'region', 'file', 'size', 'checksum', 'known'] as const).map((name, i) => ({
      name: text.import.facts[name],
      ours: ours[i]!,
      theirs: theirs[i]!,
    }))
  })

  /** The answer goes on to the next open match, and back to the list after the last. */
  function decide(one: ImportMatch, value: 'yes' | 'no') {
    const again = wizard.decision(one.game) === value
    wizard.decide([one], again ? null : value)
    if (again) return
    const rest = matches.filter(
      (other) => other !== one && acceptable(other.verdict) && wizard.decision(other.game) === null,
    )
    const next = rest.find((other) => matches.indexOf(other) > at) ?? rest[0]
    if (next) at = matches.indexOf(next)
    else wizard.line = null
  }

  function onkeydown(event: KeyboardEvent) {
    if (!isFree(event)) return
    const step = (
      { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 } as Record<string, number>
    )[event.key]
    if (step && !(event.target as Element).closest?.('nav')) {
      event.preventDefault()
      at = Math.max(0, Math.min(matches.length - 1, at + step))
    } else if (mayAccept && (event.key === '1' || event.key === '2')) {
      event.preventDefault()
      decide(match, event.key === '1' ? 'yes' : 'no')
    }
  }
</script>

<svelte:window {onkeydown} />

{#snippet cover(url: string | null, label: string)}
  {#if url}
    <img src={url} alt={label} />
  {:else}
    <span class="none">{text.import.empty}</span>
  {/if}
{/snippet}

<section class="body">
  <h2 {@attach arrive}>{line.kind === 'different' ? text.import.whyOut : text.import.isSame}</h2>
  <div class="panes">
    <nav aria-label={text.import.views.games}>
      {#each matches as one, i (one.game)}
        {const decided = $derived(wizard.decision(one.game))}
        <button type="button" aria-current={i === at ? 'true' : undefined} onclick={() => (at = i)}>
          <span class="ellipsis">{one.vaultGame.title}</span>
          {#if decided === 'yes'}<Icon name="check" />{/if}
          {#if decided === 'no'}<Icon name="close" />{/if}
        </button>
      {/each}
    </nav>
    <div class="detail">
      <p class="why">
        <span class={tone}><Icon name={mayAccept ? 'unknown' : 'missing'} /></span>
        <span><b>{text.import.verdict[match.verdict]}</b> {why}</span>
      </p>
      <div class="facts">
        <span></span>
        <span>
          {@render cover(
            match.ours.cover === null ? null : api.pictureUrl(match.ours.cover, 'small'),
            `${text.media.cover}: ${text.import.yours}`,
          )}
        </span>
        <span>
          {@render cover(
            match.theirs.cover === null
              ? null
              : api.sourcePictureUrl(wizard.plan!.scanId, match.theirs.cover),
            `${text.media.cover}: ${name}`,
          )}
        </span>
        <i></i><b>{text.import.yours}</b><b>{name}</b>
        {#each facts as fact (fact.name)}
          <i>{fact.name}</i>
          <span>{fact.ours}</span>
          <span class={{ differs: fact.ours !== fact.theirs }}>{fact.theirs}</span>
        {/each}
      </div>
    </div>
  </div>
</section>
<Dock>
  {#snippet left()}
    <span class="muted" role="status">{text.import.position(at + 1, matches.length)}</span>
    {#if mayAccept && together(line) && open.length > 1}
      <Button kind="link" onclick={() => wizard.decide(open, 'yes')}>
        {text.import.acceptAllOpen(open.length)}
      </Button>
    {/if}
  {/snippet}
  {#if mayAccept}
    <Button kind="plain" icon="prev" onclick={() => wizard.back()}>{text.import.back}</Button>
    <Button aria-pressed={answer === 'no'} onclick={() => decide(match, 'no')}>
      {text.import.notSame}
    </Button>
    <Button kind="primary" aria-pressed={answer === 'yes'} onclick={() => decide(match, 'yes')}>
      {text.import.sameGame}
    </Button>
  {:else}
    <Button kind="primary" onclick={() => wizard.back()}>{text.import.backToList}</Button>
  {/if}
</Dock>

<style>
  .panes {
    display: grid;
    grid-template-columns: 210px minmax(0, 1fr);
    flex: 1 1 300px !important;
    min-height: 330px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--raised);
    overflow: hidden;
  }
  nav {
    padding: 6px;
    overflow: auto;
    background: var(--bar);
    border-right: 1px solid var(--line);
  }
  nav button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 31px;
    padding: 0 10px;
    text-align: left;
  }
  nav span {
    flex: 1;
  }
  nav [aria-current] {
    background: var(--tint);
    color: var(--accent);
    font-weight: 600;
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 14px 20px 16px;
    overflow: auto;
  }
  .why {
    display: flex;
    gap: 10px;
    color: var(--muted);
  }
  .why b {
    color: var(--text);
  }
  .info {
    color: var(--info);
  }
  .warn {
    color: var(--warn);
  }
  .bad {
    color: var(--bad);
  }
  .facts {
    display: grid;
    grid-template-columns: 104px minmax(0, 1fr) minmax(0, 1fr);
  }
  .facts > * {
    padding: 6px 10px 6px 0;
    overflow-wrap: anywhere;
  }
  .facts > :nth-child(n + 7) {
    border-top: 1px solid var(--line);
  }
  .facts i {
    font-style: normal;
    color: var(--muted);
  }
  .differs {
    font-weight: 650;
  }
  img,
  .none {
    display: grid;
    place-items: center;
    width: auto;
    height: 130px;
    max-width: 100%;
    border-radius: 4px;
  }
  .none {
    width: 100px;
    background: var(--soft);
    color: var(--muted);
  }
  @container stage (max-width: 760px) {
    .panes {
      grid-template-columns: 1fr;
      grid-template-rows: 112px 1fr;
    }
    nav {
      border-right: 0;
      border-bottom: 1px solid var(--line);
    }
    .facts {
      grid-template-columns: 76px 1fr 1fr;
      font-size: 12px;
    }
  }
</style>
