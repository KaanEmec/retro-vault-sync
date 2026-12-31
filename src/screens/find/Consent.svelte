<script lang="ts">
  import type { OnlineSource } from '../../lib/types'
  import Button from '../../parts/Button.svelte'
  import Dialog from '../../parts/Dialog.svelte'
  import { find } from './words'

  /** What a site is sent, asked once before its first use. Without `onanswer` it only shows. */
  interface Props {
    site: OnlineSource
    onanswer?: (allow: boolean) => void
    onclose: () => void
  }
  let { site, onanswer, onclose }: Props = $props()
</script>

<Dialog title={onanswer ? find.consentTitle(site.name) : find.whatIsSentLabel(site.name)} {onclose}>
  <p>{find.consentText(site.name)}</p>
  <section>
    <h3 class="kicker">{find.whatIsSent}</h3>
    <ul>
      {#each site.sends as sent (sent)}<li>{find.sends[sent] ?? sent}</li>{/each}
    </ul>
  </section>
  {#if site.example}
    <section>
      <h3 class="kicker">{find.example}</h3>
      <p class="mono">{site.example}</p>
    </section>
  {/if}
  <section>
    <h3 class="kicker">{find.neverSent}</h3>
    <p>{find.neverSentText}</p>
  </section>
  <section>
    <h3 class="kicker">{find.licence}</h3>
    <p>{site.licence}</p>
  </section>
  {#snippet actions()}
    {#if onanswer}
      <Button onclick={() => onanswer(false)}>{find.notNow}</Button>
      <Button kind="primary" icon="check" onclick={() => onanswer(true)}>{find.allow}</Button>
    {:else}
      <Button kind="primary" onclick={onclose}>{find.close}</Button>
    {/if}
  {/snippet}
</Dialog>

<style>
  section {
    margin-top: 14px;
  }
  ul {
    padding-left: 18px;
    list-style: disc;
  }
  .mono {
    overflow-wrap: anywhere;
  }
</style>
