<script lang="ts">
  import { tick } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes } from '../../lib/format'
  import { markedMedia, mediaIcon } from '../../lib/media'
  import { text } from '../../lib/text'
  import type { GameDetails, LocateTarget, MediaType } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Locate from '../../parts/Locate.svelte'
  import Row from '../../parts/Row.svelte'
  import Status from '../../parts/Status.svelte'
  import RemoveDialog from '../vault/RemoveDialog.svelte'
  import SystemDialog from '../vault/SystemDialog.svelte'
  import TagDialog from '../vault/TagDialog.svelte'
  import EditDetails, { hasDraft } from './EditDetails.svelte'
  import GameFiles from './GameFiles.svelte'
  import GameSaves from './GameSaves.svelte'
  import { find } from '../find/words'
  import Gallery from './Gallery.svelte'
  import ManageMedia from './ManageMedia.svelte'
  import MediaSection from './MediaSection.svelte'
  import Metadata from './Metadata.svelte'
  import PictureChoices from './PictureChoices.svelte'
  import PictureView from './PictureView.svelte'
  import { mainOf } from './values'

  /** Everything about one game: beside the list, under it, or inside a dialog. */
  interface Props {
    gameId: number
    layout?: 'side' | 'bottom' | 'dialog'
    /** The kind of media to show first. */
    media?: MediaType
  }
  let { gameId, layout = 'side', media = 'cover' }: Props = $props()

  let game = $state.raw<GameDetails | null>(null)
  let pane: HTMLElement
  let metadata = $state<HTMLElement>()
  let artwork = $state<HTMLElement>()
  let files = $state<ReturnType<typeof GameFiles>>()
  let saves = $state<ReturnType<typeof GameSaves>>()

  const cover = $derived(game && mainOf(game.media, 'cover'))
  let failedCover = $state<number | null>(null)
  const thumbnail = $derived(
    cover && cover.status !== 'missing' && cover.fileId !== failedCover
      ? api.pictureUrl(cover.fileId, 'small')
      : null,
  )

  function jump(section: HTMLElement | undefined) {
    section?.focus({ preventScroll: true })
    section?.scrollIntoView?.({ block: 'start' })
  }

  /** Another game starts with the first kind again. */
  let kind = $derived.by<MediaType>(() => {
    void gameId
    return media
  })
  const kinds = $derived([
    ...new Set([...markedMedia, media, ...(game?.media ?? []).map((file) => file.kind)]),
  ])

  // The dialogs keep the game they were opened for, so a draft survives changes in the list.
  type Open =
    | {
        dialog: 'edit' | 'more' | 'tags' | 'system' | 'remove' | 'picture' | 'manage'
        game: GameDetails
      }
    | { dialog: 'locate'; target: LocateTarget }
  let open = $state.raw<Open | null>(null)
  const close = () => (open = null)

  $effect(() => {
    let current = true
    // Also runs after every change of the library, because the summary is new then.
    void app.summary
    api.gameDetails(gameId).then(
      (details) => current && show(details),
      (error) => {
        if (!current) return
        game = null
        // It was just removed, and the list goes on to another one.
        if (error.kind !== 'invalid') app.fail(error)
      },
    )
    return () => (current = false)
  })

  function show(details: GameDetails) {
    if (details.id === gameId) {
      // A new selection starts at its title. Edits keep the section being worked on in view.
      if (pane && game?.id !== details.id) pane.scrollTop = 0
      game = details
    }
    if (open && 'game' in open && open.game.id === details.id) open = { ...open, game: details }
    if (!open && hasDraft(details.id)) open = { dialog: 'edit', game: details }
  }

  async function run(work: Promise<void>) {
    try {
      await work
    } catch (error) {
      app.fail(error)
    }
  }

  let tags = $state<HTMLElement>()
  async function removeTag(game: GameDetails, name: string) {
    await run(api.changeTags([game.id], [], [name]))
    // The button that had the focus is gone.
    await tick()
    tags?.querySelector<HTMLElement>('.new')?.focus()
  }

  function openMedia(game: GameDetails) {
    const manual = kind === 'manual' && mainOf(game.media, kind)
    if (manual) void run(api.openFile(manual.fileId))
    else open = { dialog: 'picture', game }
  }

  const fileOnDisk = (game: GameDetails) =>
    game.files.find((file) => file.id !== null && file.status !== 'missing')
</script>

