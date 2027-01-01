<script lang="ts">
  import { api } from '../../lib/api'
  import { app } from '../../lib/app.svelte'
  import { arrive } from '../../lib/focus'
  import { text } from '../../lib/text'
  import type { AppInfo, Drive, ExportTarget } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Notice from '../../parts/Notice.svelte'
  import Row from '../../parts/Row.svelte'
  import Select from '../../parts/Select.svelte'
  import Folders from './Folders.svelte'
  import Remembered from './Remembered.svelte'
  import RememberedDialogs from './RememberedDialogs.svelte'
  import RememberedWell from './RememberedWell.svelte'
  import { products, platformName } from './targets'
  import { task } from './task.svelte'
  import Unsure from './Unsure.svelte'

  let os = $state<AppInfo['os']>('macos')
  let unsure = $state(false)
  /** The person wanted a share and didn't find it. */
  let shareMissing = $state(false)
  $effect(() => {
    api.appInfo().then((info) => (os = info.os), app.fail.bind(app))
  })

  $effect(() => {
    const timer = setInterval(() => void task.watchDrives(), 3000)
    return () => clearInterval(timer)
  })

  const destination = $derived(task.destination)
  const drive = $derived(task.drives.find((drive) => drive.path === task.path))
  const isShare = $derived(task.way === 'network' || drive?.kind === 'network')
  const software = $derived(products(task.targets))
  const variants = $derived(task.targets.filter((target) => target.product === task.product))
  /** The variants are versions for the same devices, not platforms. */
  const isByVersion = $derived(new Set(variants.map(({ runsOn }) => runsOn.join())).size === 1)
  /** A card without any known files, for software that only runs on its handheld. */
  const isUnprepared = $derived(
    destination?.problem === 'not_prepared' ||
      (drive?.kind === 'card' &&
        destination?.detected === null &&
        task.target?.runsOn.every((system) => system === 'card')),
  )

  function chooseDrive(drive: Drive) {
    shareMissing = false
    void task.choose('drive', drive.path)
  }

  async function chooseFolder(way: 'folder' | 'network') {
    try {
      const path = await api.pickFolder(text.export[way])
      shareMissing = way === 'network' && !path
      if (path) await task.choose(way, path)
    } catch (error) {
      app.fail(error)
    }
  }

  const triedText = (target: ExportTarget) =>
    target.tried
      ? text.export.triedWith(target.tried.version, target.tried.device)
      : text.export.untried
</script>

