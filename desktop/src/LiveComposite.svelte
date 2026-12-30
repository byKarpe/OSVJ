<script lang="ts">
  import { convertFileSrc } from '@tauri-apps/api/core';

  export interface CompositeClip {
    name: string;
    kind: string;
    path: string | null;
    speed: number;
    loop_play: boolean;
  }

  export interface CompositeTransform {
    x: number;
    y: number;
    scale: number;
    rotation: number;
  }

  export interface CompositeFx {
    brightness: number;
    contrast: number;
    saturation: number;
    hue: number;
    blur: number;
    invert: number;
    grayscale: number;
    sepia: number;
    strobe: number;
    border: number;
    borderColor: string;
    vignette: number;
    scanlines: number;
    glitch: number;
    mirrorX: boolean;
    mirrorY: boolean;
    zoomPulse: number;
  }

  export interface CompositeLayer {
    index: number;
    name: string;
    opacity: number;
    visible: boolean;
    blend: string;
    crossfade: string;
    transform: CompositeTransform;
    fx: CompositeFx;
    clip: CompositeClip | null;
  }

  let {
    layers,
    masterOpacity = 1,
    crossfader = 0.5,
    soloLayer = null,
    playing = false,
    blackout = false,
    bpm = 120,
    isOutputWindow = false,
  }: {
    layers: CompositeLayer[];
    masterOpacity: number;
    crossfader: number;
    soloLayer: number | null;
    playing: boolean;
    blackout: boolean;
    bpm?: number;
    isOutputWindow?: boolean;
  } = $props();

  function canDisplayMedia(kind: string, path: string | null): boolean {
    if (!path) return false;
    const lower = path.toLowerCase();
    if (lower.includes('osvj\\dxv\\') || lower.includes('osvj/dxv/')) return false;
    return kind === 'video' || kind === 'image' || kind === 'animated';
  }

  function crossfadeGain(side: string, xf: number): number {
    if (side === 'A') return Math.min(1, Math.max(0, (1 - xf) * 2));
    if (side === 'B') return Math.min(1, Math.max(0, xf * 2));
    return 1;
  }

  function effectiveOpacity(layer: CompositeLayer): number {
    if (blackout || !layer.clip || !layer.visible) return 0;
    if (soloLayer !== null && soloLayer !== layer.index) return 0;
    return Math.max(
      0,
      Math.min(1, layer.opacity * masterOpacity * crossfadeGain(layer.crossfade, crossfader)),
    );
  }

  function cssBlend(blend: string): string {
    if (blend === 'add') return 'plus-lighter';
    return blend || 'normal';
  }

  function layerFilter(fx: CompositeFx): string {
    const parts: string[] = [];
    if (Math.abs(fx.brightness - 1) > 0.005) parts.push(`brightness(${fx.brightness.toFixed(2)})`);
    if (Math.abs(fx.contrast - 1) > 0.005) parts.push(`contrast(${fx.contrast.toFixed(2)})`);
    if (Math.abs(fx.saturation - 1) > 0.005) parts.push(`saturate(${fx.saturation.toFixed(2)})`);
    if (Math.abs(fx.hue) > 0.5) parts.push(`hue-rotate(${Math.round(fx.hue)}deg)`);
    if (fx.grayscale > 0.01) parts.push(`grayscale(${Math.round(fx.grayscale * 100)}%)`);
    if (fx.sepia > 0.01) parts.push(`sepia(${Math.round(fx.sepia * 100)}%)`);
    if (fx.blur > 0.05) parts.push(`blur(${fx.blur.toFixed(1)}px)`);
    if (fx.invert > 0.01) parts.push(`invert(${Math.round(fx.invert * 100)}%)`);
    if (fx.glitch > 0.02) {
      const shift = (fx.glitch * 5).toFixed(1);
      parts.push(`drop-shadow(${shift}px 0 0 rgba(255,0,90,0.75))`);
      parts.push(`drop-shadow(-${shift}px 0 0 rgba(0,240,255,0.75))`);
    }
    return parts.length > 0 ? parts.join(' ') : 'none';
  }

  function layerTransform(tf: CompositeTransform, fx: CompositeFx): string {
    const tx = (tf.x * 50).toFixed(2);
    const ty = (tf.y * 50).toFixed(2);
    const sx = (tf.scale * (fx.mirrorX ? -1 : 1)).toFixed(3);
    const sy = (tf.scale * (fx.mirrorY ? -1 : 1)).toFixed(3);
    const rot = tf.rotation.toFixed(1);
    return `translate(${tx}%, ${ty}%) scale(${sx}, ${sy}) rotate(${rot}deg)`;
  }

  function strobeDuration(strobe: number, currentBpm: number): string {
    const safeBpm = Math.min(240, Math.max(40, currentBpm || 120));
    const beatSec = 60 / safeBpm;
    // De 1 pulso por beat hasta 8 pulsos por beat según intensidad.
    const mult = 1 + strobe * 7;
    return `${Math.max(0.05, beatSec / mult).toFixed(3)}s`;
  }

  function pulseDuration(currentBpm: number): string {
    const safeBpm = Math.min(240, Math.max(40, currentBpm || 120));
    return `${(60 / safeBpm).toFixed(3)}s`;
  }

  function builtinClass(name: string): string {
    const lower = name.toLowerCase();
    if (lower.includes('plasma')) return 'gen-plasma';
    if (lower.includes('anillos') || lower.includes('rings')) return 'gen-rings';
    if (lower.includes('franjas') || lower.includes('stripes')) return 'gen-stripes';
    if (lower.includes('damero') || lower.includes('checker')) return 'gen-checker';
    if (lower.includes('estrellas') || lower.includes('star')) return 'gen-stars';
    if (lower.includes('espiral') || lower.includes('spiral')) return 'gen-spiral';
    return 'gen-gradient';
  }

  interface VideoSyncParams {
    shouldPlay: boolean;
    speed: number;
    loop: boolean;
  }

  function syncVideo(node: HTMLVideoElement, params: VideoSyncParams) {
    function apply(p: VideoSyncParams) {
      node.loop = p.loop;
      const safeRate = Math.min(4, Math.max(0.1, Number.isFinite(p.speed) ? p.speed : 1));
      if (Math.abs(node.playbackRate - safeRate) > 0.01) {
        node.playbackRate = safeRate;
      }
      if (p.shouldPlay) {
        if (node.paused) {
          void node.play().catch(() => {});
        }
      } else if (!node.paused) {
        node.pause();
      }
    }
    apply(params);
    return {
      update(next: VideoSyncParams) {
        apply(next);
      },
      destroy() {
        node.pause();
      },
    };
  }

  let hasAnyVisible = $derived(layers.some((layer) => effectiveOpacity(layer) > 0.001));