{#snippet issue(game: GameDetails)}
  {const issue = $derived(game.issue)}
  {#if issue?.fix === 'locate'}
    <Button kind="link" onclick={() => (open = { dialog: 'locate', target: issue.target })}>
      {game.missingDisc ? text.details.locateDisc(game.missingDisc) : text.details.locateFile}
    </Button>
  {:else if issue?.fix === 'compare'}
    <Button kind="link" onclick={() => app.go({ name: 'attention', item: issue.problemId })}>
      {text.details.compare}
    </Button>
  {:else if issue?.fix === 'review'}
    <Button
      kind="link"
      onclick={() => app.go({ name: 'attention', item: String(issue.questionId) })}
    >
      {text.details.reviewMatch}
    </Button>
  {/if}
{/snippet}

<aside aria-label={text.details.label} class={layout} bind:this={pane}>
  {#if game}
    <div class="identity">
      <div class="head">
        {#if thumbnail}
          <img class="haze" src={thumbnail} alt="" />
          <img
            class="cover"
            src={thumbnail}
            alt=""
            onerror={() => (failedCover = cover?.fileId ?? null)}
          />
        {:else}
          <div class="cover fallback" aria-hidden="true">
            <Icon name={mediaIcon('physical_media', game.system)} size={26} />
          </div>
        {/if}
        <div class="title">
          <h3>{game.title}</h3>
          <small>
            {[
              app.systemName(game.system),
              game.region,
              game.fields.find(({ field }) => field === 'revision')?.value,
              game.bytes && bytes(game.bytes),
            ]
              .filter(Boolean)
              .join(' · ')}
          </small>
          <div class="line status">
            <Status status={game.status} missingDisc={game.missingDisc} set={game.arcadeSet} />
            {@render issue(game)}
          </div>
        </div>
        <div class={['favorite', { on: game.favorite }]}>
          <Button
            kind="icon"
            label={game.favorite ? text.details.dropFavorite : text.details.addFavorite}
            onclick={() => game && run(api.setFavorite([game.id], !game.favorite))}
          >
            <Icon name="star" filled={game.favorite} />
          </Button>
        </div>
      </div>
      <div class="commands">
        <Button
          kind="primary"
          icon="edit"
          onclick={() => game && (open = { dialog: 'edit', game })}
        >
          {game.edited && !game.issue ? text.vault.edited : text.details.edit}
        </Button>
        <Button
          kind="plain"
          icon="search"
          label={find.fromDetails}
          onclick={() => game && app.go({ name: 'find', games: [game.id], scope: 'one' })}
        >
          {find.fromTicked}
        </Button>
        <Button
          kind="plain"
          icon="export"
          label={text.details.exportGame}
          onclick={() => game && app.go({ name: 'export', games: [game.id] })}
        >
          {text.shell.export}
        </Button>
        <Button
          kind="icon"
          icon="more"
          label={text.details.moreFor(game.title)}
          onclick={() => game && (open = { dialog: 'more', game })}
        />
      </div>
    </div>
    {#if layout === 'side'}
      <div class="jumps">
        <button type="button" onclick={() => jump(metadata)}>
          <Icon name="list" size={14} />{text.details.metadata}
        </button>
        <button type="button" onclick={() => files?.reveal()}>
          <Icon name="folder" size={14} />Files
        </button>
        {#if game.saves.length}
          <button type="button" onclick={() => saves?.reveal()}>
            <Icon name="shield" size={14} />{text.saves.title}
          </button>
        {/if}
        <button type="button" onclick={() => jump(artwork)}>
          <Icon name="image" size={14} />{text.details.media}
        </button>
      </div>
    {/if}
    <div class="details">
      <div class="tags" bind:this={tags}>
        {#each game.tags as tag (tag.id)}
          <button
            type="button"
            class="chip"
            aria-label={text.details.removeTag(tag.name)}
            title={text.details.removeTag(tag.name)}
            onclick={() => game && removeTag(game, tag.name)}
          >
            {tag.name}<Icon name="close" size={13} />
          </button>
        {/each}
        <button
          type="button"
          class="chip new"
          aria-label={text.details.addTagLabel}
          onclick={() => game && (open = { dialog: 'tags', game })}
        >
          <Icon name="plus" size={13} />{text.details.addTag}
        </button>
      </div>
      {#key game.id}
        <div bind:this={metadata} tabindex="-1"><Metadata {game} /></div>
        <GameFiles bind:this={files} {game} onchange={show} />
      {/key}
      <GameSaves bind:this={saves} {game} onchange={show} />
    </div>
    <div class="media" tabindex="-1" bind:this={artwork}>
      <MediaSection
        {game}
        {kinds}
        bind:kind
        onmanage={() => game && (open = { dialog: 'manage', game })}
      >
        <Gallery
          {game}
          {kinds}
          bind:kind
          onopen={() => game && openMedia(game)}
          onadd={() => game && (open = { dialog: 'manage', game })}
        />
      </MediaSection>
      {#key `${game.id} ${kind}`}<PictureChoices {game} {kind} />{/key}
    </div>
  {/if}
</aside>

{#if open?.dialog === 'edit'}
  <EditDetails game={open.game} onsaved={show} onclose={close} />
{:else if open?.dialog === 'manage'}
  <ManageMedia game={open.game} {kinds} {kind} onchange={show} onclose={close} />
{:else if open?.dialog === 'picture'}
  <PictureView game={open.game} {kind} onchange={show} onclose={close} />
{:else if open?.dialog === 'locate'}
  <Locate target={open.target} onclose={close} />
{:else if open?.dialog === 'tags'}
  <TagDialog gameIds={[open.game.id]} name={open.game.title} onclose={close} />
{:else if open?.dialog === 'system'}
  <SystemDialog gameIds={[open.game.id]} onclose={close} />
{:else if open?.dialog === 'remove'}
  <RemoveDialog gameIds={[open.game.id]} onclose={close} />
{:else if open?.dialog === 'more'}
  {const { game } = $derived(open)}
  {const file = $derived(fileOnDisk(game))}
  <Dialog title={game.title} onclose={close}>
    <div class="choices">
      <Row
        icon="folder"
        title={text.details.showInFolder}
        text={file?.path ?? text.details.noFile}
        disabled={!file}
        onclick={() => {
          if (file?.id != null) void run(api.showFile(file.id))
          close()
        }}
      />
      <Row
        icon="edit"
        title={text.details.edit}
        onclick={() => (open = { dialog: 'edit', game })}
      />
      <Row
        icon="tag"
        title={text.details.editTags}
        onclick={() => (open = { dialog: 'tags', game })}
      />
      <Row
        icon="folder"
        title={text.vault.changeSystem}
        text={text.vault.changeSystemText}
        onclick={() => (open = { dialog: 'system', game })}
      />
      <Row
        icon="remove"
        title={text.vault.remove}
        text={text.vault.removeText}
        onclick={() => (open = { dialog: 'remove', game })}
      />
    </div>
  </Dialog>
{/if}

<style>
  aside {
    --poster: 120px;
    --edge: clamp(12px, 1.4cqw, 18px);
    flex: 0 0 clamp(325px, 30cqw, 410px);
    overflow-y: auto;
    background: var(--raised);
    border-left: 1px solid var(--line);
    scroll-padding-block: 46px 8px;
  }

  /* The title stays readable on a fixed dark surface regardless of the cover. */
  .head {
    --muted: #d6e2ed;
    --good: #86ebc6;
    --bad: #ffb49e;
    --warn: #ffcf8d;
    --info: #d6c7ff;
    --accent: #a2f3dd;
    --soft: #ffffff1a;
    display: flex;
    align-items: center;
    gap: 12px;
    position: relative;
    isolation: isolate;
    overflow: hidden;
    padding: 16px var(--edge);
    color: #fff;
    background: linear-gradient(115deg, #23465a, #14283d 68%, #1a3346);
  }
  .head::after {
    content: '';
    position: absolute;
    right: 12px;
    bottom: 0;
    width: 38px;
    height: 4px;
    transform: skew(-28deg);
    background: linear-gradient(
      90deg,
      #67d7bf 40%,
      transparent 40% 47%,
      #ffd181 47% 72%,
      transparent 72% 79%,
      #ff8858 79%
    );
  }
  .haze {
    position: absolute;
    z-index: -1;
    width: 70%;
    height: 160%;
    left: -12%;
    object-fit: cover;
    opacity: 0.23;
    filter: blur(22px);
    mask-image: linear-gradient(90deg, black 30%, transparent);
  }
  .cover {
    width: 54px;
    height: 68px;
    flex: none;
    object-fit: contain;
    border-radius: 4px;
    filter: drop-shadow(0 3px 5px #050c2080);
  }
  .fallback {
    display: grid;
    place-items: center;
    background: linear-gradient(
      145deg,
      #27475b 57%,
      #68d9be 57% 62%,
      #f5bc70 62% 67%,
      #f58256 67% 72%,
      #142739 72%
    );
    color: #e1f1f5;
    border: 1px solid #ffffff44;
    padding-bottom: 12px;
  }
  .title {
    flex: 1;
  }
  h3 {
    margin-bottom: 4px;
    font-size: 19px;
    line-height: 1.15;
    letter-spacing: -0.022em;
  }
  .favorite {
    flex: none;
    align-self: flex-start;
  }
  .favorite :global(button) {
    border: 1px solid #ffffff40;
    background: #0a152b40;
  }
  .favorite.on :global(button) {
    color: #ffd36c;
  }
  .status {
    margin-top: 6px;
    gap: 3px 9px;
  }
  .status :global(button) {
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .commands,
  .jumps {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 3px;
    padding: 9px 10px;
    border-bottom: 1px solid var(--line);
  }
  .commands :global(button:not(.icon)) {
    flex: auto;
    min-height: 30px;
    gap: 5px;
    font-size: 12px;
    padding: 5px 6px;
  }
  .media:focus-visible {
    outline-offset: -3px;
  }
  .jumps {
    position: sticky;
    top: 0;
    z-index: 1;
    background: var(--bar);
    padding: 3px 6px;
  }
  .jumps button {
    display: flex;
    flex: auto;
    align-items: center;
    justify-content: center;
    gap: 5px;
    color: var(--muted);
    min-height: 29px;
    font-size: 12px;
  }
  .jumps button :global(svg) {
    color: var(--accent);
  }
  .tags {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    padding-bottom: 12px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: 24px;
    padding: 3px 7px;
    border: 1px solid transparent;
    border-radius: var(--radius);
    font-size: 12px;
    background: var(--soft);
  }
  .chip:not(:disabled):hover {
    background: var(--line);
  }
  .chip :global(svg) {
    color: var(--muted);
  }
  .new {
    color: var(--muted);
    background: transparent;
    border: 1px dashed var(--field);
  }
  .details,
  .media {
    padding: 12px var(--edge);
  }
  .details {
    padding-bottom: 0;
  }
  .media {
    border-top: 1px solid var(--line);
    background: var(--bar);
  }
  aside :global(.kicker) {
    margin-bottom: 8px;
  }
  aside :global(.kicker h4) {
    color: var(--text);
    margin: 0;
    font-size: 14px;
    font-weight: 660;
    text-transform: none;
    letter-spacing: -0.01em;
  }
  aside :global(.kicker span) {
    color: var(--accent);
    background: var(--tint);
    font-weight: 620;
    padding: 2px 7px;
    border-radius: 4px;
    letter-spacing: 0.01em;
  }

  .bottom,
  .dialog {
    display: grid;
    grid-template-columns: 1fr 1fr;
    border-left: 0;
    scroll-padding-block: 8px;
  }
  .bottom {
    max-height: 50%;
    flex: 0 1 auto;
    border-top: 1px solid var(--line);
  }
  .dialog {
    --poster: 150px;
    overflow: visible;
    background: none;
  }
  :is(.bottom, .dialog) .identity {
    grid-column: 1 / -1;
  }
  :is(.bottom, .dialog) .media {
    border-top: 0;
    border-left: 1px solid var(--line);
  }
  @media (min-width: 676px) {
    aside.dialog {
      margin: -16px calc(-1 * var(--gutter));
    }
    .dialog .commands {
      justify-content: flex-end;
      gap: 6px;
      padding: 8px var(--edge);
    }
    .dialog .commands :global(button:not(.icon)) {
      flex: none;
      padding-inline: 11px;
      font-size: 13px;
    }
    .dialog .commands :global(.primary) {
      margin-right: auto;
    }
    .dialog .details {
      padding-bottom: 16px;
    }
  }
  @media (min-width: 1090px) {
    .bottom {
      grid-template-columns: 1.08fr 1fr 1fr;
    }
    .bottom .identity {
      grid-column: auto;
      border-right: 1px solid var(--line);
    }
  }
  @media (max-width: 1040px) {
    .side {
      flex-basis: 292px;
    }
  }
  @media (max-width: 1140px) {
    :is(.bottom, .side) .commands :global(.plain svg) {
      display: none;
    }
  }
  @media (max-width: 675px) {
    .side,
    .bottom {
      display: block;
      flex: 0 0 auto;
      max-height: none;
      overflow: visible;
      border-left: 0;
      border-top: 1px solid var(--line);
    }
    .dialog {
      --poster: 108px;
      grid-template-columns: 1fr;
    }
    .dialog .head {
      border-radius: var(--radius);
    }
    .dialog .media {
      grid-row: 2;
    }
    .jumps {
      position: static;
    }
    :is(.bottom, .dialog) .media {
      border-left: 0;
      border-top: 1px solid var(--line);
    }
  }
</style>
