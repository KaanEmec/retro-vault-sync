<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { api } from '../../lib/api'
  import { mediaIcon, mediaName } from '../../lib/media'
  import { errorText, text } from '../../lib/text'
  import type { ApiError, GameDetails, MediaFile, MediaType } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Row from '../../parts/Row.svelte'
  import Select from '../../parts/Select.svelte'
  import Status from '../../parts/Status.svelte'
  import { isPicture, mainOf, mediaFacts } from './values'

  /** The files of one kind: which is the main one, and adding another. */
  interface Props {
    game: GameDetails
    /** Kinds the game's panel shows. They come first in the choice. */
    kinds: MediaType[]
    kind: MediaType
    onchange: (game: GameDetails) => void
    onclose: () => void
  }
  let { game, kinds, kind: start, onchange, onclose }: Props = $props()

  let kind = $state(untrack(() => start))
  let busy = $state(false)
  let result = $state.raw<{ title: string; text: string; failed: boolean } | null>(null)

  const files = $derived(game.media.filter((file) => file.kind === kind))
  /** Offered while it isn't among the covers yet. */
  const screenshot = $derived.by(() => {
    const picture = kind === 'cover' ? mainOf(game.media, 'screenshot') : undefined
    return files.some((file) => file.fileId === picture?.fileId) ? undefined : picture
  })
  const choices = $derived(
    [...new Set([...kinds, ...(Object.keys(text.media) as MediaType[])])].map((value) => ({
      value,
      label: mediaName(value, game.system),
    })),
  )

  async function run(work: () => Promise<GameDetails | null>, done = '') {
    // The buttons stay enabled, because a disabled one would lose the focus.
    if (busy) return
    busy = true
    result = null
    try {
      const details = await work()
      if (details) {
        onchange(details)
        if (done) result = { title: done, text: '', failed: false }
      }
    } catch (error) {
      const refused = (error as Partial<ApiError>).kind === 'refused'
      const { title, text: reason } = errorText(error)
      result = { title: refused ? text.details.refused : title, text: reason, failed: true }
    }
    busy = false
  }

  let list: HTMLElement
  async function choose(file: MediaFile) {
    await run(() => api.setMainMedia(file.id, kind))
    await tick()
    list.querySelector<HTMLElement>('[aria-pressed=true]')?.focus()
  }

  /** What the dialog of the system offers. The engine looks at the content. */
  const extensions = (kind: MediaType) => {
    if (kind === 'video') return ['mp4', 'm4v', 'mkv', 'webm', 'avi', 'mov']
    if (kind === 'manual') return ['pdf', 'cbz', 'epub', 'txt']
    return ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp']
  }
  const add = () =>
    run(async () => {
      const path = await api.pickFile(text.details.addAnother, extensions(kind))
      return path ? api.addMedia(game.id, kind, path) : null
    }, text.details.added)
</script>

<Dialog title={text.details.manageTitle} {onclose}>
  <p>{game.title}</p>
  <Select
    titled
    label={text.details.kind}
    value={kind}
    options={choices}
    onchoose={(value) => {
      kind = value
      result = null
    }}
  />
  <div bind:this={list}>
    {#each files as file (file.id)}
      <div class="file">
        {#if isPicture(kind) && file.status !== 'missing'}
          <img src={api.pictureUrl(file.fileId, 'small')} alt="" />
        {:else}
          <span class="symbol"><Icon name={mediaIcon(kind, game.system)} size={21} /></span>
        {/if}
        <Row
          title={file.name}
          text={mediaFacts(file)}
          chosen={file.main}
          onclick={() => file.main || choose(file)}
        >
          {#snippet end()}
            {#if file.status !== 'verified'}<Status status={file.status} />{/if}
            {#if file.main}<small class="main">{text.details.main}</small>{/if}
          {/snippet}
        </Row>
      </div>
    {:else}
      <Notice icon="folder" title={text.details.missingKind(mediaName(kind, game.system))} />
    {/each}
  </div>
  {#if screenshot}
    <Row
      icon="image"
      title={text.details.useScreenshot}
      text={text.details.keepBoth}
      onclick={() => choose(screenshot)}
    />
  {/if}
  <Row icon="import" title={text.details.addAnother} text={text.details.addText} onclick={add} />
  {#if result}
    <Notice
      icon={result.failed ? 'missing' : 'verified'}
      tone={result.failed ? 'bad' : 'good'}
      role={result.failed ? 'alert' : 'status'}
      title={result.title}
      text={result.text}
    >
      {#snippet action()}
        {#if result?.failed}
          <Button kind="link" onclick={add}>{text.details.chooseOther}</Button>
        {/if}
      {/snippet}
    </Notice>
  {/if}
</Dialog>

<style>
  .file {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .file > :global(button) {
    flex: 1;
  }
  img,
  .symbol {
    flex: none;
    width: 54px;
    height: 54px;
  }
  img {
    object-fit: contain;
  }
  .symbol {
    display: grid;
    place-items: center;
    color: var(--muted);
  }
  .main {
    color: var(--accent);
    font-weight: 600;
  }
</style>
