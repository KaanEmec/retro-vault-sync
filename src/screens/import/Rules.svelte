<script lang="ts">
  import { app } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import { bytes } from '../../lib/format'
  import { text } from '../../lib/text'
  import type { KindPlan, KindRule } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Select from '../../parts/Select.svelte'
  import Dock from './Dock.svelte'
  import { limitName } from './limit'
  import {
    allKinds,
    allWith,
    common,
    isMedia,
    kindIcon,
    kindName,
    positions,
    videosOnly,
    type Rules,
  } from './rules'
  import Track from './Track.svelte'
  import { wizard } from './wizard.svelte'

  /** What comes in of each kind of media and each detail. Every change asks for a new plan, so
   *  the numbers are those of the import. */
  const id = $props.id()
  const plan = $derived(wizard.plan!)
  const choices = $derived(wizard.choices!)
  let page = $state<'media' | 'details'>('media')
  let pointed = $state<KindRule | null>(null)
  let ask = $state<'guide' | 'overwrite' | 'videos' | null>(null)

  const ruleOf = (kind: KindPlan['kind']) => wizard.ruleOf(kind)
  const isSkipped = ({ kind }: KindPlan) => ruleOf(kind) === 'skip'
  const pages = $derived({
    media: wizard.kinds.filter(({ kind }) => isMedia(kind)),
    details: wizard.kinds.filter(({ kind }) => !isMedia(kind)),
  })
  const shown = $derived(pages[page])
  /** Without a game of the vault in it, a kind can only come or stay. */
  const onlyNew = $derived(plan.newGames > 0 && !plan.existingGames)
  const stops = $derived(
    positions.filter((rule) =>
      onlyNew ? rule === 'skip' || rule === 'fill' : rule !== 'beside' || page === 'media',
    ),
  )
  const names = $derived(
    onlyNew ? { ...text.import.positions, fill: text.import.include } : text.import.positions,
  )
  const onTrack = (rule: KindRule | null) =>
    rule && onlyNew && rule !== 'skip' ? ('fill' as const) : rule
  const shared = $derived(
    onTrack(
      common(
        shown.map(({ kind }) => kind),
        (kind) => onTrack(ruleOf(kind))!,
      ),
    ),
  )
  const preset = $derived.by(() => {
    const rule = common(allKinds, ruleOf)
    return rule === 'fill' || rule === 'overwrite' || rule === 'ask' ? rule : 'custom'
  })
  const isVideosOnly = $derived(
    Object.entries(videosOnly()).every(([kind, rule]) => ruleOf(kind as KindPlan['kind']) === rule),
  )
  const amount = (kinds: KindPlan[]) => kinds.reduce((sum, { planned }) => sum + planned, 0)
  const files = $derived(amount(pages.media))
  const details = $derived(amount(pages.details))
  const nothing = $derived(!plan.unanswered && plan.blockers.includes('nothing_new'))
  /** Before games are chosen there are rules, but nothing to count. */
  const noGames = $derived(!plan.newGames && !plan.existingGames)
  const noRoom = $derived(plan.blockers.includes('space'))
  const explained = $derived(pointed && stops.includes(pointed) ? pointed : null)

  /** Sets rows of this page. All of it also means the kinds that the chosen games lack. */
  function set(kinds: KindPlan['kind'][], rule: KindRule) {
    wizard.setRules(Object.fromEntries(kinds.map((kind) => [kind, rule])))
  }
  const wholePage = $derived(allKinds.filter((kind) => isMedia(kind) === (page === 'media')))

  function setAll(rules: Rules) {
    ask = null
    wizard.setRules(rules)
  }
  function choosePreset(value: typeof preset) {
    if (value === 'overwrite') ask = 'overwrite'
    else if (value !== 'custom') setAll(allWith(value))
  }
  function chooseVideos() {
    page = 'media'
    setAll(videosOnly())
  }
</script>

