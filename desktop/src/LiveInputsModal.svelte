<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listCaptureDevices, type CaptureDeviceInfo } from './liveCapture';
  import { mobileCamReceiver, type ConnectedMobileCam } from './mobileCamReceiver';

  export interface LiveInputAssignment {
    name: string;
    kind: 'capture' | 'stream' | 'ndi' | 'mobile';
    path: string;
    subtitle: string;
  }

  interface LiveStreamInfo {
    id: string;
    name: string;
    mode: 'pull' | 'push';
    source_url: string;
    local_url: string;
    status: string;
  }
  interface NdiRuntimeStatus {
    available: boolean;
    dll_path: string | null;
    message: string;
  }
  interface NdiSourceInfo {
    name: string;
    url: string;
  }
  interface MobileCamServerInfo {
    running: boolean;
    phone_url: string;
    host_ws_url: string;
    lan_ip: string;
    https_port: number;
    token: string;
    qr_svg: string;
  }

  let {
    onAssign,
    onClose,
  }: {
    onAssign: (input: LiveInputAssignment, launchNow: boolean) => void;
    onClose: () => void;
  } = $props();

  let tab = $state<'capture' | 'rtmp' | 'ndi' | 'mobile'>('capture');
  let captures = $state<CaptureDeviceInfo[]>([]);
  let streams = $state<LiveStreamInfo[]>([]);
  let rtmpName = $state('');
  let rtmpUrl = $state('rtmp://');
  let pushPort = $state(1935);
  let pushKey = $state('osvj');
  let rtmpError = $state<string | null>(null);

  let ndiStatus = $state<NdiRuntimeStatus | null>(null);
  let ndiSources = $state<NdiSourceInfo[]>([]);
  let ndiBusy = $state(false);

  let mobileInfo = $state<MobileCamServerInfo | null>(null);
  let mobileCams = $state<ConnectedMobileCam[]>([]);
  let mobileError = $state<string | null>(null);

  async function refreshCaptures() {
    captures = await listCaptureDevices();
  }

  async function refreshStreams() {
    try {
      streams = await invoke<LiveStreamInfo[]>('live_rtmp_list');
    } catch {
      // ignore
    }
  }

  async function addRtmpPull() {
    rtmpError = null;
    try {
      const info = await invoke<LiveStreamInfo>('live_rtmp_start_pull', {
        name: rtmpName.trim() || 'Stream RTMP',
        url: rtmpUrl.trim(),
      });
      streams = [...streams, info];
      rtmpName = '';
      onAssign(
        { name: info.name, kind: 'stream', path: info.local_url, subtitle: info.source_url },
        true,
      );
    } catch (err) {
      rtmpError = String(err);
    }
  }

  async function startRtmpPush() {
    rtmpError = null;
    try {
      const info = await invoke<LiveStreamInfo>('live_rtmp_start_push', {
        name: rtmpName.trim() || 'RTMP Push Local',
        port: Number(pushPort) || 1935,
        streamKey: pushKey.trim() || 'osvj',
      });
      streams = [...streams, info];
      onAssign(
        { name: info.name, kind: 'stream', path: info.local_url, subtitle: info.source_url },
        false,
      );
    } catch (err) {
      rtmpError = String(err);
    }
  }

  async function stopStream(id: string) {
    await invoke('live_rtmp_stop', { id }).catch(() => {});
    await refreshStreams();
  }

  async function refreshNdi() {
    ndiBusy = true;
    try {
      ndiStatus = await invoke<NdiRuntimeStatus>('live_ndi_status');
      if (ndiStatus.available) {
        ndiSources = await invoke<NdiSourceInfo[]>('live_ndi_discover', { timeoutMs: 1100 });
      }
    } catch {
      // ignore
    } finally {
      ndiBusy = false;
    }
  }

  async function startMobileServer() {
    mobileError = null;
    try {
      const info = await invoke<MobileCamServerInfo>('live_mobile_start');
      mobileInfo = info;
      mobileCamReceiver.connectHub(info.host_ws_url);
    } catch (err) {
      mobileError = String(err);
    }
  }

  async function stopMobileServer() {
    mobileCamReceiver.disconnectHub();
    await invoke('live_mobile_stop').catch(() => {});
    mobileInfo = null;
  }

  onMount(() => {
    void refreshCaptures();
    void refreshStreams();
    void refreshNdi();
    void invoke<MobileCamServerInfo | null>('live_mobile_info')
      .then((info) => {
        if (info?.running) {
          mobileInfo = info;
          mobileCamReceiver.connectHub(info.host_ws_url);
        }
      })
      .catch(() => {});
    const unsub = mobileCamReceiver.subscribe((cams) => {
      mobileCams = cams;
    });
    return () => unsub();
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="modal-backdrop" onclick={(e) => { if (e.target === e.currentTarget) onClose(); }}>
  <div class="modal-card live-inputs-modal">
    <div class="li-head">
      <div>
        <h3>Entradas de Vídeo en Vivo</h3>
        <small>Capturadoras HDMI/USB · RTMP Pull/Push · NDI en red · Cámara Móvil (iPhone Web &amp; App Android)</small>
      </div>
      <button class="pill" onclick={onClose}>Cerrar</button>
    </div>

    <div class="li-tabs">
      <button class="pill ghost" class:active={tab === 'capture'} onclick={() => { tab = 'capture'; void refreshCaptures(); }}>Capturadoras ({captures.length})</button>
      <button class="pill ghost" class:active={tab === 'rtmp'} onclick={() => { tab = 'rtmp'; void refreshStreams(); }}>RTMP / RTSP ({streams.length})</button>
      <button class="pill ghost" class:active={tab === 'ndi'} onclick={() => { tab = 'ndi'; void refreshNdi(); }}>NDI ({ndiSources.length})</button>
      <button class="pill ghost" class:active={tab === 'mobile'} onclick={() => (tab = 'mobile')}>Cámara Móvil ({mobileCams.length})</button>
    </div>

    {#if tab === 'capture'}
      <div class="li-section">
        <div class="li-row-head">
          <strong>Capturadoras USB / HDMI / Webcams / OBS Virtual Cam</strong>
          <button class="mini-pill" onclick={() => void refreshCaptures()}>Actualizar USB</button>
        </div>
        {#if captures.length === 0}
          <p class="hint">No se detectaron capturadoras ni cámaras. Conecta tu capturadora HDMI-USB y pulsa «Actualizar USB».</p>
        {:else}
          <div class="li-list">
            {#each captures as dev (dev.deviceId)}
              <div class="li-item">
                <div>
                  <b>{dev.label}</b>
                  <small>DirectShow / UVC · Hasta 1080p60</small>
                </div>
                <div class="actions-row">
                  <button
                    class="mini-pill"
                    onclick={() => onAssign({ name: dev.label, kind: 'capture', path: `capture:${dev.deviceId}`, subtitle: 'Capturadora USB/HDMI' }, false)}
                  >Asignar</button>
                  <button
                    class="btn-primary small"
                    onclick={() => onAssign({ name: dev.label, kind: 'capture', path: `capture:${dev.deviceId}`, subtitle: 'Capturadora USB/HDMI' }, true)}
                  >Lanzar</button>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {:else if tab === 'rtmp'}
      <div class="li-section">
        {#if rtmpError}<div class="li-error">{rtmpError}</div>{/if}
        <div class="li-box">
          <strong>Recibir Stream Externo (RTMP Pull / RTSP / HLS / SRT)</strong>
          <div class="actions-row" style="margin-top:6px;">
            <input class="map-input" style="width:150px" bind:value={rtmpName} placeholder="Nombre (ej. Dron)" />
            <input class="map-input" style="flex:1" bind:value={rtmpUrl} placeholder="rtmp://... o rtsp://..." />
            <button class="btn-primary small" onclick={() => void addRtmpPull()}>Conectar</button>
          </div>
        </div>
        <div class="li-box">
          <strong>Servidor RTMP Push Local (para recibir desde OBS, Larix o cámaras)</strong>
          <div class="actions-row" style="margin-top:6px;">
            <label class="map-field" style="width:90px"><span>Puerto</span><input class="num-input" type="number" bind:value={pushPort} /></label>
            <label class="map-field" style="flex:1"><span>Clave de stream</span><input class="map-input" bind:value={pushKey} /></label>
            <button class="pill" onclick={() => void startRtmpPush()}>Iniciar Receptor RTMP</button>
          </div>
        </div>
        {#if streams.length > 0}
          <div class="li-list">
            {#each streams as st (st.id)}
              <div class="li-item">
                <div>
                  <b>{st.name} ({st.mode.toUpperCase()})</b>
                  <small>{st.source_url}</small>
                </div>
                <div class="actions-row">
                  <button
                    class="btn-primary small"
                    onclick={() => onAssign({ name: st.name, kind: 'stream', path: st.local_url, subtitle: st.source_url }, true)}
                  >Lanzar</button>
                  <button class="mini-btn danger" onclick={() => void stopStream(st.id)} title="Detener">×</button>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {:else if tab === 'ndi'}
      <div class="li-section">
        <div class="li-row-head">
          <strong>Fuentes NDI en Red Local</strong>
          <button class="mini-pill" onclick={() => void refreshNdi()} disabled={ndiBusy}>
            {ndiBusy ? 'Buscando…' : 'Buscar NDI'}
          </button>
        </div>
        {#if ndiStatus}
          <div class="li-status" class:ok={ndiStatus.available}>
            <span>{ndiStatus.message}</span>
            {#if !ndiStatus.available}
              <button class="mini-pill" onclick={() => void invoke('open_external', { url: 'https://ndi.video/tools/' })}>
                Descargar NDI Tools
              </button>
            {/if}
          </div>
        {/if}
        {#if ndiSources.length > 0}
          <div class="li-list">
            {#each ndiSources as src (src.name)}
              <div class="li-item">
                <div>
                  <b>{src.name}</b>
                  <small>{src.url || 'NDI Red Local'}</small>
                </div>
                <button
                  class="btn-primary small"
                  onclick={() => onAssign({ name: src.name, kind: 'ndi', path: src.name, subtitle: 'Entrada NDI' }, true)}
                >Lanzar NDI</button>
              </div>
            {/each}
          </div>
        {:else if ndiStatus?.available}
          <p class="hint">No se encontraron emisores NDI activos en la red. Inicia OBS NDI, NDI Studio o una cámara NDI y pulsa «Buscar NDI».</p>
        {/if}
      </div>
    {:else if tab === 'mobile'}
      <div class="li-section">
        {#if mobileError}<div class="li-error">{mobileError}</div>{/if}
        <div class="li-row-head">
          <div>
            <strong>Cámara Móvil por Wi-Fi (iPhone Web App + App Android)</strong>
            <small>Transmisión WebRTC directa en red local (~50 ms de latencia)</small>
          </div>
          {#if mobileInfo?.running}
            <button class="pill ghost" onclick={() => void stopMobileServer()}>Detener servidor</button>
          {:else}
            <button class="btn-primary small" onclick={() => void startMobileServer()}>Activar Cámara Móvil</button>
          {/if}
        </div>

        {#if mobileInfo?.running}
          <div class="li-mobile-grid">
            <div class="li-qr-card">
              <div class="li-qr-svg">{@html mobileInfo.qr_svg}</div>
              <small>Escanea con la cámara del iPhone o con la App Android OSVJ Cam</small>
            </div>
            <div class="li-mobile-info">
              <label class="map-field">
                <span>URL HTTPS en tu Wi-Fi local</span>
                <input class="map-input" readonly value={mobileInfo.phone_url} />
              </label>
              <p class="hint">
                <b>iPhone (Safari):</b> al abrir el enlace HTTPS local, pulsa «Mostrar detalles → Visitar este sitio web» para aceptar el certificado local y permitir acceso a la cámara.<br />
                <b>Android:</b> funciona directo en Chrome o usando la app nativa <code>mobile/android-cam</code> (CameraX 60fps + multi-lente).
              </p>
              <strong>Teléfonos conectados ({mobileCams.length})</strong>
              {#if mobileCams.length === 0}
                <p class="hint">Esperando que un teléfono pulse «Transmitir a OSVJ»…</p>
              {:else}
                <div class="li-list">
                  {#each mobileCams as cam (cam.id)}
                    <div class="li-item">
                      <div>
                        <b>{cam.name}</b>
                        <small>
                          {cam.state === 'connected'
                            ? cam.transport === 'ws'
                              ? 'EN VIVO · Wi-Fi Directo (WS)'
                              : 'EN VIVO · WebRTC'
                            : 'Conectando…'}
                        </small>
                      </div>
                      <div class="actions-row">
                        <button
                          class="mini-pill"
                          onclick={() => onAssign({ name: cam.name, kind: 'mobile', path: `mobile:${cam.id}`, subtitle: 'Cámara Móvil' }, false)}
                        >Asignar a slot</button>
                        <button
                          class="btn-primary small"
                          onclick={() => onAssign({ name: cam.name, kind: 'mobile', path: `mobile:${cam.id}`, subtitle: 'Cámara Móvil' }, true)}
                        >Lanzar</button>
                      </div>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          </div>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .live-inputs-modal {
    width: min(740px, 95vw);
    max-height: 86vh;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .li-head, .li-row-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
  }
  .li-head h3 { margin: 0; font-size: 16px; }
  .li-head small, .li-row-head small { display: block; font-size: 11px; color: var(--text-muted); }
  .li-tabs { display: flex; flex-wrap: wrap; gap: 6px; }
  .li-section { display: flex; flex-direction: column; gap: 10px; }
  .li-box {
    padding: 10px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid rgba(255, 255, 255, 0.09);
  }
  .li-list { display: flex; flex-direction: column; gap: 6px; }
  .li-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid rgba(255, 255, 255, 0.1);
  }
  .li-item b { display: block; font-size: 12.5px; }
  .li-item small { font-size: 10.5px; color: var(--text-muted); word-break: break-all; }
  .li-status {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 10px;
    background: rgba(245, 158, 11, 0.14);
    border: 1px solid rgba(245, 158, 11, 0.35);
    font-size: 11.5px;
  }
  .li-status.ok {
    background: rgba(34, 197, 94, 0.14);
    border-color: rgba(34, 197, 94, 0.35);
  }
  .li-error {
    padding: 8px 10px;
    border-radius: 8px;
    background: rgba(239, 68, 68, 0.16);
    border: 1px solid rgba(239, 68, 68, 0.45);
    color: #fecaca;
    font-size: 11.5px;
  }
  .li-mobile-grid {
    display: grid;
    grid-template-columns: 196px minmax(0, 1fr);
    gap: 14px;
    align-items: start;
  }
  .li-qr-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 10px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid rgba(167, 139, 250, 0.3);
    text-align: center;
  }
  .li-qr-svg {
    width: 176px;
    height: 176px;
    border-radius: 8px;
    overflow: hidden;
    background: #fff;
    padding: 4px;
    display: grid;
    place-items: center;
  }
  .li-qr-svg :global(svg) {
    width: 100%;
    height: 100%;
    display: block;
  }
  .li-qr-card small { font-size: 10.5px; color: var(--text-muted); }
  .li-mobile-info { display: flex; flex-direction: column; gap: 8px; }
</style>