{#snippet free(online: boolean, bytes: number | null)}
  {#if !online}
    <small>{text.export.offline}</small>
  {:else if bytes !== null}
    <small>{text.export.free(bytes)}</small>
  {/if}
{/snippet}

{#snippet folder(way: 'folder' | 'network')}
  {const chosen = $derived(task.way === way)}
  <Row
    icon={way}
    title={text.export[way]}
    text={chosen ? task.path! : text.export[`${way}Text`]}
    {chosen}
    onclick={() => chooseFolder(way)}
  >
    {#snippet end()}
      {#if chosen && destination}{@render free(destination.online, destination.freeBytes)}{/if}
    {/snippet}
  </Row>
{/snippet}

{#snippet retry()}
  <Button kind="link" onclick={() => task.look()}>{text.export.retry}</Button>
{/snippet}

<div class="stage">
  <div class="heading">
    <div>
      <h2 {@attach arrive}>{text.export.where}</h2>
      <p>{text.export.whereText}</p>
    </div>
  </div>
  <div class="split browse">
    <div>
      <Remembered />
      <div class="between">
        <div class="kicker">{text.export.location}</div>
        <Button kind="link" icon="refresh" onclick={() => task.look()}>
          {text.export.refresh}
        </Button>
      </div>
      {#each task.drives as drive (drive.path)}
        <Row
          icon={drive.kind === 'card' ? 'sd' : drive.kind}
          title={text.export.drives[drive.kind]}
          text={[drive.name, drive.fileSystem].filter(Boolean).join(' · ')}
          chosen={task.way === 'drive' && task.path === drive.path}
          onclick={() => chooseDrive(drive)}
        >
          {#snippet end()}{@render free(drive.online, drive.freeBytes)}{/snippet}
        </Row>
      {/each}
      {@render folder('folder')}
      {@render folder('network')}

      {#if shareMissing}
        <Notice
          icon="network"
          tone="warn"
          role="status"
          title={text.export.shareMissing}
          text="{text.export.connect[os]} {text.export.noPassword}"
        />
      {:else if task.refusal === 'offline'}
        <Notice
          icon={isShare ? 'network' : 'drive'}
          tone="warn"
          role="status"
          title={text.export.problems.offline}
          text={isShare
            ? `${text.export.connect[os]} ${text.export.noPassword}`
            : text.export.connectDrive}
          action={retry}
        />
      {:else if task.refusal && destination}
        <Notice
          icon="missing"
          tone="bad"
          role="status"
          title={text.export.problems[task.refusal]}
          text={task.refusal === 'unsupported' && destination.detected
            ? text.export.unsupported(destination.detected.name)
            : text.export.problemText[task.refusal]}
          action={retry}
        />
      {:else if destination}
        <Notice
          icon="folder"
          title={destination.path}
          text={task.isSplit ? text.export.untouchedAll : text.export.untouched}
        />
      {/if}
      {#if isUnprepared && !task.refusal}
        <Notice
          icon="sd"
          tone="warn"
          role="status"
          title={text.export.problems.not_prepared}
          text={text.export.problemText.not_prepared}
          action={retry}
        />
      {/if}
    </div>

    {#if task.chosenRemembered}
      <RememberedWell one={task.chosenRemembered} />
    {:else}
      <aside class="well">
        <div class="kicker">{text.export.formatKicker}</div>
        <h3>{text.export.formatTitle}</h3>
        {#if destination?.detected && !task.refusal}
          {const { targetId, name, version, evidence, others } = $derived(destination.detected)}
          <p>
            {text.export[targetId ? 'detected' : 'detectedOpen'](
              [name, version].filter(Boolean).join(' '),
              destination.name,
            )}
          </p>
          <small>{text.export.evidence(evidence.join(', '))}</small>
          {#if others.length}<p>{text.export.others(...others)}</p>{/if}
        {:else}
          <p>{text.export.chooseFormat}</p>
        {/if}
        <Select
          titled
          label={text.export.format}
          value={task.product}
          options={[
            ...(task.product ? [] : [{ value: null, label: text.export.choose }]),
            ...software.map(({ product, name, tried }) => ({
              value: product,
              label: name,
              group: tried ? text.export.tried : text.export.untried,
            })),
          ]}
          onchoose={(product) => task.chooseProduct(product)}
        />
        {#if variants.length > 1}
          <Select
            titled
            label={isByVersion ? text.export.version : text.export.platform}
            value={task.targetId}
            options={[
              ...(task.target ? [] : [{ value: null, label: text.export.choose }]),
              ...variants.map((target) => ({ value: target.id, label: platformName(target) })),
            ]}
            onchoose={(id) =>
              task.chooseTarget(variants.find((target) => target.id === id) ?? null)}
          />
        {/if}
        {#if task.target}<small>{triedText(task.target)}</small>{/if}
        <!-- There before its text, so that screen readers say the text when it comes. -->
        <div aria-live="polite">
          {#if task.rememberedHere}
            {const here = $derived(task.rememberedHere)}
            <Notice
              icon={task.hasApp ? 'warn' : 'stack'}
              tone={task.hasApp ? 'warn' : 'plain'}
              title={text.remembered.here(task.placeName(here.path), here.name)}
              text={task.isBlankHere
                ? text.remembered.blankText(task.placeName(here.path), here.name)
                : task.hasApp
                  ? text.remembered.hasApp(here.name, task.target?.productName ?? '')
                  : text.remembered.hereText(here.name)}
            />
          {/if}
        </div>
        {#if task.folders?.length && !task.refusal}<Folders folders={task.folders} />{/if}
        <Button kind="link" onclick={() => (unsure = true)}>{text.export.unsure}</Button>
      </aside>
    {/if}
  </div>
</div>
{#if !task.chosenRemembered}
  <footer class="task-dock">
    {#if task.path}
      <span class="ellipsis muted" title={task.path}>{task.path}</span>
    {/if}
    <Button kind="primary" icon="arrow" disabled={!task.chosen} onclick={() => task.review()}>
      {text.export.review}
    </Button>
  </footer>
{/if}
<RememberedDialogs />
{#if unsure}<Unsure {software} onclose={() => (unsure = false)} />{/if}

<style>
  .task-dock span {
    flex: 1;
  }
  .between .kicker {
    margin-bottom: 0;
  }
  .between {
    margin-bottom: 11px;
  }
</style>
