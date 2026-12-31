<script lang="ts">
  import { api } from '../../lib/api'
  import { text } from '../../lib/text'
  import type { MediaType, PlannedArtwork } from '../../lib/types'
  import Select from '../../parts/Select.svelte'
  import Line from './Line.svelte'
  import { wizard } from './wizard.svelte'

  /** What does a folder show that the launcher only numbers? One answer is for all its games. */
  let { artwork }: { artwork: PlannedArtwork } = $props()

  const answer = $derived(wizard.choices!.artwork[artwork.id] ?? null)
  const kinds = (Object.keys(text.media) as MediaType[]).filter(
    (kind) => kind !== 'video' && kind !== 'manual',
  )
  const options = $derived([
    ...(answer ? [] : [{ value: null, label: text.import.chooseArtwork }]),
    ...kinds.map((kind) => ({ value: kind, label: text.media[kind] })),
  ])
</script>

<Line
  icon={answer ? 'image' : 'unknown'}
  tone={answer ? undefined : 'warn'}
  title={text.import.artworkQuestion(artwork.name, artwork.folder)}
  text={text.import.artworkFiles(artwork.files)}
>
  <div class="examples">
    {#each artwork.examples as { picture, game } (picture)}
      <img src={api.sourcePictureUrl(wizard.plan!.scanId, picture)} alt={game} title={game} />
    {/each}
  </div>
  {#snippet end()}
    <Select
      label={text.import.kindOf(artwork.name, artwork.folder)}
      value={answer}
      {options}
      onchoose={(kind) =>
        kind && wizard.update({ artwork: { ...wizard.choices!.artwork, [artwork.id]: kind } })}
    />
  {/snippet}
</Line>

<style>
  .examples {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 6px;
  }
  img {
    height: 72px;
    max-width: 130px;
    object-fit: contain;
    border-radius: 4px;
    background: var(--soft);
  }
</style>
