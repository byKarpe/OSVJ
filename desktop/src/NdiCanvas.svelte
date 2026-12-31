<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { registerDxvLayerCanvas } from './dxvGpu';

  let {
    sourceName,
    layerIndex,
    active = true,
  }: {
    sourceName: string;
    layerIndex: number;
    active?: boolean;
  } = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);

  onMount(() => {
    const canvas = canvasEl;
    if (!canvas) return;
    registerDxvLayerCanvas(layerIndex, canvas);
    void invoke('live_ndi_connect', { sourceName }).catch(() => {});

    let alive = true;
    let inFlight = false;
    let imageData: ImageData | null = null;

    const timer = setInterval(() => {
      if (!alive || !active || inFlight) return;
      inFlight = true;
      void invoke<ArrayBuffer>('live_ndi_get_frame', { sourceName })
        .then((buf) => {
          inFlight = false;
          if (!alive || !(buf instanceof ArrayBuffer) || buf.byteLength < 12) return;
          const view = new DataView(buf);
          // Magic "NDIG"
          if (
            view.getUint8(0) !== 0x4e ||
            view.getUint8(1) !== 0x44 ||
            view.getUint8(2) !== 0x49 ||
            view.getUint8(3) !== 0x47
          ) {
            return;
          }
          const w = view.getUint32(4, true);
          const h = view.getUint32(8, true);
          if (w === 0 || h === 0 || buf.byteLength < 12 + w * h * 4) return;
          if (canvas.width !== w || canvas.height !== h) {
            canvas.width = w;
            canvas.height = h;
            imageData = null;
          }
          const ctx = canvas.getContext('2d');
          if (!ctx) return;
          if (!imageData) imageData = ctx.createImageData(w, h);
          imageData.data.set(new Uint8ClampedArray(buf, 12, w * h * 4));
          ctx.putImageData(imageData, 0, 0);
        })
        .catch(() => {
          inFlight = false;
        });
    }, 33);

    return () => {
      alive = false;
      clearInterval(timer);
      registerDxvLayerCanvas(layerIndex, null);
    };
  });
</script>

<canvas bind:this={canvasEl} class="ndi-live-canvas"></canvas>

<style>
  .ndi-live-canvas {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    background: #000;
  }
</style>
