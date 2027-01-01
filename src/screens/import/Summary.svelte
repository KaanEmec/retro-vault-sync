<script lang="ts">
  import { app } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import { text } from '../../lib/text'
  import { bytes, number } from '../../lib/format'
  import type { KindPlan } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Dock from './Dock.svelte'
  import Line from './Line.svelte'
  import { isMedia, kindIcon, kindName, ruleName } from './rules'
  import { wizard } from './wizard.svelte'

  /** 6. Every choice once more before anything is copied, each with a way to change it. */
  let { name }: { name: string } = $props()

  const plan = $derived(wizard.plan!)
  const choices = $derived(wizard.choices!)
  const route = $derived(choices.route)

  const media = $derived(plan.kinds.filter(({ kind }) => isMedia(kind)))
  const details = $derived(plan.kinds.filter(({ kind }) => !isMedia(kind)))
  const planned = (kinds: KindPlan[]) => kinds.reduce((sum, one) => sum + one.planned, 0)
  /** Nothing of a kind comes: because of its rule, or because there is nothing to bring. */
  const skipped = $derived(plan.kinds.filter(({ kind }) => wizard.ruleOf(kind) === 'skip'))
  const vault = $derived(
    choices.newVaultPath || app.vault?.state !== 'open'
      ? plan.vaultPath.split(/[\\/]/).filter(Boolean).at(-1)
      : app.vault.vault.name,
  )
  const systems = $derived(
    new Set(wizard.games.filter((game) => wizard.isTicked(game.id)).map((game) => game.group)).size,
  )
  const confirmed = $derived(Object.keys(choices.matched).length)
  const later = $derived(plan.unanswered + (route === 'media' ? plan.familiarGames : 0))
  const stay = $derived(Math.max(0, wizard.games.length - plan.newGames - plan.existingGames))
  const blocked = $derived(
    plan.blockers.includes('space')
      ? app.vault?.state === 'open'
        ? text.import.noSpaceLater
        : text.import.noSpaceFirst
      : (plan.blockers.map((one) => text.import.blocked[one]).find(Boolean) ?? ''),
  )

  /** Switches to Only a part. */
  function chooseFrom() {
    void wizard.update({ route: 'part' })
    wizard.go('games')
  }
</script>

