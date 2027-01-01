<script lang="ts">
  import { tick } from 'svelte'
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { bytes } from '../../lib/format'
  import { markedMedia } from '../../lib/media'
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
    if (details.id === gameId) game = details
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
  {:else}
    <Button kind="link" icon="edit" onclick={() => (open = { dialog: 'edit', game })}>
      {game.edited ? text.vault.edited : text.details.edit}
    </Button>
  {/if}
{/snippet}

<aside aria-label={text.details.label} class={layout}>
  {#if game}
    <div class="identity">
      <Gallery
        {game}
        {kinds}
        bind:kind
        onopen={() => game && openMedia(game)}
        onadd={() => game && (open = { dialog: 'manage', game })}
      />
      {#key `${game.id} ${kind}`}<PictureChoices {game} {kind} />{/key}
      <div class="head">
        <div>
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
      <div class="between status">
        <Status status={game.status} missingDisc={game.missingDisc} set={game.arcadeSet} />
        {@render issue(game)}
      </div>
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
        <span class="end">
          {#if game.issue}
            <Button
              kind="icon"
              icon="edit"
              label={text.details.edit}
              onclick={() => game && (open = { dialog: 'edit', game })}
            />
          {/if}
          <Button
            kind="icon"
            icon="more"
            label={text.details.moreFor(game.title)}
            onclick={() => game && (open = { dialog: 'more', game })}
          />
        </span>
      </div>
    </div>
    <div class="inventory">
      {#key game.id}<Metadata {game} />{/key}
      <MediaSection
        {game}
        {kinds}
        bind:kind
        onmanage={() => game && (open = { dialog: 'manage', game })}
      />
    </div>
    <div class="related">
      {#key game.id}<GameFiles {game} onchange={show} />{/key}
      <GameSaves {game} onchange={show} />
      <div class="export">
        <Button icon="export" onclick={() => game && app.go({ name: 'export', games: [game.id] })}>
          {text.details.exportGame}
        </Button>
        <Button
          icon="search"
          onclick={() => game && app.go({ name: 'find', games: [game.id], scope: 'one' })}
        >
          {find.fromDetails}
        </Button>
      </div>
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
    --inset: 18px;
    --poster: clamp(139px, 12cqw, 166px);
    flex: 0 0 clamp(278px, 26.5cqw, 356px);
    padding: 0 var(--inset) 6px;
    overflow-y: auto;
    background: var(--bar);
    border-left: 1px solid var(--line);
  }
  .identity > :global(.gallery) {
    margin: 0 calc(-1 * var(--inset)) 14px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  h3 {
    margin-bottom: 3px;
    font-size: 20px;
  }
  .favorite {
    flex: none;
    margin-left: auto;
  }
  .favorite :global(button) {
    width: 31px;
    height: 31px;
    min-height: 0;
    border-radius: 50%;
    background: var(--soft);
  }
  .favorite.on :global(button) {
    color: var(--warn);
  }
  .status {
    min-height: 22px;
    margin: 8px 0;
  }
  .status :global(button) {
    padding-block: 3px;
  }
  .tags {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    padding-bottom: 13px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: 24px;
    padding: 4px 8px;
    border: 1px solid transparent;
    border-radius: 6px;
    font-size: 11.5px;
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
    border: 1px dashed color-mix(in srgb, var(--muted) 60%, transparent);
  }
  .end {
    display: flex;
    margin-left: auto;
  }
  .choices {
    margin-top: 12px;
  }
  .inventory :global(section) {
    padding: 12px 0;
    border-top: 1px solid var(--line);
  }
  .inventory :global(.kicker) {
    margin-bottom: 7px;
  }
  .inventory :global(.kicker h4) {
    margin: 0;
    font: inherit;
  }
  .inventory :global(.kicker span) {
    font-weight: 530;
    letter-spacing: 0.01em;
  }
  .export :global(button) {
    width: 100%;
    margin: 6px 0 10px;
    border: 0;
    color: var(--accent);
    background: var(--tint);
  }

  /* Three columns under the list. */
  .bottom {
    --poster: 105px;
    flex: 0 1 auto;
    max-height: 58%;
    display: grid;
    grid-template-columns: 1fr 1.08fr 1fr;
    align-items: start;
    gap: 18px;
    padding: 14px var(--pad);
    border-left: 0;
    border-top: 1px solid var(--line);
  }
  .bottom .inventory > :global(section:first-child) {
    padding-top: 0;
    border-top: 0;
  }
  .bottom .related > :global(:first-child) {
    border-top: 0;
  }
  .dialog {
    --poster: 105px;
    padding: 0;
    overflow: visible;
    background: none;
    border: 0;
  }
  :is(.bottom, .dialog) .identity > :global(.gallery) {
    margin-inline: 0;
    border-radius: 8px;
  }
  /* Room for the close button of the dialog. */
  .dialog .identity > :global(.gallery) {
    margin-top: 15px;
  }

  @media (max-width: 1020px) {
    .side {
      --inset: 14px;
      flex-basis: 264px;
    }
    .bottom {
      grid-template-columns: 1fr 1fr;
    }
    .bottom .related {
      grid-column: 1 / -1;
    }
    .bottom .related > :global(:first-child) {
      border-top: 1px solid var(--line);
    }
  }
  /* Under the list in a narrow window. The whole place scrolls, not the panel. */
  @media (max-width: 675px) {
    .side,
    .bottom {
      --inset: 14px;
      display: block;
      flex: 0 0 auto;
      max-height: none;
      padding: 0 var(--inset) 6px;
      overflow: visible;
      border-left: 0;
      border-top: 1px solid var(--line);
    }
    .bottom .identity > :global(.gallery) {
      margin-inline: calc(-1 * var(--inset));
      border-radius: 0;
    }
    .bottom .inventory > :global(section:first-child) {
      padding-top: 12px;
      border-top: 1px solid var(--line);
    }
  }
</style>
