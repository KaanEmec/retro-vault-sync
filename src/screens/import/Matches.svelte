<script lang="ts">
  import { arrive } from '../../lib/focus'
  import { text } from '../../lib/text'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import SystemMark from '../../parts/SystemMark.svelte'
  import CollectionBar from './CollectionBar.svelte'
  import Dock from './Dock.svelte'
  import Line from './Line.svelte'
  import Review from './Review.svelte'
  import type { ImportMatch } from '../../lib/types'
  import { acceptable, together, wizard, type MatchLine } from './wizard.svelte'

  /** 4. Are these the same games? Lines by verdict, one per system. What isn't confirmed stays
   *  out and waits in Needs attention. */
  let { name }: { name: string } = $props()

  const lines = $derived(wizard.lines)
  const line = $derived(lines.find((one) => one.key === wizard.line))
  const open = (match: ImportMatch) =>
    acceptable(match.verdict) && wizard.decision(match.game) === null
  const taken = $derived(wizard.inScope.filter((match) => acceptable(match.verdict)))
  const yes = $derived(taken.filter((match) => wizard.decision(match.game) === 'yes').length)
  const no = $derived(taken.filter((match) => wizard.decision(match.game) === 'no').length)
  const remaining = $derived(taken.filter(open).length)
  const sections = [
    ['same', ['same'], 'verified', 'info'],
    ['edition', ['edition'], 'changed', 'info'],
    ['cantTell', ['name', 'title'], 'unknown', 'warn'],
    ['different', ['different'], 'missing', 'bad'],
  ] as const

  const title = (one: MatchLine) =>
    one.system
      ? wizard.systemName(one.system)
      : one.kind === 'title'
        ? text.import.titleOnly
        : text.import.sameName
</script>

{#if line}
  <Review {line} {name} />
{:else}
  <section class="body">
    <div>
      <h2 {@attach arrive}>{wizard.checking ? text.import.checking : text.import.matches}</h2>
      <p class="lead">{wizard.checking ? text.import.checkingText : text.import.matchesText}</p>
    </div>
    <CollectionBar
      parts={[
        { count: wizard.counts.in_vault, tone: 'own', label: text.import.matchBar.same },
        { count: yes, tone: 'new', label: text.import.matchBar.accepted },
        { count: remaining, tone: 'look', label: text.import.matchBar.open },
        { count: no, tone: 'none', label: text.import.matchBar.notSame },
      ]}
    />
    {#if !wizard.plan!.gameDatabase}
      <p class="note"><Icon name="doc" />{text.import.noDatabase}</p>
    {/if}
    {#if wizard.plan!.source.product === 'skyscraper-cache'}
      <p class="note"><Icon name="doc" />{text.import.skyscraperMatches}</p>
    {/if}
    {#each sections as [verdict, kinds, icon, tone] (verdict)}
      {const shown = $derived(
        lines.filter((one) => (kinds as readonly string[]).includes(one.kind)),
      )}
      {#if shown.length}
        <section class="block" aria-label={text.import.verdicts[verdict][0]}>
          <h3><span class={tone}><Icon name={icon} /></span>{text.import.verdicts[verdict][0]}</h3>
          <p>{text.import.verdicts[verdict][1]}</p>
          <div class="lines">
            {#each shown as one (one.key)}
              {const waiting = $derived(one.matches.filter(open).length)}
              {const accepted = $derived(
                one.matches.filter((m) => wizard.decision(m.game) === 'yes').length,
              )}
              {const all = $derived(one.matches.length)}
              <Line title={title(one)} text={text.import.games(all)}>
                {#snippet end()}
                  {#if one.kind !== 'different'}
                    {#if waiting && waiting < all}
                      <span>{text.import.open(waiting)}</span>
                    {:else if !waiting}
                      <span class="done">
                        <Icon name="check" />
                        {accepted === all
                          ? text.import.accepted
                          : text.import.someAccepted(accepted)}
                      </span>
                    {/if}
                  {/if}
                  {#if one.system}<SystemMark system={one.system} />{/if}
                  {#if one.kind === 'different'}
                    <Button onclick={() => (wizard.line = one.key)}>{text.import.seeWhy}</Button>
                  {:else if waiting}
                    <Button onclick={() => (wizard.line = one.key)}>{text.import.review}</Button>
                    {#if together(one)}
                      <Button
                        icon="check"
                        aria-label={text.import.acceptAllOn(waiting, title(one))}
                        onclick={() => wizard.decide(one.matches.filter(open), 'yes')}
                      >
                        {text.import.acceptAll}
                      </Button>
                    {/if}
                  {:else}
                    <Button kind="link" onclick={() => wizard.decide(one.matches, null)}>
                      {text.common.undo}
                    </Button>
                  {/if}
                {/snippet}
              </Line>
            {/each}
          </div>
        </section>
      {/if}
    {/each}
  </section>
  <Dock>
    {#snippet left()}
      <span class="muted" role="status">
        {remaining
          ? wizard.checking
            ? text.import.asOwn(remaining)
            : text.import.wait(remaining)
          : text.import.allChecked}
      </span>
    {/snippet}
    {#if wizard.checking}
      <Button kind="primary" onclick={() => wizard.back()}>{text.import.done}</Button>
    {:else}
      <Button kind="plain" icon="prev" onclick={() => wizard.back()}>{text.import.back}</Button>
      <Button kind="primary" onclick={() => wizard.next()}>{text.import.next}</Button>
    {/if}
  </Dock>
{/if}

<style>
  .block {
    display: grid;
    gap: 6px;
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 14.5px;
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
  .block > p {
    margin: 0 0 4px 25px;
  }
  .done {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--good);
    font-weight: 550;
  }
</style>