<section class="body rules">
  <div class="head">
    <div>
      <h2 {@attach arrive}>{text.import.steps.rules}</h2>
      <p class="muted">
        {[
          wizard.limit
            ? `${text.import.scopes[choices.route]}, ${limitName(wizard.limit)}`
            : text.import.scopes[choices.route],
          plan.existingGames && text.import.matched(plan.existingGames),
          plan.newGames && text.import.newGames(plan.newGames),
        ]
          .filter(Boolean)
          .join(' · ')}
      </p>
    </div>
    <Button kind="link" icon="unknown" aria-haspopup="dialog" onclick={() => (ask = 'guide')}>
      {text.import.guide}
    </Button>
  </div>

  <div class="tools">
    <div class="tabs" role="group" aria-label={text.import.ruleType}>
      {#each ['media', 'details'] as const as one (one)}
        {const kinds = $derived(pages[one])}
        <button type="button" aria-pressed={page === one} onclick={() => (page = one)}>
          <Icon name={one === 'media' ? 'image' : 'doc'} />
          {text.import.kindPages[one]}
          <span>{kinds.filter((kind) => !isSkipped(kind)).length}/{kinds.length}</span>
        </button>
      {/each}
    </div>
    <div class="bulk">
      <Button
        icon="video"
        aria-pressed={isVideosOnly}
        title={text.import.videosOnlyText}
        disabled={!pages.media.some(({ kind }) => kind === 'video')}
        onclick={() => (plan.newGames ? (ask = 'videos') : chooseVideos())}
      >
        {text.import.videosOnly}
      </Button>
      {#if !onlyNew}
        <Select
          label={text.import.preset}
          value={preset}
          options={(['custom', 'fill', 'overwrite', 'ask'] as const)
            .filter((value) => value !== 'custom' || preset === 'custom')
            .map((value) => ({ value, label: text.import.presets[value] }))}
          onchoose={choosePreset}
        />
      {/if}
      <Button
        kind="icon"
        icon="undo"
        label={text.import.undoRule}
        disabled={!wizard.undoable.length}
        onclick={() => wizard.undoRules()}
      />
      <Button
        kind="icon"
        icon="refresh"
        label={text.import.resetRules}
        disabled={preset === 'fill'}
        onclick={() => setAll(allWith('fill'))}
      />
    </div>
  </div>

  {#snippet row(kind: KindPlan)}
    {const rule = $derived(onTrack(ruleOf(kind.kind)))}
    {const media = $derived(isMedia(kind.kind))}
    <div class="row" data-rule={rule}>
      <div class="name">
        <Icon name={kindIcon(kind.kind)} size={17} />
        <span>
          {kindName(kind.kind)}
          {#if !onlyNew && !noGames}<small id="{id}-{kind.kind}">
              {text.import.differ(kind.differ)}
            </small>{/if}
        </span>
      </div>
      <div>
        <Track
          label={kindName(kind.kind)}
          {stops}
          {names}
          value={rule}
          describedby="{id}-{kind.kind} {id}-{kind.kind}-planned"
          onpick={(rule) => set([kind.kind], rule)}
          onpoint={(rule) => (pointed = rule)}
        />
      </div>
      <span class="count" id="{id}-{kind.kind}-planned">
        {#if rule === 'skip' || noGames}
          <span aria-hidden="true">—</span>
        {:else}
          {media ? text.import.fileCount(kind.planned) : text.import.fieldCount(kind.planned)}
          {#if kind.unanswered}
            <small>{text.import.toAsk(kind.unanswered)}</small>
          {:else if kind.bytes}
            <small>{bytes(kind.bytes)}</small>
          {/if}
        {/if}
      </span>
    </div>
  {/snippet}

  <div class="rowset">
    <div class="pin">
      <div class="row labels" aria-hidden="true">
        <span class="name">{text.import.rowNames[page]}</span>
        <div class="stops" style:--n={stops.length}>
          {#each stops as stop (stop)}<span>{names[stop]}</span>{/each}
        </div>
        <span class="count">{text.import.planned}</span>
      </div>
      <div class="row all" title={text.import.allText}>
        <div class="name">
          <Icon name="stack" size={17} />
          <span>
            {page === 'media' ? text.import.allMedia : text.import.allDetails}
            {#if !shared && shown.length}<small>{text.import.mixed}</small>{/if}
          </span>
        </div>
        <div>
          <Track
            label={page === 'media' ? text.import.allMedia : text.import.allDetails}
            {stops}
            {names}
            value={shared}
            describedby="{id}-planned"
            onpick={(rule) => set(wholePage, rule)}
            onpoint={(rule) => (pointed = rule)}
          />
        </div>
        <span class="count" id="{id}-planned">
          {#if noGames}
            <span aria-hidden="true">—</span>
          {:else}
            {page === 'media' ? text.import.fileCount(files) : text.import.fieldCount(details)}
          {/if}
        </span>
      </div>
    </div>
    {#each shown as kind (kind.kind)}{@render row(kind)}{/each}
  </div>

  <p class="explain">
    <Icon name="shield" />
    <span>
      {#if plan.editsKept}{text.import.protectedChoices(plan.editsKept)}{/if}
      {#if explained}
        <b>{names[explained]}</b> ·
        {onlyNew && explained === 'fill'
          ? text.import.includeText
          : text.import.guideText[explained]}
      {:else}
        {text.import.keep}
        {#if plan.newGames}{text.import.skipNote}{/if}
      {/if}
    </span>
  </p>
</section>

<Dock>
  {#snippet left()}
    <div class="stat" role="status">
      {#if noGames}
        <b>{text.import.noGamesYet}</b>
        <small>{text.import.noGamesYetText}</small>
      {:else if nothing}
        <b>{text.import.nothingSelected}</b>
        <small>{text.import.includeKind}</small>
      {:else}
        <b>{text.import.planTotal(files, details, plan.neededBytes)}</b>
        <small class={{ over: noRoom }}>
          {#if noRoom}
            {app.vault?.state === 'open' ? text.import.noSpaceLater : text.import.noSpaceFirst}
          {:else}
            {[
              plan.unanswered
                ? text.import.toReview(plan.unanswered)
                : text.import.replacements(plan.replaced),
              plan.newGames && text.import.newGameCount(plan.newGames),
              plan.vaultPath && text.import.available(plan.freeBytes),
            ]
              .filter(Boolean)
              .join(' · ')}
          {/if}
        </small>
      {/if}
    </div>
  {/snippet}
  <Button kind="link" onclick={() => wizard.cancelRules()}>{text.import.cancelRules}</Button>
  {#if wizard.aside}
    <Button kind="primary" icon="check" onclick={() => wizard.back()}>{text.import.done}</Button>
  {:else}
    <Button icon="prev" onclick={() => wizard.back()}>{text.import.back}</Button>
    <Button
      kind="primary"
      icon="arrow"
      disabled={wizard.waiting || nothing}
      onclick={() => wizard.next()}
    >
      {plan.unanswered ? text.import.compareCount(plan.unanswered) : text.import.steps.summary}
    </Button>
  {/if}
</Dock>

{#if ask === 'guide'}
  <Dialog title={text.import.steps.rules} onclose={() => (ask = null)}>
    <dl>
      {#each positions as rule (rule)}
        <dt data-rule={rule}>{text.import.positions[rule]}</dt>
        <dd>
          {text.import.guideText[rule]}
          {#if rule === 'beside'}{text.import.mediaOnly}{/if}
        </dd>
      {/each}
    </dl>
    <p class="explain"><Icon name="shield" /><span>{text.import.guideKeep}</span></p>
  </Dialog>
{:else if ask === 'overwrite'}
  <Dialog title={text.import.overwriteTitle} onclose={() => (ask = null)}>
    <p>{text.import.overwriteText}</p>
    {#snippet actions()}
      <Button onclick={() => (ask = null)}>{text.import.cancelRules}</Button>
      <Button kind="primary" onclick={() => setAll(allWith('overwrite'))}>
        {text.import.useOverwrite}
      </Button>
    {/snippet}
  </Dialog>
{:else if ask === 'videos'}
  <Dialog title={text.import.videosTitle} onclose={() => (ask = null)}>
    <p>{text.import.videosKeep(plan.newGames)}</p>
    <p>{text.import.videosScope}</p>
    {#snippet actions()}
      <Button onclick={() => wizard.toScope()}>{text.import.changeScope}</Button>
      <Button kind="primary" onclick={chooseVideos}>{text.import.keepGames}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .head,
  .tools,
  .bulk,
  .name {
    display: flex;
    align-items: center;
  }
  .head {
    justify-content: space-between;
    gap: 12px;
  }
  .head p {
    margin-top: 3px;
  }
  .head :global(.link) {
    font-size: 13px;
  }
  .tools {
    flex-wrap: wrap;
    gap: 8px;
  }
  .bulk {
    gap: 5px;
    margin-inline-start: auto;
  }
  .tabs {
    display: flex;
    gap: 3px;
    padding: 3px;
    border: 1px solid var(--line);
    border-radius: 7px;
    background: var(--soft);
  }
  .tabs button {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    min-height: 29px;
    padding: 5px 12px;
    font-weight: 570;
    color: var(--muted);
  }
  .tabs button span {
    font-size: 12px;
    color: var(--muted);
  }
  .tabs [aria-pressed='true'] {
    background: var(--raised);
    color: var(--text);
    box-shadow: 0 1px 4px #06152817;
  }

  :global([data-rule='skip']) {
    --ink: var(--muted);
  }
  :global([data-rule='fill']) {
    --ink: var(--accent);
  }
  :global([data-rule='beside']) {
    --ink: var(--info);
  }
  :global([data-rule='overwrite']) {
    --ink: var(--sun);
  }
  :global([data-rule='ask']) {
    --ink: var(--mark-0);
  }

  .rowset {
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .row {
    display: grid;
    grid-template-columns: clamp(149px, 16vw, 209px) minmax(0, 1fr) 90px;
    align-items: center;
    gap: 6px;
    min-height: 54px;
    border-bottom: 1px solid var(--line);
    /* Room for the pinned rows when a row gets the focus. */
    scroll-margin-top: 90px;
  }
  .row:last-child {
    border-bottom: none;
  }
  .row[data-rule]:hover,
  .row[data-rule]:focus-within {
    background: color-mix(in srgb, var(--accent) 5%, var(--bg));
  }
  .name {
    gap: 11px;
    min-width: 0;
    padding-left: 11px;
    font-weight: 570;
  }
  .row small {
    display: block;
    font-size: 11.5px;
    font-weight: 400;
    color: var(--muted);
  }
  [data-rule] > .name > :global(svg) {
    color: var(--ink);
  }
  .row[data-rule='skip'] :is(.name, .count) {
    color: var(--muted);
  }
  .count {
    padding-right: 12px;
    text-align: right;
    font-size: 12.5px;
    font-weight: 580;
  }
  .pin {
    position: sticky;
    top: -1px;
    z-index: 2;
    border-bottom: 1px solid var(--line);
    border-radius: 8px 8px 0 0;
    background: var(--bar);
  }
  .labels {
    min-height: 38px;
    font-size: 12px;
    color: var(--muted);
  }
  .labels > * {
    font-size: inherit;
    font-weight: 600;
  }
  .stops {
    display: grid;
    grid-template-columns: repeat(var(--n), 1fr);
    text-align: center;
  }
  .all {
    min-height: 46px;
  }
  .all .name {
    font-weight: 650;
  }
  .all .name > :global(svg) {
    color: var(--accent);
  }

  .explain {
    display: flex;
    gap: 7px;
    min-height: 32px;
    font-size: 12.5px;
    color: var(--muted);
  }
  .explain :global(svg) {
    margin-top: 1px;
    color: var(--accent);
  }
  .explain b {
    color: var(--text);
  }
  .stat > * {
    display: block;
  }
  .stat .over {
    color: var(--bad);
  }
  dt {
    margin-top: 12px;
    font-weight: 620;
    color: var(--ink);
  }
  dd {
    margin: 2px 0 0;
  }
  dl + .explain {
    margin-top: 16px;
  }

  @media (max-width: 1050px) {
    .row {
      grid-template-columns: 146px minmax(0, 1fr) 78px;
      gap: 2px;
    }
    .name {
      gap: 8px;
    }
    .count {
      padding-right: 8px;
    }
  }
  @media (max-height: 755px) and (min-width: 641px) {
    .rules {
      gap: 10px;
      padding-top: 15px;
    }
    .row {
      min-height: 49px;
    }
    .all {
      min-height: 43px;
    }
    .labels {
      min-height: 38px;
    }
  }
  @media (max-width: 640px) {
    .row {
      grid-template-columns: minmax(94px, 1fr) minmax(160px, 1.5fr) 63px;
      min-height: 62px;
      scroll-margin-top: 58px;
    }
    .name {
      padding-left: 7px;
      font-size: 12px;
    }
    .name > :global(svg),
    .tabs :global(svg),
    .bulk :global(.edge svg),
    .labels {
      display: none;
    }
    .all {
      min-height: 55px;
    }
    .count,
    .row small {
      font-size: 11.5px;
    }
    .tabs,
    .tabs button,
    .bulk {
      flex: 1 1 auto;
    }
    .tabs button {
      padding-inline: 7px;
    }
    .bulk {
      justify-content: space-between;
    }
  }
  @media (max-width: 420px) {
    .row {
      grid-template-columns: 94px minmax(0, 1fr) 52px;
    }
  }
  @media (max-height: 490px) {
    .pin {
      position: static;
    }
  }
</style>