</script>

<div class="live-stage" class:output-full={isOutputWindow}>
  {#if blackout}
    <div class="stage-blackout">
      {#if !isOutputWindow}<span>NEGRO</span>{/if}
    </div>
  {:else if !hasAnyVisible}
    {#if !isOutputWindow}
      <div class="monitor-placeholder">
        <span>EN VIVO</span>
        <small>Nada lanzado todavía</small>
      </div>
    {/if}
  {:else}
    {#each layers as layer (layer.index)}
      {@const alpha = effectiveOpacity(layer)}
      {#if layer.clip && alpha > 0.001}
        {@const src = canDisplayMedia(layer.clip.kind, layer.clip.path)
          ? convertFileSrc(layer.clip.path as string)
          : null}
        {@const fx = layer.fx}
        <div
          class="live-layer"
          class:fx-strobe={fx.strobe > 0.02 && playing}
          class:fx-pulse={fx.zoomPulse > 0.02 && playing}
          style={`opacity:${alpha.toFixed(3)};mix-blend-mode:${cssBlend(layer.blend)};--strobe-dur:${strobeDuration(fx.strobe, bpm)};--pulse-dur:${pulseDuration(bpm)};--pulse-scale:${(1 + fx.zoomPulse * 0.16).toFixed(3)};`}
        >
          <div
            class="live-layer-inner"
            class:fx-glitch-anim={fx.glitch > 0.02 && playing}
            style={`transform:${layerTransform(layer.transform, fx)};filter:${layerFilter(fx)};`}
          >
            {#if src && layer.clip.kind === 'video'}
              {#key src}
                <video
                  {src}
                  muted
                  playsinline
                  use:syncVideo={{
                    shouldPlay: playing && alpha > 0.001 && !blackout,
                    speed: layer.clip.speed,
                    loop: layer.clip.loop_play,
                  }}
                ></video>
              {/key}
            {:else if src && (layer.clip.kind === 'image' || layer.clip.kind === 'animated')}
              <img {src} alt={layer.clip.name} draggable="false" />
            {:else if layer.clip.kind === 'builtin'}
              <div
                class={`builtin-gen ${builtinClass(layer.clip.name)}`}
                class:paused={!playing}
                style={`animation-duration:${(6 / Math.max(0.2, layer.clip.speed)).toFixed(2)}s`}
              ></div>
            {:else}
              <div class="monitor-live">
                <span class="live-clip-name">{layer.clip.name}</span>
                <small>Capa {layer.index + 1}</small>
              </div>
            {/if}
          </div>

          {#if fx.scanlines > 0.02}
            <div class="fx-overlay-scanlines" style={`opacity:${(fx.scanlines * 0.85).toFixed(2)};`}></div>
          {/if}
          {#if fx.vignette > 0.02}
            <div
              class="fx-overlay-vignette"
              style={`background: radial-gradient(circle at center, transparent ${Math.round(68 - fx.vignette * 36)}%, rgba(0,0,0,${(0.35 + fx.vignette * 0.62).toFixed(2)}) 100%);`}
            ></div>
          {/if}
          {#if fx.border > 0.02}
            {@const bw = Math.max(2, Math.round(fx.border * 18))}
            {@const glow = Math.round(fx.border * 34)}
            <div
              class="fx-overlay-border"
              style={`border:${bw}px solid ${fx.borderColor || '#c04bff'};box-shadow: inset 0 0 ${glow}px ${fx.borderColor || '#c04bff'}, 0 0 ${glow}px ${fx.borderColor || '#c04bff'};`}
            ></div>
          {/if}
        </div>
      {/if}
    {/each}
  {/if}
</div>
