<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import type { CompositeLayer, MasterCompositionFx } from './LiveComposite.svelte';
  import MappedOutputCanvas, {
    type LayerGroupState,
    type MappedOutputState,
  } from './MappedOutputCanvas.svelte';

  interface OutputPayload {
    type?: 'state';
    layers: CompositeLayer[];
    layerGroups?: LayerGroupState[];
    masterOpacity: number;
    crossfader: number;
    soloLayer: number | null;
    playing: boolean;
    blackout: boolean;
    bpm?: number;
    outputConfig?: MappedOutputState | null;
    masterFx?: MasterCompositionFx;
    fftLevel?: number;
  }

  let layers = $state<CompositeLayer[]>([]);
  let layerGroups = $state<LayerGroupState[]>([]);
  let masterOpacity = $state(1);
  let crossfader = $state(0.5);
  let soloLayer = $state<number | null>(null);
  let playing = $state(false);
  let blackout = $state(false);
  let bpm = $state(120);
  let outputConfig = $state<MappedOutputState | null>(null);
  let masterFx = $state<MasterCompositionFx | undefined>(undefined);
  let fftLevel = $state(0);
  let fullscreen = $state(false);
  let showHint = $state(true);

  function applyState(data: OutputPayload | null | undefined) {
    if (!data || !Array.isArray(data.layers)) return;
    layers = data.layers;
    masterOpacity = data.masterOpacity ?? 1;
    crossfader = data.crossfader ?? 0.5;
    soloLayer = data.soloLayer ?? null;
    playing = Boolean(data.playing);
    blackout = Boolean(data.blackout);
    if (typeof data.bpm === 'number') bpm = data.bpm;
    if (Array.isArray(data.layerGroups)) layerGroups = data.layerGroups;
    if (data.outputConfig !== undefined) outputConfig = data.outputConfig;
    if (data.masterFx !== undefined) masterFx = data.masterFx;
    if (typeof data.fftLevel === 'number') fftLevel = data.fftLevel;
  }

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
    let unlistenTauri: (() => void) | null = null;
    let channel: BroadcastChannel | null = null;

    void invoke<OutputPayload | null>('get_live_output_state')
      .then((initial) => applyState(initial))
      .catch(() => {});

    void listen<OutputPayload>('live-output-state', (event) => {
      applyState(event.payload);
    })
      .then((unlisten) => {
        unlistenTauri = unlisten;
      })
      .catch(() => {});

    if (typeof BroadcastChannel !== 'undefined') {
      channel = new BroadcastChannel('osvj-live-output');
      channel.onmessage = (event: MessageEvent<OutputPayload>) => {
        applyState(event.data);
      };
      channel.postMessage({ type: 'request-state' });
    }

    const hideTimer = setTimeout(() => {
      showHint = false;
    }, 3500);

    const blockContextMenu = (event: MouseEvent) => {
      event.preventDefault();
    };
    window.addEventListener('contextmenu', blockContextMenu);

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
      clearTimeout(hideTimer);
      window.removeEventListener('contextmenu', blockContextMenu);
      window.removeEventListener('keydown', onKeyDown);
      unlistenTauri?.();
      channel?.close();
    };
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="output-window-root" ondblclick={() => void toggleFullscreen()}>
  <MappedOutputCanvas
    {layers}
    {layerGroups}
    {outputConfig}
    {masterOpacity}
    {crossfader}
    {soloLayer}
    {playing}
    {blackout}
    {bpm}
    {masterFx}
    {fftLevel}
    isOutputWindow={true}
  />

  {#if showHint}
    <div class="output-hint">Doble clic o tecla F para pantalla completa · Esc para salir</div>
  {/if}
</div>
