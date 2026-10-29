<script lang="ts">
  import mark from '$lib/assets/zanryo-mark.png';

  /** Le symbole Zanryo (dérivé transparent de branding/logo/Zanryo.png), carré, jamais déformé. */
  let { size = 24 }: { size?: number } = $props();
</script>

<img class="logo" src={mark} width={size} height={size} alt="" aria-hidden="true" draggable="false" />

<style>
  .logo {
    display: block;
    flex: none;
    object-fit: contain;
    pointer-events: none;
    user-select: none;
  }
</style>
