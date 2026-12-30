<script lang="ts">
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import LiveComposite, { type CompositeLayer } from './LiveComposite.svelte';

  interface OutputPayload {
    type: 'state';
    layers: CompositeLayer[];
    masterOpacity: number;
    crossfader: number;
    soloLayer: number | null;
    playing: boolean;
    blackout: boolean;
    bpm?: number;
  }

  let layers = $state<CompositeLayer[]>([]);
  let masterOpacity = $state(1);
  let crossfader = $state(0.5);
  let soloLayer = $state<number | null>(null);
  let playing = $state(false);
  let blackout = $state(false);
  let bpm = $state(120);
  let fullscreen = $state(false);
  let showHint = $state(true);

  async function toggleFullscreen() {
    try {
      const win = getCurrentWindow();
      const current = await win.isFullscreen();
      await win.setFullscreen(!current);
      fullscreen = !current;
    } catch {
      // ignore if outside Tauri
    }
  }

  onMount(() => {
    const channel = new BroadcastChannel('osvj-live-output');
    channel.onmessage = (event: MessageEvent<OutputPayload>) => {
      const data = event.data;
      if (!data || data.type !== 'state') return;
      layers = data.layers;
      masterOpacity = data.masterOpacity;
      crossfader = data.crossfader;
      soloLayer = data.soloLayer;
      playing = data.playing;
      blackout = data.blackout;
      if (typeof data.bpm === 'number') bpm = data.bpm;
    };
    channel.postMessage({ type: 'request-state' });
    const retrySync = setTimeout(() => {
      channel.postMessage({ type: 'request-state' });
    }, 350);

    const hideTimer = setTimeout(() => {
      showHint = false;
    }, 3500);

    const onKeyDown = async (event: KeyboardEvent) => {
      if (event.key === 'f' || event.key === 'F') {
        await toggleFullscreen();
      } else if (event.key === 'Escape' && fullscreen) {
        try {
          await getCurrentWindow().setFullscreen(false);
          fullscreen = false;
        } catch {
          // ignore
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);

    return () => {
      clearTimeout(retrySync);
      clearTimeout(hideTimer);
      window.removeEventListener('keydown', onKeyDown);
      channel.close();
    };
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="output-window-root" ondblclick={() => void toggleFullscreen()}>
  <LiveComposite
    {layers}
    {masterOpacity}
    {crossfader}
    {soloLayer}
    {playing}
    {blackout}
    {bpm}
    isOutputWindow={true}
  />
  {#if showHint}
    <div class="output-hint">Doble clic o tecla F para pantalla completa · Esc para salir</div>
  {/if}
</div>
