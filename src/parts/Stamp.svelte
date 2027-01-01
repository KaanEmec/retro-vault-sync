<script lang="ts">
  import type { IconName } from '../lib/icons'
  import Icon from './Icon.svelte'

  /** The coloured square with an icon at the start of a row. */
  interface Props {
    icon: IconName
    tone?: 'plain' | 'mint' | 'violet' | 'blue'
  }
  let { icon, tone = 'plain' }: Props = $props()
</script>

<span class={tone}><Icon name={icon} size={19} /></span>

<style>
  span {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    flex: none;
    border-radius: 9px;
    color: var(--muted);
    background: var(--soft);
  }
  .mint {
    color: var(--accent);
    background: var(--tint);
  }
  .violet {
    color: var(--info);
    background: color-mix(in srgb, currentColor 10%, var(--bg));
  }
  .blue {
    color: var(--mark-0);
    background: color-mix(in srgb, currentColor 10%, var(--bg));
  }
  @media (max-width: 640px) {
    span {
      width: 32px;
      height: 32px;
    }
  }
  @media (max-width: 420px) {
    span {
      display: none;
    }
  }
</style>
