<script module lang="ts">
  export type IconName =
    | 'overview'
    | 'sources'
    | 'hub'
    | 'settings'
    | 'refresh'
    | 'plus'
    | 'copy'
    | 'check'
    | 'warn'
    | 'info'
    | 'close'
    | 'chevron'
    | 'bell'
    | 'link'
    | 'key'
    | 'cloud'
    | 'trash'
    | 'edit';
</script>

<script lang="ts">
  let { name, size = 18 }: { name: IconName; size?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.7"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  {#if name === 'overview'}
    <circle cx="12" cy="12" r="8.5" />
    <path d="M12 3.5a8.5 8.5 0 0 1 8.2 6.3" stroke-width="2.6" />
    <circle cx="12" cy="12" r="3" />
  {:else if name === 'sources'}
    <rect x="3.5" y="4.5" width="17" height="6.5" rx="2" />
    <rect x="3.5" y="13" width="17" height="6.5" rx="2" />
    <path d="M7 7.75h.01M7 16.25h.01" stroke-width="2.4" />
  {:else if name === 'hub'}
    <circle cx="12" cy="12" r="2.6" />
    <circle cx="5" cy="6" r="1.8" />
    <circle cx="19" cy="6" r="1.8" />
    <circle cx="12" cy="20" r="1.8" />
    <path d="M6.4 7.2l3.6 3.4M17.6 7.2L14 10.6M12 14.6V18.2" />
  {:else if name === 'settings'}
    <path d="M4 7h9M17 7h3M4 17h3M11 17h9" />
    <circle cx="15" cy="7" r="2" />
    <circle cx="9" cy="17" r="2" />
  {:else if name === 'refresh'}
    <path d="M20 11a8 8 0 0 0-14.4-4.2L4 8.5M4 4v4.5h4.5M4 13a8 8 0 0 0 14.4 4.2l1.6-1.7M20 20v-4.5h-4.5" />
  {:else if name === 'plus'}
    <path d="M12 5v14M5 12h14" />
  {:else if name === 'copy'}
    <rect x="8.5" y="8.5" width="11" height="11" rx="2.4" />
    <path d="M15.5 8.5V6.4a2 2 0 0 0-2-2H6.4a2 2 0 0 0-2 2v7.1a2 2 0 0 0 2 2h2.1" />
  {:else if name === 'check'}
    <path d="M5 12.8l4.4 4.4L19 7.6" />
  {:else if name === 'warn'}
    <path d="M12 4.2l9 15.6H3z" />
    <path d="M12 10v4.4M12 17.2h.01" stroke-width="2" />
  {:else if name === 'info'}
    <circle cx="12" cy="12" r="8.6" />
    <path d="M12 11v5.2M12 7.9h.01" stroke-width="2" />
  {:else if name === 'close'}
    <path d="M6 6l12 12M18 6L6 18" />
  {:else if name === 'chevron'}
    <path d="M9 6l6 6-6 6" />
  {:else if name === 'bell'}
    <path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.6 2H4.4zM10 20.5a2.2 2.2 0 0 0 4 0" />
  {:else if name === 'link'}
    <path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3A4 4 0 0 0 11 18.7l1-1" />
  {:else if name === 'key'}
    <circle cx="8" cy="15" r="3.8" />
    <path d="M10.8 12.2L19 4M15.5 7.5l2.4 2.4M17.6 5.4l1.7 1.7" />
  {:else if name === 'cloud'}
    <path d="M7 18.5a4.5 4.5 0 0 1-.6-8.96A6 6 0 0 1 18 10.6a4 4 0 0 1-.5 7.9z" />
  {:else if name === 'trash'}
    <path d="M4.5 7h15M9.5 7V4.8h5V7M6.8 7l.9 12.2h8.6L17.2 7M10.2 10.5v5.6M13.8 10.5v5.6" />
  {:else if name === 'edit'}
    <path d="M4.5 19.5l1-4.2L16.8 4a1.9 1.9 0 0 1 2.7 2.7L8.2 18z" />
  {/if}
</svg>
