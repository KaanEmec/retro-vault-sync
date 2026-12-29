<script lang="ts">
  import type { IconName } from '../../lib/icons'
  import { text } from '../../lib/text'
  import type { SystemFileCondition } from '../../lib/types'
  import Icon from '../../parts/Icon.svelte'

  let { condition }: { condition: SystemFileCondition } = $props()

  const icons: Record<SystemFileCondition, IconName> = {
    verified: 'verified',
    missing: 'missing',
    changed: 'changed',
    optional: 'dash',
    unknown: 'unknown',
    installation_needed: 'warn',
  }
</script>

<span class={condition}>
  <Icon name={icons[condition]} size={14} />
  {text.conditions[condition]}
</span>

<style>
  span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 520;
  }
  .verified {
    color: var(--good);
  }
  .missing {
    color: var(--bad);
  }
  .changed,
  .installation_needed {
    color: var(--warn);
  }
  .optional {
    color: var(--muted);
  }
  .unknown {
    color: var(--info);
  }
</style>
