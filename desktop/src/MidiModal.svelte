<script lang="ts">
  import {
    MIDI_PROFILES,
    midiEngine,
    type MidiEngineSnapshot,
    type MidiLearnBinding,
    type MidiProfileId,
  } from './midi';

  let {
    snapshot,
    onClose,
  }: {
    snapshot: MidiEngineSnapshot;
    onClose: () => void;
  } = $props();

  const quickLearnTargets: { target: MidiLearnBinding['target']; label: string }[] = [
    { target: 'master', label: 'Maestro' },
    { target: 'crossfader', label: 'Crossfader A/B' },
    { target: 'blackout', label: 'Blackout (B)' },
    { target: 'stopAll', label: 'Quitar todo (X)' },
    { target: 'playToggle', label: 'Play / Pausa' },
    { target: 'tapTempo', label: 'Tap Tempo' },
    { target: 'layerOpacity:0', label: 'Fader Capa 1' },
    { target: 'layerOpacity:1', label: 'Fader Capa 2' },
    { target: 'layerOpacity:2', label: 'Fader Capa 3' },
    { target: 'layerOpacity:3', label: 'Fader Capa 4' },
    { target: 'column:0', label: 'Columna 1' },
    { target: 'column:1', label: 'Columna 2' },
    { target: 'column:2', label: 'Columna 3' },
    { target: 'column:3', label: 'Columna 4' },
  ];

  let activeProfileInfo = $derived(
    MIDI_PROFILES.find((p) => p.id === snapshot.profile) ?? MIDI_PROFILES[0],
  );
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="modal-backdrop" onclick={(e) => { if (e.target === e.currentTarget) onClose(); }}>
  <div class="modal-card midi-modal">
    <div class="midi-head">
      <div>
        <h3>Controlador MIDI · Akai Nativo &amp; Launchpad</h3>
        <small>
          {#if !snapshot.supported}
            Web MIDI no soportado en este navegador/WebView
          {:else if snapshot.connected}
            {snapshot.inputs.length} entrada(s) · {snapshot.outputs.length} salida(s) · Perfil activo: <b>{snapshot.profile === 'auto' ? `Auto (${snapshot.detectedProfile})` : snapshot.profile}</b>
          {:else}
            Conecta tu Akai APC40 / APC Mini / LPD8 o Launchpad por USB y pulsa «Detectar»
          {/if}
        </small>
      </div>
      <div class="actions-row">
        <button class="pill ghost" onclick={() => void midiEngine.init()}>Detectar USB</button>
        <button class="pill" onclick={onClose}>Cerrar</button>
      </div>
    </div>

    {#if snapshot.error}
      <div class="midi-error">{snapshot.error}</div>
    {/if}

    <div class="midi-grid">
      <label class="map-field">
        <span>Dispositivo de entrada (MIDI IN)</span>
        <select
          class="map-select"
          value={snapshot.selectedInputId}
          onchange={(e) => midiEngine.setSelectedInput((e.currentTarget as HTMLSelectElement).value)}
        >
          <option value="all">Todos los dispositivos ({snapshot.inputs.length})</option>
          {#each snapshot.inputs as dev (dev.id)}
            <option value={dev.id}>{dev.name} {dev.manufacturer ? `· ${dev.manufacturer}` : ''}</option>
          {/each}
        </select>
      </label>

      <label class="map-field">
        <span>Salida LED Feedback (MIDI OUT)</span>
        <select
          class="map-select"
          value={snapshot.selectedOutputId}
          onchange={(e) => midiEngine.setSelectedOutput((e.currentTarget as HTMLSelectElement).value)}
        >
          <option value="auto">Automático (todos los pads)</option>
          <option value="none">Desactivado</option>
          {#each snapshot.outputs as dev (dev.id)}
            <option value={dev.id}>{dev.name}</option>
          {/each}
        </select>
      </label>

      <label class="map-field" style="grid-column: 1 / -1;">
        <span>Perfil de controlador</span>
        <select
          class="map-select"
          value={snapshot.profile}
          onchange={(e) => midiEngine.setProfile((e.currentTarget as HTMLSelectElement).value as MidiProfileId)}
        >
          {#each MIDI_PROFILES as p (p.id)}
            <option value={p.id}>{p.label}</option>
          {/each}
        </select>
        <small class="midi-hint">{activeProfileInfo.hint}</small>
      </label>
    </div>

    <div class="midi-status-strip">
      <label class="map-check compact">
        <input
          type="checkbox"
          checked={snapshot.ledFeedback}
          onchange={(e) => midiEngine.setLedFeedback((e.currentTarget as HTMLInputElement).checked)}
        />
        LED Feedback en pads (Verde = En vivo · Rojo = Cargado · Azul = Seleccionado)
      </label>
      <div class="midi-monitor">
        {#if snapshot.lastMessage}
          <span class="chip green">
            {snapshot.lastMessage.deviceName} · Ch {snapshot.lastMessage.channel} ·
            {snapshot.lastMessage.type.toUpperCase()} {snapshot.lastMessage.number} · Val {snapshot.lastMessage.value}
          </span>
        {:else}
          <span class="chip">Esperando señal MIDI…</span>
        {/if}
      </div>
    </div>

    <div class="midi-learn-box">
      <div class="midi-learn-head">
        <div>
          <strong>MIDI Learn (Mapeo libre)</strong>
          <small>
            {#if snapshot.learnTarget}
              Toca ahora un pad, botón o fader en tu controlador para asignarlo…
            {:else}
              Haz clic en un control y luego mueve el fader o pulsa el botón en tu MIDI
            {/if}
          </small>
        </div>
        {#if snapshot.learnTarget}
          <button class="pill ghost" onclick={() => midiEngine.startLearn(null)}>Cancelar Learn</button>
        {:else if snapshot.bindings.length > 0}
          <button class="pill ghost" onclick={() => midiEngine.clearBindings()}>Limpiar mapeos</button>
        {/if}
      </div>

      <div class="midi-learn-chips">
        {#each quickLearnTargets as item (item.target)}
          {@const existing = snapshot.bindings.find((b) => b.target === item.target)}
          <button
            class="mini-pill"
            class:active={snapshot.learnTarget === item.target}
            class:mapped={!!existing}
            onclick={() =>
              midiEngine.startLearn(snapshot.learnTarget === item.target ? null : item.target)}
            title={existing ? `Asignado a Ch${existing.channel} ${existing.msgType} ${existing.number}` : 'Clic para aprender MIDI'}
          >
            {item.label}
            {#if existing}
              <small>({existing.msgType === 'cc' ? 'CC' : 'N'}{existing.number})</small>
            {/if}
          </button>
        {/each}
      </div>

      {#if snapshot.bindings.length > 0}
        <div class="midi-bindings-list">
          {#each snapshot.bindings as b (b.id)}
            <div class="midi-binding-row">
              <span><b>{b.label}</b> · Ch {b.channel} · {b.msgType.toUpperCase()} {b.number}</span>
              <button class="mini-btn danger" onclick={() => midiEngine.removeBinding(b.id)} title="Quitar mapeo">×</button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .midi-modal {
    width: min(680px, 94vw);
    max-height: 86vh;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .midi-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 10px;
  }
  .midi-head h3 {
    margin: 0;
    font-size: 16px;
  }
  .midi-head small {
    color: var(--text-muted);
    font-size: 11px;
  }
  .midi-error {
    padding: 8px 10px;
    border-radius: 8px;
    background: rgba(239, 68, 68, 0.16);
    border: 1px solid rgba(239, 68, 68, 0.45);
    color: #fecaca;
    font-size: 11.5px;
  }
  .midi-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .midi-hint {
    font-size: 10.5px;
    color: var(--text-muted);
    margin-top: 2px;
  }
  .midi-status-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid rgba(255, 255, 255, 0.08);
  }
  .midi-learn-box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.03);
    border: 1px solid rgba(167, 139, 250, 0.18);
  }
  .midi-learn-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }
  .midi-learn-head small {
    display: block;
    font-size: 11px;
    color: var(--text-muted);
  }
  .midi-learn-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .midi-learn-chips .mini-pill.mapped {
    border-color: rgba(74, 222, 128, 0.55);
    background: rgba(34, 197, 94, 0.15);
  }
  .midi-learn-chips .mini-pill.active {
    border-color: #f59e0b;
    background: rgba(245, 158, 11, 0.25);
    color: #fff;
  }
  .midi-bindings-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 120px;
    overflow: auto;
  }
  .midi-binding-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11px;
    padding: 4px 8px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.04);
  }
</style>