{#snippet change(label: string, onclick: () => void)}
  <Button kind="link" aria-label={label} {onclick}>{text.import.change}</Button>
{/snippet}

{#snippet kinds(title: string, list: KindPlan[], isFiles: boolean)}
  {const shown = $derived(list.filter((one) => one.planned || one.unanswered))}
  {#if shown.length}
    <div class="kinds">
      <h3>{title}</h3>
      <ul>
        {#each shown as one (one.kind)}
          <li>
            <span class="name"><Icon name={kindIcon(one.kind)} />{kindName(one.kind)}</span>
            <span class="muted">{text.import.positions[wizard.ruleOf(one.kind)]}</span>
            <span class="amount">
              <b>
                {isFiles
                  ? text.import.kindFiles(one.planned, bytes(one.bytes))
                  : text.import.fieldCount(one.planned)}
              </b>
              {#if one.unanswered}<small>{text.import.toAsk(one.unanswered)}</small>{/if}
            </span>
          </li>
        {/each}
      </ul>
    </div>
  {/if}
{/snippet}

<section class="body">
  <div class="head">
    <div>
      <h2 {@attach arrive}>{text.import.steps.summary}</h2>
      <p class="lead">
        {text.import.way(name, vault ?? '')} · {text.import.scopes[route]} · {text.import
          .nothingYet}
      </p>
    </div>
    <Button icon="edit" onclick={() => wizard.editRules()}>{text.import.editRules}</Button>
  </div>
  <dl class="stats">
    {#each [[text.import.stats.games, number(plan.newGames)], [text.import.stats.media, number(planned(media))], [text.import.stats.details, number(planned(details))], [text.import.stats.copy, bytes(plan.neededBytes)]] as [label, value] (label)}
      <div>
        <dt>{label}</dt>
        <dd>{value}</dd>
      </div>
    {/each}
  </dl>
  {#if !plan.newGames}
    <p class="hint"><Icon name="shield" />{text.import.noNewGames}</p>
  {/if}
  {@render kinds(text.import.kindPages.media, media, true)}
  {@render kinds(text.import.kindPages.details, details, false)}
  {#if plan.replaced}
    <p class="hint warn"><Icon name="warn" />{text.import.replaced(plan.replaced)}</p>
  {/if}
  <div class="lines" role="group" aria-label={text.import.summary}>
    {#if route === 'part'}
      <Line icon="stack" title={text.import.systems(systems)} text={text.import.yourSelection}>
        {#snippet end()}{@render change(text.import.changeSelection, () =>
            wizard.go('games'),
          )}{/snippet}
      </Line>
    {/if}
    {#if stay && route !== 'media'}
      <Line icon="stack" title={text.import.stay(stay, name)} />
    {/if}
    {#if skipped.length}
      <Line
        icon="dash"
        title={text.import.skipped(skipped.length)}
        text={skipped.map(({ kind }) => kindName(kind)).join(', ')}
      />
    {/if}
    {#if choices.keepUnmatched && plan.unmatched.files}
      <Line
        icon="image"
        title={text.import.unmatched}
        text={text.import.kindFiles(plan.unmatched.files, bytes(plan.unmatched.bytes))}
      />
    {/if}
    {#if plan.restoredFiles}
      <Line
        icon="refresh"
        title={text.import.restored(plan.restoredFiles)}
        text={text.import.restoredText}
      />
    {/if}
    {#if plan.systemFiles.length + plan.settings.length}
      <Line
        icon="chip"
        title={text.import.otherFiles}
        text={text.import.otherFilesText(plan.systemFiles.length, plan.settings.length, 0)}
      />
    {/if}
    {#if plan.along.length}
      <Line
        icon="link"
        title={text.import.alongCount(plan.along.length)}
        text={text.import.alongNames(...plan.along)}
      />
    {/if}
    {#if plan.existingGames}
      <Line
        icon="refresh"
        title={text.import.known(plan.existingGames)}
        text={[
          ruleName(
            choices,
            plan.kinds.map(({ kind }) => kind),
          ),
          !plan.replaced && text.import.nothingReplaced,
        ]
          .filter(Boolean)
          .join(' · ')}
      />
    {/if}
    {#if plan.editsKept}
      <Line icon="edit" title={text.import.edits(plan.editsKept)} text={text.import.editsText} />
    {/if}
    {#if route === 'media' && confirmed}
      <Line icon="check" title={text.import.confirmed(confirmed)} text={text.import.confirmedText}>
        {#snippet end()}{@render change(text.import.changeMatches, () =>
            wizard.go('matches'),
          )}{/snippet}
      </Line>
    {/if}
    {#if route !== 'media' && plan.familiarGames}
      <Line
        icon="changed"
        title={text.import.familiar(plan.familiarGames)}
        text={text.import.familiarText}
      >
        {#snippet end()}
          <Button kind="link" onclick={() => wizard.check()}>{text.import.checkThem}</Button>
        {/snippet}
      </Line>
    {/if}
    {#if route === 'media' && plan.notInVault && !wizard.limit && !wizard.collection?.noGameFiles}
      <Line
        icon="stack"
        title={text.import.notInVault(plan.notInVault)}
        text={text.import.notInVaultText(name)}
      >
        {#snippet end()}
          <Button kind="link" onclick={chooseFrom}>{text.import.chooseFrom}</Button>
        {/snippet}
      </Line>
    {/if}
    {#if later}
      <Line icon="unknown" title={text.import.questions(later)} text={text.import.questionsText} />
    {/if}
    {#if plan.saves?.files}
      <Line
        icon="shield"
        title={text.import.savesStay(plan.saves.place)}
        text={text.import.keepCard}
      />
    {/if}
  </div>
</section>
<Dock {plan}>
  {#snippet left()}<small role="status">{blocked}</small>{/snippet}
  <Button kind="plain" icon="prev" onclick={() => wizard.back()}>{text.import.back}</Button>
  <Button
    kind="primary"
    icon="import"
    disabled={wizard.waiting || plan.blockers.length > 0}
    onclick={() => wizard.start()}
  >
    {text.import.start}
  </Button>
</Dock>

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 1px;
    margin: 0;
    border: 1px solid var(--line);
    border-radius: 9px;
    background: var(--line);
    overflow: hidden;
  }
  .stats > div {
    display: flex;
    flex-direction: column-reverse;
    padding: 16px 18px;
    background: var(--bar);
  }
  dt {
    font-size: 12.5px;
    color: var(--muted);
  }
  dd {
    margin: 0;
    font-size: 21px;
    line-height: 1.35;
    font-weight: 650;
    letter-spacing: -0.02em;
  }
  .kinds h3 {
    font-size: 14px;
  }
  ul {
    margin: 4px 0 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: grid;
    grid-template-columns: 1.25fr 1fr 1fr;
    align-items: center;
    gap: 8px;
    padding: 9px 0;
    border-bottom: 1px solid var(--line);
  }
  .name,
  .hint {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .amount {
    text-align: right;
  }
  .amount small {
    display: block;
  }
  .hint {
    font-size: 12.5px;
    color: var(--muted);
  }
  .hint :global(svg) {
    color: var(--accent);
  }
  .hint.warn,
  .hint.warn :global(svg) {
    color: var(--warn);
  }
  @media (max-width: 640px) {
    .stats > div {
      padding: 10px;
    }
    dd {
      font-size: 16px;
    }
    li {
      font-size: 12px;
    }
  }
</style>
