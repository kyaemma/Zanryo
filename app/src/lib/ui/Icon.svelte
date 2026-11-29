<script module lang="ts">
  export type IconName =
    | 'overview'
    | 'eye'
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
    | 'edit'
    | 'chart'
    | 'activity'
    | 'desktop'
    | 'discord'
    | 'telegram'
    | 'send'
    | 'download'
    | 'file'
    | 'folder';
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
  {#if name === 'activity'}
    <path d="M4 4v16M8 6h12M8 12h8M8 18h10" /><circle cx="4" cy="6" r="1" /><circle cx="4" cy="12" r="1" /><circle cx="4" cy="18" r="1" />
  {:else if name === 'overview'}
    <circle cx="12" cy="12" r="8.5" />
    <path d="M12 3.5a8.5 8.5 0 0 1 8.2 6.3" stroke-width="2.6" />
    <circle cx="12" cy="12" r="3" />
  {:else if name === 'desktop'}
    <rect x="3" y="4.5" width="18" height="12" rx="2" /><path d="M8 20h8M12 16.5V20" />
  {:else if name === 'discord'}
    <path d="M8 5.5l.7 1M16 5.5l-.7 1M7.5 6.2a17 17 0 0 1 9 0c2.2 2.8 3.2 6 3.5 9.3-1.6 1.3-3.1 1.9-4.5 2.2l-1-1.8M9.5 15.9l-1 1.8A12 12 0 0 1 4 15.5c.3-3.3 1.3-6.5 3.5-9.3ZM8.5 15.5c2.3.9 4.7.9 7 0" /><ellipse cx="8.6" cy="11.6" rx=".8" ry="1.1" /><ellipse cx="15.4" cy="11.6" rx=".8" ry="1.1" />
  {:else if name === 'telegram' || name === 'send'}
    <path d="M20.5 3.5L3 10.6l6.8 2.6 2.6 6.8zM9.8 13.2l6.3-6.3" />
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
    <!-- Engrenage à huit dents : un demi-tour de dent (45°) le ramène à l’identique, d’où le cran au survol. -->
    <g class="gear" stroke-width="1.6">
      <path d="M18.46 10.21L21.17 10.47V13.53L18.46 13.79L18.19 14.56L17.83 15.3L19.57 17.4L17.4 19.57L15.3 17.83L14.56 18.19L13.79 18.46L13.53 21.17H10.47L10.21 18.46L9.44 18.19L8.7 17.83L6.6 19.57L4.43 17.4L6.17 15.3L5.81 14.56L5.54 13.79L2.83 13.53V10.47L5.54 10.21L5.81 9.44L6.17 8.7L4.43 6.6L6.6 4.43L8.7 6.17L9.44 5.81L10.21 5.54L10.47 2.83H13.53L13.79 5.54L14.56 5.81L15.3 6.17L17.4 4.43L19.57 6.6L17.83 8.7L18.19 9.44Z" />
      <circle cx="12" cy="12" r="2.7" />
    </g>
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
  {:else if name === 'chart'}
    <path d="M4 4.5v15h16" />
    <path d="M7.5 15l3.5-4.5 3 2.5 4.5-6" />
  {:else if name === 'eye'}
    <path d="M2.5 12s3.5-6.5 9.5-6.5 9.5 6.5 9.5 6.5-3.5 6.5-9.5 6.5S2.5 12 2.5 12z" />
    <circle cx="12" cy="12" r="2.8" />
  {:else if name === 'edit'}
    <path d="M4.5 19.5l1-4.2L16.8 4a1.9 1.9 0 0 1 2.7 2.7L8.2 18z" />
  {:else if name === 'download'}
    <path d="M12 4v11M7.5 10.5L12 15l4.5-4.5M5 19.5h14" />
  {:else if name === 'file'}
    <path d="M14 3.5H7a1.5 1.5 0 0 0-1.5 1.5v14A1.5 1.5 0 0 0 7 20.5h10a1.5 1.5 0 0 0 1.5-1.5V8z" />
    <path d="M14 3.5V8h4.5M9 12.5h6M9 16h4" />
  {:else if name === 'folder'}
    <path d="M3.5 7a1.5 1.5 0 0 1 1.5-1.5h4.2l2 2.2H19A1.5 1.5 0 0 1 20.5 9.2V17.5A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z" />
  {/if}
</svg>
