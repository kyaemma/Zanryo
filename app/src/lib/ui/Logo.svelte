<script lang="ts">
  import mark24 from '$lib/assets/zanryo-mark-24.png';
  import mark48 from '$lib/assets/zanryo-mark-48.png';
  import mark72 from '$lib/assets/zanryo-mark-72.png';
  import mark144 from '$lib/assets/zanryo-mark-144.png';
  import mark216 from '$lib/assets/zanryo-mark-216.png';
  import mark from '$lib/assets/zanryo-mark.png';

  /**
   * Le symbole Zanryo (dérivé transparent de branding/logo/Zanryo.png), carré, jamais déformé.
   * Réduire l’original de 640 px à 24 px dans la WebView crénèle le trait sous Linux (WebKitGTK filtre
   * mal les fortes réductions) : des tailles déjà réduites, en Lanczos, sont proposées au navigateur,
   * qui prend la plus proche de la taille affichée et de la densité de l’écran.
   */
  let { size = 24 }: { size?: number } = $props();

  const srcset = `${mark24} 24w, ${mark48} 48w, ${mark72} 72w, ${mark144} 144w, ${mark216} 216w, ${mark} 640w`;
</script>

<img class="logo" src={mark} {srcset} sizes="{size}px" width={size} height={size} alt="" aria-hidden="true" draggable="false" />

<style>
  .logo {
    display: block;
    flex: none;
    object-fit: contain;
    pointer-events: none;
    user-select: none;
  }
</style>
