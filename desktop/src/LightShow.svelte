<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import StageVisualizer3D from './StageVisualizer3D.svelte';
  import {
    clampCoord,
    loadStageDesign,
    presetStageDesign,
    saveStageDesign,
    type FixtureMount,
    type FixturePlacement,
    type StageDesign,
    type StageTruss,
    type TrussKind,
  } from './stage3dModel';
  import { midiEngine, type MidiAction, type MidiEngineSnapshot } from './midi';
  import MidiModal from './MidiModal.svelte';

  interface ChannelSpec {
    name: string;
    function: string;
    open_value: number | null;
    strobe_range: [number, number] | null;
  }
  interface FixtureMode {
    name: string;
    channels: ChannelSpec[];
  }
  interface FixtureProfile {
    id: string;
    manufacturer: string;
    name: string;
    category: string;
    modes: FixtureMode[];
    source: string;
  }
  interface UniverseConfig {
    id: string;
    name: string;
    artnet_universe: number;
    target: string;
    transport?: string;
    usb_port?: string;
    enabled: boolean;
  }
  interface UsbDmxDeviceInfo {
    port_name: string;
    label: string;
    recommended_protocol: string;
    vid: number | null;
    pid: number | null;
    manufacturer: string | null;
    product: string | null;
  }
  interface ChauvetXpressStatus {
    available: boolean;
    dll_path: string | null;
    interfaces: string;
    message: string;
  }
  interface PatchedFixture {
    id: string;
    name: string;
    profile_id: string;
    mode_index: number;
    universe_id: string;
    address: number;
    group: string;
    movement: string;
    effect: string;
    invert_pan: boolean;
    invert_tilt: boolean;
    level: number;
  }
  interface CustomMovement {
    id: string;
    label: string;
    shape: string;
    width: number;
    height: number;
    speed: number;
    phase_spread: number;
    reverse: boolean;
    mirror: boolean;
  }
  interface CustomEffect {
    id: string;
    label: string;
    colors: string[];
    color_mode: string;
    dimmer_mode: string;
    speed: number;
    spread: number;
    depth: number;
  }
  interface LightShow {
    schema_version: number;
    name: string;
    universes: UniverseConfig[];
    fixtures: PatchedFixture[];
    custom_profiles: FixtureProfile[];
    custom_movements: CustomMovement[];
    custom_effects: CustomEffect[];
    selected_fixture_ids: string[];
    mix_mode: boolean;
    override_effect: string | null;
    override_targets: string[];
    master: number;
    bpm: number;
    movement_size: number;
    movement_speed: number;
    effect_speed: number;
    output_enabled: boolean;
    blackout: boolean;
  }
  interface PadInfo {
    id: string;
    label: string;
    group: string;
    color: string | null;
    custom: boolean;
  }
  interface UniverseStatus {
    id: string;
    name: string;
    artnet_universe: number;
    target: string;
    transport: string;
    usb_port: string;
    enabled: boolean;
    sent: number;
    error: string | null;
  }
  interface Snapshot {
    show: LightShow;
    profiles: FixtureProfile[];
    status: UniverseStatus[];
    movement_pads: PadInfo[];
    effect_pads: PadInfo[];
  }
  interface OflEntry {
    path: string;
    label: string;
  }
  interface CreatorChannel {
    name: string;
    function: string;
  }

  let { onSwitchMode }: { onSwitchMode: () => void } = $props();

  type Tab = 'pads' | 'cues' | 'stage3d' | 'fixtures' | 'catalog' | 'creator';

  interface LightCue {
    id: string;
    name: string;
    master: number;
    movement_size: number;
    movement_speed: number;
    effect_speed: number;
    fixtures: { id: string; movement: string; effect: string; level: number }[];
  }

  const creatorFunctions = [
    { id: 'pan', label: 'Pan' },
    { id: 'pan_fine', label: 'Pan fino' },
    { id: 'tilt', label: 'Tilt' },
    { id: 'tilt_fine', label: 'Tilt fino' },
    { id: 'dimmer', label: 'Dimmer' },
    { id: 'shutter', label: 'Shutter' },
    { id: 'strobe', label: 'Strobe' },
    { id: 'red', label: 'Rojo' },
    { id: 'green', label: 'Verde' },
    { id: 'blue', label: 'Azul' },
    { id: 'white', label: 'Blanco' },
    { id: 'amber', label: 'Ámbar' },
    { id: 'ultraviolet', label: 'Ultravioleta' },
    { id: 'color_wheel', label: 'Rueda de color' },
    { id: 'gobo', label: 'Gobo' },
    { id: 'prism', label: 'Prisma' },
    { id: 'focus', label: 'Enfoque' },
    { id: 'zoom', label: 'Zoom' },
    { id: 'frost', label: 'Frost' },
    { id: 'speed', label: 'Velocidad' },
    { id: 'effect', label: 'Efecto' },
    { id: 'macro', label: 'Macro' },
    { id: 'other', label: 'Otro' },
  ];

  let loading = $state(true);
  let error = $state<string | null>(null);
  let show = $state<LightShow | null>(null);
  let profiles = $state<FixtureProfile[]>([]);
  let status = $state<UniverseStatus[]>([]);
  let movementPads = $state<PadInfo[]>([]);
  let effectPads = $state<PadInfo[]>([]);
  let tab = $state<Tab>('pads');
  let showStage3D = $state(true);
  let midiModalOpen = $state(false);
  let midiSnap = $state<MidiEngineSnapshot>(midiEngine.getSnapshot());
  let frozen = $state(false);
  let lsTapTimes: number[] = [];
  let cues = $state<LightCue[]>(loadSavedCues());
  let cueNameDraft = $state('');
  let cuePlaying = $state(false);
  let cueStepBeats = $state(8);
  let activeCueIndex = $state<number | null>(null);
  let toast = $state<string | null>(null);

  // --- USB DMX (Chauvet DJ Xpress / ENTTEC / FTDI) ---
  let usbDevices = $state<UsbDmxDeviceInfo[]>([]);
  let chauvetXpress = $state<ChauvetXpressStatus | null>(null);
  let usbScanning = $state(false);

  async function refreshUsbDevices(notify = false) {
    usbScanning = true;
    try {
      const [devs, xpress] = await Promise.all([
        invoke<UsbDmxDeviceInfo[]>('lightshow_list_usb_dmx'),
        invoke<ChauvetXpressStatus>('lightshow_chauvet_xpress_status'),
      ]);
      usbDevices = devs;
      chauvetXpress = xpress;
      if (notify) {
        const parts: string[] = [];
        if (xpress.available) {
          parts.push(
            xpress.interfaces
              ? `Chauvet Xpress: ${xpress.interfaces}`
              : 'Driver Chauvet ShowXpress (efk_hardware.dll) listo',
          );
        }
        if (devs.length > 0) parts.push(`${devs.length} puerto(s) USB/COM`);
        showToast(
          parts.length > 0
            ? parts.join(' · ')
            : 'No se detectaron interfaces USB DMX ni ShowXpress',
        );
      }
    } catch (err) {
      if (notify) showToast(`Error buscando USB DMX: ${String(err)}`);
    } finally {
      usbScanning = false;
    }
  }

  function isUsbTransport(transport?: string): boolean {
    return (
      transport === 'usb_chauvet' ||
      transport === 'usb_enttec_pro' ||
      transport === 'usb_open_dmx'
    );
  }

  // --- Diseñador de Escenario 3D (Truss por metros + Drag & Drop + Menú contextual DMX) ---
  let stageDesign = $state<StageDesign>(loadStageDesign());
  let stageSnap = $state(true);
  let trussDraft = $state<{
    name: string;
    kind: TrussKind;
    lengthM: number;
    heightM: number;
    x: number;
    y: number;
    z: number;
    rotY: number;
  }>({
    name: 'Puente Truss 6m',
    kind: 'horizontal',
    lengthM: 6,
    heightM: 4.2,
    x: 0,
    y: 4.2,
    z: -2.2,
    rotY: 0,
  });

  interface FixtureContextMenu {
    fixtureId: string;
    x: number;
    y: number;
  }
  let fixtureCtxMenu = $state<FixtureContextMenu | null>(null);

  function updateStageDesign(next: StageDesign) {
    stageDesign = next;
    saveStageDesign(next);
  }

  function addTrussToStage() {
    const kind = trussDraft.kind;
    const lengthM = clampCoord(Number(trussDraft.lengthM) || 4, 0.3, 20);
    const heightM = clampCoord(Number(trussDraft.heightM) || 4, 0.4, 10);
    const x = clampCoord(Number(trussDraft.x) || 0, -10, 10);
    const y = kind === 'horizontal' ? heightM : clampCoord(Number(trussDraft.y) || 0, 0, 8);
    const z = clampCoord(Number(trussDraft.z) || -2.2, -8, 6);
    const rotY = clampCoord(Number(trussDraft.rotY) || 0, -180, 180);
    const defaultLabel =
      kind === 'horizontal'
        ? `Puente ${lengthM}m`
        : kind === 'vertical'
          ? `Tótem ${heightM}m`
          : kind === 'arch'
            ? `Arco ${lengthM}m`
            : `Cabina ${lengthM}m`;
    const newTruss: StageTruss = {
      id: `t-${Date.now().toString(36)}-${Math.floor(Math.random() * 999)}`,
      name: trussDraft.name.trim() || defaultLabel,
      kind,
      lengthM,
      heightM,
      x,
      y,
      z,
      rotY,
    };
    updateStageDesign({
      ...stageDesign,
      trusses: [...stageDesign.trusses, newTruss],
    });
    showToast(`Estructura añadida: ${newTruss.name}`);
  }

  function removeTrussFromStage(trussId: string) {
    const nextPlacements: Record<string, FixturePlacement> = {};
    for (const [fid, pl] of Object.entries(stageDesign.placements)) {
      nextPlacements[fid] = pl.trussId === trussId ? { ...pl, trussId: null } : pl;
    }
    updateStageDesign({
      ...stageDesign,
      trusses: stageDesign.trusses.filter((t) => t.id !== trussId),
      placements: nextPlacements,
    });
  }

  function applyStagePreset(preset: 'club' | 'festival' | 'totem' | 'empty') {
    const fresh = presetStageDesign(preset);
    updateStageDesign({
      ...fresh,
      placements: stageDesign.placements,
    });
    showToast(`Escenario cargado: ${preset}`);
  }

  function placeFixtureOnStage(fixtureId: string, placement: FixturePlacement) {
    updateStageDesign({
      ...stageDesign,
      placements: {
        ...stageDesign.placements,
        [fixtureId]: placement,
      },
    });
  }

  function clearFixturePlacement(fixtureId: string) {
    const next = { ...stageDesign.placements };
    delete next[fixtureId];
    updateStageDesign({
      ...stageDesign,
      placements: next,
    });
  }

  function openFixtureContextMenu(fixtureId: string, clientX: number, clientY: number) {
    const menuW = 300;
    const menuH = 400;
    const x = Math.max(12, Math.min(window.innerWidth - menuW - 12, clientX));
    const y = Math.max(12, Math.min(window.innerHeight - menuH - 12, clientY));
    fixtureCtxMenu = { fixtureId, x, y };
  }

  function closeFixtureContextMenu() {
    fixtureCtxMenu = null;
  }

  function ctxFixture(): PatchedFixture | null {
    if (!show || !fixtureCtxMenu) return null;
    return show.fixtures.find((f) => f.id === fixtureCtxMenu?.fixtureId) ?? null;
  }

  function ctxPlacement(fixtureId: string): FixturePlacement {
    const existing = stageDesign.placements[fixtureId];
    if (existing) return existing;
    return { x: 0, y: 4.2, z: -2.2, mount: 'hanging', trussId: null };
  }

  function autoAssignFreeAddress(fixture: PatchedFixture) {
    if (!show) return;
    const channels = channelsFor(fixture);
    // Excluir temporalmente este fixture para buscar hueco libre real
    const backup = fixture.address;
    fixture.address = 999;
    const free = nextFreeAddress(fixture.universe_id, channels);
    fixture.address = free ?? backup;
    if (free !== null) {
      void applyConfig();
      showToast(`${fixture.name} → dirección libre DMX ${free}`);
    } else {
      showToast('No hay huecos libres en este universo');
    }
  }

  function loadSavedCues(): LightCue[] {
    try {
      const raw = localStorage.getItem('osvj.lightshow.cues');
      if (raw) {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) return parsed as LightCue[];
      }
    } catch {
      // ignore
    }
    return [];
  }

  function persistCues() {
    try {
      localStorage.setItem('osvj.lightshow.cues', JSON.stringify(cues));
    } catch {
      // ignore
    }
  }

  function tapLightBpm() {
    if (!show) return;
    const now = performance.now();
    if (lsTapTimes.length > 0 && now - lsTapTimes[lsTapTimes.length - 1] > 2200) {
      lsTapTimes = [];
    }
    lsTapTimes.push(now);
    if (lsTapTimes.length > 6) lsTapTimes.shift();
    if (lsTapTimes.length >= 2) {
      let sum = 0;
      for (let i = 1; i < lsTapTimes.length; i += 1) sum += lsTapTimes[i] - lsTapTimes[i - 1];
      const bpm = Math.round(60000 / (sum / (lsTapTimes.length - 1)));
      show.bpm = Math.min(240, Math.max(40, bpm));
      void pushControls();
    }
  }

  function saveCurrentAsCue() {
    if (!show) return;
    const num = cues.length + 1;
    const name = cueNameDraft.trim() || `Escena ${num}`;
    const cue: LightCue = {
      id: `cue-${Date.now().toString(36)}`,
      name,
      master: show.master,
      movement_size: show.movement_size,
      movement_speed: show.movement_speed,
      effect_speed: show.effect_speed,
      fixtures: show.fixtures.map((f) => ({
        id: f.id,
        movement: f.movement,
        effect: f.effect,
        level: f.level,
      })),
    };
    cues = [...cues, cue];
    cueNameDraft = '';
    persistCues();
    showToast(`Escena guardada: ${name}`);
  }

  async function fireCue(index: number) {
    if (!show || !cues[index]) return;
    if (frozen) {
      showToast('FREEZE activo: desactívalo para enviar cambios a DMX');
      return;
    }
    const cue = cues[index];
    activeCueIndex = index;
    const nextShow: LightShow = JSON.parse(JSON.stringify(show));
    nextShow.master = cue.master;
    nextShow.movement_size = cue.movement_size;
    nextShow.movement_speed = cue.movement_speed;
    nextShow.effect_speed = cue.effect_speed;
    for (const saved of cue.fixtures) {
      const target = nextShow.fixtures.find((f) => f.id === saved.id);
      if (target) {
        target.movement = saved.movement;
        target.effect = saved.effect;
        target.level = saved.level;
      }
    }
    try {
      const snapshot = await invoke<Snapshot>('lightshow_apply_config', { show: nextShow });
      adopt(snapshot);
    } catch (err) {
      showToast(`Cue: ${String(err)}`);
    }
  }

  function deleteCue(index: number) {
    cues = cues.filter((_, i) => i !== index);
    if (activeCueIndex === index) activeCueIndex = null;
    else if (activeCueIndex !== null && activeCueIndex > index) activeCueIndex -= 1;
    persistCues();
  }

  function moveCue(index: number, delta: -1 | 1) {
    const target = index + delta;
    if (target < 0 || target >= cues.length) return;
    const next = [...cues];
    [next[index], next[target]] = [next[target], next[index]];
    cues = next;
    if (activeCueIndex === index) activeCueIndex = target;
    else if (activeCueIndex === target) activeCueIndex = index;
    persistCues();
  }

  function moveFixture(index: number, delta: -1 | 1) {
    if (!show) return;
    const target = index + delta;
    if (target < 0 || target >= show.fixtures.length) return;
    const next = [...show.fixtures];
    [next[index], next[target]] = [next[target], next[index]];
    show.fixtures = next;
    void applyConfig();
  }

  function stepCue(delta: number) {
    if (cues.length === 0) return;
    const next =
      activeCueIndex === null
        ? 0
        : (activeCueIndex + delta + cues.length) % cues.length;
    void fireCue(next);
  }

  async function fireQuickOverride(kind: 'home' | 'white' | 'strobe' | 'rainbow' | 'pulse' | 'release') {
    if (!show) return;
    if (kind === 'release') {
      overridePad = null;
      try {
        const snapshot = await invoke<Snapshot>('lightshow_set_override', { pad: null });
        adopt(snapshot);
      } catch {
        // ignore
      }
      return;
    }
    if (kind === 'home') {
      try {
        const snapshot = await invoke<Snapshot>('lightshow_apply_pad', {
          kind: 'movement',
          pad: 'center',
        });
        adopt(snapshot);
        showToast('Override: Home / Centro');
      } catch {
        // ignore
      }
      return;
    }
    const padId =
      kind === 'white'
        ? 'white'
        : kind === 'strobe'
          ? 'strobe'
          : kind === 'rainbow'
            ? 'rainbow'
            : 'pulse';
    try {
      const snapshot = await invoke<Snapshot>('lightshow_set_override', { pad: padId });
      overridePad = padId;
      adopt(snapshot);
    } catch {
      // ignore
    }
  }

  $effect(() => {
    if (!cuePlaying || cues.length === 0 || !show || frozen) return;
    const bpm = Math.min(240, Math.max(40, Number(show.bpm) || 120));
    const stepMs = Math.max(300, Math.round((60000 / bpm) * cueStepBeats));
    const timer = setInterval(() => {
      stepCue(1);
    }, stepMs);
    return () => clearInterval(timer);
  });
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let overridePad = $state<string | null>(null);
  let catalogQuery = $state('');
  let oflEntries = $state<OflEntry[]>([]);
  let oflQuery = $state('');
  let oflLoading = $state(false);
  let oflLoaded = $state(false);
  let oflError = $state<string | null>(null);
  let oflImporting = $state<string | null>(null);
  let creatorKind = $state<'fixture' | 'movement' | 'effect'>('movement');
  let creator = $state({
    manufacturer: '',
    name: '',
    category: 'Moving Head',
    mode: '12 canales',
    channels: [
      { name: 'Pan', function: 'pan' },
      { name: 'Tilt', function: 'tilt' },
      { name: 'Dimmer', function: 'dimmer' },
      { name: 'Strobe', function: 'strobe' },
      { name: 'Rojo', function: 'red' },
      { name: 'Verde', function: 'green' },
      { name: 'Azul', function: 'blue' },
      { name: 'Blanco', function: 'white' },
    ] as CreatorChannel[],
  });
  let movementDraft = $state({
    name: '',
    shape: 'circle',
    width: 80,
    height: 80,
    speed: 1,
    spread: 35,
    reverse: false,
    mirror: false,
  });
  let effectDraft = $state({
    name: '',
    colors: ['#ff2a2a', '#2a6bff'] as string[],
    color_mode: 'solid',
    dimmer_mode: 'solid',
    speed: 1,
    spread: 35,
    depth: 80,
  });

  const movementShapes = [
    { id: 'circle', label: 'Círculo' },
    { id: 'oval', label: 'Óvalo' },
    { id: 'square', label: 'Cuadrado' },
    { id: 'triangle', label: 'Triángulo' },
    { id: 'diamond', label: 'Rombo' },
    { id: 'infinity', label: 'Infinito (figura 8)' },
    { id: 'side_by_side', label: 'Lado a lado (espejado)' },
    { id: 'zigzag', label: 'Zigzag' },
  ];
  const colorModes = [
    { id: 'solid', label: 'Color fijo' },
    { id: 'steps', label: 'Cambio por pasos' },
    { id: 'fade', label: 'Transición suave' },
    { id: 'rainbow', label: 'Arcoíris' },
  ];
  const dimmerModes = [
    { id: 'solid', label: 'Fijo' },
    { id: 'pulse', label: 'Pulso' },
    { id: 'breathe', label: 'Respiración' },
    { id: 'blink', label: 'Parpadeo' },
    { id: 'strobe', label: 'Strobe' },
  ];

  const OFL_CACHE_KEY = 'osvj.oflIndex.v1';

  let targetIds = $derived.by(() => {
    if (!show) return [] as string[];
    if (show.selected_fixture_ids.length === 0) {
      return show.fixtures.map((fixture) => fixture.id);
    }
    return show.selected_fixture_ids;
  });

  let groupNames = $derived.by(() => {
    if (!show) return [] as string[];
    const names: string[] = [];
    for (const fixture of show.fixtures) {
      const group = fixture.group.trim();
      if (group && !names.includes(group)) names.push(group);
    }
    return names;
  });

  let baseMovement = $derived.by(() => {
    if (!show) return null;
    const targets = show.fixtures.filter((fixture) => isTarget(fixture.id));
    if (targets.length === 0) return null;
    const first = targets[0].movement;
    return targets.every((fixture) => fixture.movement === first) ? first : null;
  });

  let baseEffect = $derived.by(() => {
    if (!show) return null;
    const targets = show.fixtures.filter((fixture) => isTarget(fixture.id));
    if (targets.length === 0) return null;
    const first = targets[0].effect;
    return targets.every((fixture) => fixture.effect === first) ? first : null;
  });

  let builtinFiltered = $derived.by(() => {
    const query = catalogQuery.trim().toLowerCase();
    const builtins = profiles.filter((profile) => profile.id.startsWith('builtin:'));
    if (!query) return builtins;
    return builtins.filter((profile) =>
      `${profile.manufacturer} ${profile.name} ${profile.category}`.toLowerCase().includes(query),
    );
  });

  let oflFiltered = $derived.by(() => {
    const query = oflQuery.trim().toLowerCase();
    const list = query
      ? oflEntries.filter(
          (entry) =>
            entry.path.toLowerCase().includes(query) || entry.label.toLowerCase().includes(query),
        )
      : oflEntries;
    return list.slice(0, 80);
  });

  let oflMatchCount = $derived.by(() => {
    const query = oflQuery.trim().toLowerCase();
    if (!query) return oflEntries.length;
    return oflEntries.filter(
      (entry) =>
        entry.path.toLowerCase().includes(query) || entry.label.toLowerCase().includes(query),
    ).length;
  });

  let movementPreviewPath = $derived.by(() =>
    buildMovementPreview(movementDraft.shape, movementDraft.width, movementDraft.height),
  );

  let effectPreviewStyle = $derived.by(() => {
    if (effectDraft.color_mode === 'rainbow') {
      return 'background: conic-gradient(from 0deg, #ff004c, #ffb300, #37ff5c, #1ea7ff, #7c2ae8, #ff004c);';
    }
    const colors = effectDraft.colors.length > 0 ? effectDraft.colors : ['#ffffff'];
    if (effectDraft.color_mode === 'solid') {
      return `background: ${colors[0]};`;
    }
    return `background: linear-gradient(90deg, ${colors.join(', ')});`;
  });

  function buildMovementPreview(shape: string, width: number, height: number): string {
    const cx = 100;
    const cy = 60;
    const ax = Math.max(4, (width / 100) * 78);
    const ay = Math.max(4, (height / 100) * 48);
    const poly = (pts: [number, number][], u: number): [number, number] => {
      const pos = (((u % 1) + 1) % 1) * pts.length;
      const index = Math.floor(pos) % pts.length;
      const f = pos - Math.floor(pos);
      const a = pts[index];
      const b = pts[(index + 1) % pts.length];
      return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
    };
    const tri = (u: number) => {
      const x = ((u % 1) + 1) % 1;
      return x < 0.5 ? x * 2 : 2 - x * 2;
    };
    const segments: string[] = [];
    const samples = 72;
    for (let i = 0; i <= samples; i += 1) {
      const theta = (i / samples) * Math.PI * 2;
      const u = theta / (Math.PI * 2);
      let dx = 0;
      let dy = 0;
      if (shape === 'circle' || shape === 'oval') {
        dx = Math.cos(theta) * ax;
        dy = Math.sin(theta) * ay;
      } else if (shape === 'square') {
        const [x, y] = poly([[-1, -1], [1, -1], [1, 1], [-1, 1]], u);
        dx = x * ax;
        dy = y * ay;
      } else if (shape === 'diamond') {
        const [x, y] = poly([[0, -1], [1, 0], [0, 1], [-1, 0]], u);
        dx = x * ax;
        dy = y * ay;
      } else if (shape === 'triangle') {
        const [x, y] = poly([[0, -1], [1, 1], [-1, 1]], u);
        dx = x * ax;
        dy = y * ay;
      } else if (shape === 'infinity') {
        dx = Math.sin(theta) * ax;
        dy = Math.sin(2 * theta) * ay * 0.75;
      } else if (shape === 'side_by_side') {
        const side = Math.sin(theta) >= 0 ? 1 : -1;
        dx = (side * 0.35 + 0.5 * Math.sin(theta)) * ax;
        dy = Math.sin(theta) * ay * 0.4;
      } else if (shape === 'zigzag') {
        dx = (tri(u) * 2 - 1) * ax;
        dy = (Math.floor(u * 2) % 2 === 0 ? -0.5 : 0.5) * ay;
      }
      segments.push(`${i === 0 ? 'M' : 'L'} ${(cx + dx).toFixed(1)} ${(cy + dy).toFixed(1)}`);
    }
    return segments.join(' ');
  }

  function showToast(message: string) {
    toast = message;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), 3200);
  }

  function adopt(snapshot: Snapshot) {
    show = snapshot.show;
    profiles = snapshot.profiles;
    status = snapshot.status;
    movementPads = snapshot.movement_pads;
    effectPads = snapshot.effect_pads;
    overridePad = snapshot.show.override_effect;
  }

  async function reload() {
    try {
      adopt(await invoke<Snapshot>('lightshow_snapshot'));
      error = null;
    } catch (err) {
      error = String(err);
    } finally {
      loading = false;
    }
  }

  async function applyConfig() {
    if (!show) return;
    const payload = JSON.parse(JSON.stringify(show)) as LightShow;
    try {
      adopt(await invoke<Snapshot>('lightshow_apply_config', { show: payload }));
    } catch (err) {
      showToast(String(err));
      await reload();
    }
  }

  async function pushControls() {
    if (!show) return;
    try {
      adopt(
        await invoke<Snapshot>('lightshow_set_controls', {
          controls: {
            master: show.master,
            blackout: show.blackout,
            output_enabled: show.output_enabled,
            bpm: show.bpm,
            movement_size: show.movement_size,
            movement_speed: show.movement_speed,
            effect_speed: show.effect_speed,
          },
        }),
      );
    } catch (err) {
      showToast(String(err));
    }
  }

  function isTarget(id: string): boolean {
    if (!show) return false;
    return (
      show.selected_fixture_ids.length === 0 || show.selected_fixture_ids.includes(id)
    );
  }

  function isFixtureSelected(id: string): boolean {
    return isTarget(id);
  }

  function toggleFixture(id: string) {
    if (!show) return;
    const current = isTarget(id)
      ? show.fixtures.map((fixture) => fixture.id)
      : [...show.selected_fixture_ids];
    const next = current.includes(id)
      ? current.filter((item) => item !== id)
      : [...current, id];
    show.selected_fixture_ids =
      next.length === show.fixtures.length ? [] : next;
    void applyConfig();
  }

  function selectAllFixtures() {
    if (!show) return;
    show.selected_fixture_ids = [];
    void applyConfig();
  }

  function selectGroup(group: string) {
    if (!show) return;
    const ids = show.fixtures
      .filter((fixture) => fixture.group.trim() === group)
      .map((fixture) => fixture.id);
    show.selected_fixture_ids = ids.length === show.fixtures.length ? [] : ids;
    void applyConfig();
  }

  function padLabel(id: string | null): string {
    if (!id) return 'Mixto';
    return (
      [...movementPads, ...effectPads].find((pad) => pad.id === id)?.label ??
      id.replace(/^(mov|fx)\./, '')
    );
  }

  async function applyBasePad(kind: 'movement' | 'effect', pad: string) {
    try {
      adopt(await invoke<Snapshot>('lightshow_apply_pad', { kind, pad }));
    } catch (err) {
      showToast(String(err));
    }
  }

  function effectPointerDown(event: PointerEvent, pad: string) {
    if (!show?.mix_mode) return;
    event.preventDefault();
    try {
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    } catch {
      // sin captura de puntero el release sigue funcionando si queda dentro del pad
    }
    overridePad = pad;
    void invoke<Snapshot>('lightshow_set_override', { pad })
      .then(adopt)
      .catch((err) => showToast(String(err)));
  }

  function effectPointerUp(pad: string) {
    if (!show?.mix_mode || overridePad !== pad) return;
    overridePad = null;
    void invoke<Snapshot>('lightshow_set_override', { pad: null })
      .then(adopt)
      .catch((err) => showToast(String(err)));
  }

  async function toggleMixMode() {
    if (!show) return;
    const next = !show.mix_mode;
    if (!next) {
      overridePad = null;
      try {
        adopt(await invoke<Snapshot>('lightshow_set_override', { pad: null }));
      } catch {
        // seguimos apagando el modo mezcla igualmente
      }
    }
    if (!show) return;
    show.mix_mode = next;
    await applyConfig();
  }

  function profileById(id: string): FixtureProfile | undefined {
    return profiles.find((profile) => profile.id === id);
  }

  function channelsFor(fixture: PatchedFixture): number {
    const profile = profileById(fixture.profile_id);
    const mode = profile?.modes[fixture.mode_index] ?? profile?.modes[0];
    return Math.max(mode?.channels.length ?? 1, 1);
  }

  function nextFreeAddress(universeId: string, channels: number): number | null {
    if (!show) return null;
    const used = new Uint8Array(512);
    for (const fixture of show.fixtures) {
      if (fixture.universe_id !== universeId) continue;
      const count = channelsFor(fixture);
      for (let i = 0; i < count; i += 1) {
        const index = fixture.address - 1 + i;
        if (index >= 0 && index < 512) used[index] = 1;
      }
    }
    for (let start = 0; start + channels <= 512; start += 1) {
      let free = true;
      for (let i = 0; i < channels; i += 1) {
        if (used[start + i]) {
          free = false;
          break;
        }
      }
      if (free) return start + 1;
    }
    return null;
  }

  async function addFixture(profile?: FixtureProfile, silent = false) {
    if (!show) return;
    const selectedProfile =
      profile ?? profiles.find((item) => item.id === 'builtin:beam16') ?? profiles[0];
    if (!selectedProfile) {
      showToast('No hay perfiles disponibles');
      return;
    }
    const universe = show.universes[0];
    if (!universe) {
      showToast('Añadí primero un universo DMX');
      return;
    }
    const channels = selectedProfile.modes[0]?.channels.length ?? 1;
    const address = nextFreeAddress(universe.id, channels);
    if (address === null) {
      showToast('No hay direcciones libres en el universo para ese fixture');
      return;
    }
    const id = `f${Date.now().toString(36)}${Math.floor(Math.random() * 999)}`;
    const baseName = selectedProfile.name.replace(/\s+\d+CH$/i, '').trim();
    const fixture: PatchedFixture = {
      id,
      name: `${baseName} ${show.fixtures.length + 1}`,
      profile_id: selectedProfile.id,
      mode_index: 0,
      universe_id: universe.id,
      address,
      group: '',
      movement: 'mov.center',
      effect: 'fx.white',
      invert_pan: false,
      invert_tilt: false,
      level: 1,
    };
    show.fixtures.push(fixture);
    if (show.selected_fixture_ids.length > 0) {
      show.selected_fixture_ids = [...show.selected_fixture_ids, id];
    }
    await applyConfig();
    if (!silent) showToast(`${fixture.name} añadido en ${universe.name} · dirección ${address}`);
  }

  function removeFixture(id: string) {
    if (!show) return;
    show.fixtures = show.fixtures.filter((fixture) => fixture.id !== id);
    show.selected_fixture_ids = show.selected_fixture_ids.filter((item) => item !== id);
    void applyConfig();
  }

  function addUniverse() {
    if (!show) return;
    const maxArtnet = Math.max(...show.universes.map((universe) => universe.artnet_universe), -1);
    const previous = show.universes[show.universes.length - 1];
    show.universes.push({
      id: `u${Date.now().toString(36)}${Math.floor(Math.random() * 999)}`,
      name: `Universo ${show.universes.length + 1}`,
      artnet_universe: Math.min(32767, maxArtnet + 1),
      target: previous?.target ?? '127.0.0.1',
      transport: 'artnet',
      usb_port: '',
      enabled: true,
    });
    void applyConfig();
  }

  function removeUniverse(id: string) {
    if (!show || show.universes.length <= 1) return;
    show.universes = show.universes.filter((universe) => universe.id !== id);
    const removedFixtures = show.fixtures
      .filter((fixture) => fixture.universe_id === id)
      .map((fixture) => fixture.id);
    show.fixtures = show.fixtures.filter((fixture) => fixture.universe_id !== id);
    show.selected_fixture_ids = show.selected_fixture_ids.filter(
      (item) => !removedFixtures.includes(item),
    );
    void applyConfig();
  }

  function universeStatus(id: string): UniverseStatus | undefined {
    return status.find((item) => item.id === id);
  }

  function addCreatorChannel() {
    creator.channels.push({
      name: `Canal ${creator.channels.length + 1}`,
      function: 'other',
    });
  }

  function removeCreatorChannel(index: number) {
    if (creator.channels.length <= 1) return;
    creator.channels.splice(index, 1);
  }

  function slug(value: string): string {
    return value
      .toLowerCase()
      .normalize('NFD')
      .replace(/[\u0300-\u036f]/g, '')
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-|-$/g, '');
  }

  async function saveCreatorProfile() {
    if (!creator.name.trim()) {
      showToast('Escribí un nombre de modelo para el fixture');
      return;
    }
    const channels: ChannelSpec[] = creator.channels
      .filter((channel) => channel.name.trim())
      .map((channel) => ({
        name: channel.name.trim(),
        function: channel.function,
        open_value: channel.function === 'shutter' ? 255 : null,
        strobe_range: null,
      }));
    if (channels.length === 0) {
      showToast('El fixture necesita al menos un canal');
      return;
    }
    const profile: FixtureProfile = {
      id: `user:${slug(creator.manufacturer || 'usuario')}:${slug(creator.name)}:${Date.now().toString(36)}`,
      manufacturer: creator.manufacturer.trim() || 'Usuario',
      name: creator.name.trim(),
      category: creator.category.trim() || 'Personalizado',
      modes: [
        {
          name: creator.mode.trim() || 'Modo 1',
          channels,
        },
      ],
      source: 'Usuario',
    };
    try {
      adopt(await invoke<Snapshot>('lightshow_add_profile', { profile }));
      showToast(`Perfil creado: ${profile.name}`);
      tab = 'fixtures';
    } catch (err) {
      showToast(String(err));
    }
  }

  async function saveCustomMovement() {
    if (!show) return;
    if (!movementDraft.name.trim()) {
      showToast('Poné un nombre al movimiento');
      return;
    }
    const id = `custom.mov.${slug(movementDraft.name)}.${Date.now().toString(36)}`;
    const custom: CustomMovement = {
      id,
      label: movementDraft.name.trim(),
      shape: movementDraft.shape,
      width: movementDraft.width / 100,
      height: movementDraft.height / 100,
      speed: movementDraft.speed,
      phase_spread: movementDraft.spread / 100,
      reverse: movementDraft.reverse,
      mirror: movementDraft.mirror,
    };
    show.custom_movements = [...show.custom_movements, custom];
    await applyConfig();
    showToast(`Movimiento guardado en el launchpad: ${custom.label}`);
    movementDraft.name = '';
  }

  async function applyCustomMovement(id: string) {
    await applyBasePad('movement', id);
    showToast('Movimiento aplicado a los fixtures seleccionados');
  }

  async function removeCustomMovement(id: string) {
    if (!show) return;
    show.custom_movements = show.custom_movements.filter((item) => item.id !== id);
    show.fixtures = show.fixtures.map((fixture) =>
      fixture.movement === id ? { ...fixture, movement: 'mov.center' } : fixture,
    );
    await applyConfig();
    showToast('Movimiento eliminado del launchpad');
  }

  async function saveCustomEffect() {
    if (!show) return;
    if (!effectDraft.name.trim()) {
      showToast('Poné un nombre al efecto');
      return;
    }
    const id = `custom.fx.${slug(effectDraft.name)}.${Date.now().toString(36)}`;
    const custom: CustomEffect = {
      id,
      label: effectDraft.name.trim(),
      colors: effectDraft.colors.length > 0 ? [...effectDraft.colors] : ['#ffffff'],
      color_mode: effectDraft.color_mode,
      dimmer_mode: effectDraft.dimmer_mode,
      speed: effectDraft.speed,
      spread: effectDraft.spread / 100,
      depth: effectDraft.depth / 100,
    };
    show.custom_effects = [...show.custom_effects, custom];
    await applyConfig();
    showToast(`Efecto guardado en el launchpad: ${custom.label}`);
    effectDraft.name = '';
  }

  async function applyCustomEffect(id: string) {
    await applyBasePad('effect', id);
    showToast('Efecto aplicado a los fixtures seleccionados');
  }

  async function removeCustomEffect(id: string) {
    if (!show) return;
    if (show.override_effect === id) {
      overridePad = null;
      try {
        adopt(await invoke<Snapshot>('lightshow_set_override', { pad: null }));
      } catch {
        // seguimos eliminando el efecto igualmente
      }
    }
    if (!show) return;
    show.custom_effects = show.custom_effects.filter((item) => item.id !== id);
    show.fixtures = show.fixtures.map((fixture) =>
      fixture.effect === id ? { ...fixture, effect: 'fx.white' } : fixture,
    );
    await applyConfig();
    showToast('Efecto eliminado del launchpad');
  }

  function addEffectColor() {
    if (effectDraft.colors.length >= 4) return;
    effectDraft.colors.push('#ffffff');
  }

  function removeEffectColor(index: number) {
    if (effectDraft.colors.length <= 1) return;
    effectDraft.colors.splice(index, 1);
  }

  async function loadOflIndex(force = false) {
    if (!force && oflLoaded) return;
    if (!force) {
      try {
        const cached = localStorage.getItem(OFL_CACHE_KEY);
        if (cached) {
          const parsed = JSON.parse(cached) as { time?: number; items?: OflEntry[] };
          if (
            parsed.time &&
            Date.now() - parsed.time < 86_400_000 &&
            Array.isArray(parsed.items) &&
            parsed.items.length > 0
          ) {
            oflEntries = parsed.items;
            oflLoaded = true;
            return;
          }
        }
      } catch {
        // caché local corrupta: se vuelve a descargar
      }
    }
    oflLoading = true;
    oflError = null;
    try {
      const response = await fetch(
        'https://api.github.com/repos/OpenLightingProject/open-fixture-library/git/trees/master?recursive=1',
        { headers: { Accept: 'application/vnd.github+json' } },
      );
      if (!response.ok) throw new Error(`GitHub respondió ${response.status}`);
      const data = (await response.json()) as {
        tree?: { path?: string; type?: string }[];
      };
      const items: OflEntry[] = (data.tree ?? [])
        .filter(
          (entry) =>
            entry.type === 'blob' &&
            typeof entry.path === 'string' &&
            entry.path.startsWith('fixtures/') &&
            entry.path.endsWith('.json'),
        )
        .map((entry) => {
          const fixturePath = (entry.path as string).slice('fixtures/'.length);
          return {
            path: fixturePath,
            label: fixturePath
              .replace(/\.json$/i, '')
              .replace(/\//g, ' · ')
              .replace(/-/g, ' '),
          };
        });
      oflEntries = items;
      oflLoaded = true;
      try {
        localStorage.setItem(OFL_CACHE_KEY, JSON.stringify({ time: Date.now(), items }));
      } catch {
        // sin localStorage el índice sigue en memoria
      }
    } catch (err) {
      oflError = String(err);
    } finally {
      oflLoading = false;
    }
  }

  async function importOfl(entry: OflEntry) {
    if (!show) return;
    oflImporting = entry.path;
    try {
      const url = `https://raw.githubusercontent.com/OpenLightingProject/open-fixture-library/master/fixtures/${entry.path}`;
      const response = await fetch(url);
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      const data = await response.text();
      const snapshot = await invoke<Snapshot>('lightshow_import_ofl', {
        path: entry.path,
        data,
      });
      adopt(snapshot);
      const imported = snapshot.profiles.find((profile) => profile.source.includes(entry.path));
      if (imported) {
        await addFixture(imported, true);
        showToast(`Importado y añadido: ${imported.manufacturer} · ${imported.name}`);
      } else {
        showToast('Fixture importado al catálogo local');
      }
    } catch (err) {
      showToast(`No se pudo importar: ${String(err)}`);
    } finally {
      oflImporting = null;
    }
  }

  function handleLightShowMidi(action: MidiAction) {
    if (!show) return;
    if (action.kind === 'lightPadMovement') {
      const pad = movementPads[action.index];
      if (pad) void applyBasePad('movement', pad.id);
    } else if (action.kind === 'lightPadEffect') {
      const pad = effectPads[action.index];
      if (pad) void applyBasePad('effect', pad.id);
    } else if (action.kind === 'triggerColumn') {
      if (cues[action.column]) void fireCue(action.column);
      else if (effectPads[action.column]) void applyBasePad('effect', effectPads[action.column].id);
    } else if (action.kind === 'master') {
      show.master = Math.max(0, Math.min(1, action.value));
      void pushControls();
    } else if (action.kind === 'blackout') {
      show.blackout = !show.blackout;
      void pushControls();
    } else if (action.kind === 'tapTempo') {
      tapLightBpm();
    }
  }

  onMount(() => {
    void reload();
    void loadOflIndex(false);
    void refreshUsbDevices(false);
    const unsubMidiState = midiEngine.subscribeState((snap) => {
      midiSnap = snap;
    });
    const unsubMidiActions = midiEngine.subscribeActions((action) => {
      handleLightShowMidi(action);
    });
    void midiEngine.init();
    const timer = setInterval(async () => {
      if (!show?.output_enabled) return;
      try {
        status = await invoke<UniverseStatus[]>('lightshow_status');
      } catch {
        // el sondeo de estado no debe interrumpir la consola
      }
    }, 1000);
    return () => {
      clearInterval(timer);
      unsubMidiState();
      unsubMidiActions();
    };
  });
</script>

<div class="workspace lightshow-workspace">
  <nav class="sidebar ls-sidebar">
    <button class="nav-item" class:active={tab === 'pads'} onclick={() => (tab = 'pads')} title="Pads">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round">
        <rect x="3" y="5" width="7" height="6" rx="2"/><rect x="14" y="5" width="7" height="6" rx="2"/>
        <rect x="3" y="14" width="7" height="6" rx="2"/><rect x="14" y="14" width="7" height="6" rx="2"/>
      </svg>
      <span>Pads</span>
    </button>
    <button class="nav-item" class:active={tab === 'cues'} onclick={() => (tab = 'cues')} title="Cue List, Submasters y Override estilo FreeStyler X2">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
        <path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01"/>
      </svg>
      <span>Cues</span>
    </button>
    <button class="nav-item" class:active={tab === 'stage3d'} onclick={() => (tab = 'stage3d')} title="Diseñador de Escenario 3D: truss por metros, arrastrar luces y menú DMX">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
        <path d="M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3z"/><path d="M12 12l8-4.5M12 12v9M12 12L4 7.5"/>
      </svg>
      <span>Escenario 3D</span>
    </button>
    <button class="nav-item" class:active={tab === 'fixtures'} onclick={() => { tab = 'fixtures'; void refreshUsbDevices(false); }} title="Fixtures y universos Art-Net / USB DMX">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
        <path d="M12 3v5M12 16v5M5 8l4 3M19 8l-4 3M5 17l4-3M19 17l-4-3"/><circle cx="12" cy="12" r="3.5"/>
      </svg>
      <span>Fixtures</span>
    </button>
    <button class="nav-item" class:active={tab === 'catalog'} onclick={() => { tab = 'catalog'; void loadOflIndex(false); }} title="Catálogo de fixtures">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
        <path d="M4 5h16v14H4zM4 10h16M9 10v9"/>
      </svg>
      <span>Catálogo</span>
    </button>
    <button class="nav-item" class:active={tab === 'creator'} onclick={() => (tab = 'creator')} title="Creador de fixtures">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
        <path d="M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0"/><circle cx="16" cy="6" r="2"/><circle cx="10" cy="12" r="2"/><circle cx="18" cy="18" r="2"/>
      </svg>
      <span>Creador</span>
    </button>
    <div class="sidebar-spacer"></div>
    <span class="chip" class:green={show?.output_enabled && !show?.blackout} title="Salida Art-Net"><span class="dot"></span> DMX</span>
  </nav>

  <div class="main ls-main">
    {#if loading}
      <div class="empty-state" style="margin: 40px;">
        <div class="spinner"></div>
        <span>Cargando LightShow…</span>
      </div>
    {:else if error}
      <div class="empty-state" style="margin: 40px;">
        <strong>No se pudo iniciar LightShow</strong>
        <span>{error}</span>
      </div>
    {:else if show}
      <div class="ls-content">
        <div class="panel ls-topbar">
          <div class="ls-title">
            <h1>LightShow</h1>
            <p>Consola de luces en vivo · Art-Net + USB DMX (Chauvet / ENTTEC / FTDI)</p>
          </div>
          <div class="ls-top-controls">
            <label class="ls-control">
              <span>Master</span>
              <input type="range" min="0" max="1" step="0.01" bind:value={show.master} onchange={pushControls} />
              <b>{Math.round(show.master * 100)}%</b>
            </label>
            <label class="ls-control compact">
              <span>BPM</span>
              <input class="num-input" type="number" min="40" max="240" step="1" bind:value={show.bpm} onchange={pushControls} />
              <button class="mini-pill" onclick={tapLightBpm} title="Tap Sync BPM (estilo FreeStyler)">TAP</button>
            </label>
            <label class="ls-toggle-label">
              <input type="checkbox" bind:checked={show.output_enabled} onchange={pushControls} />
              Salida DMX
            </label>
            <button
              class="pill"
              class:active={midiSnap.connected}
              onclick={() => { midiModalOpen = true; void midiEngine.init(); }}
              title="Controlador MIDI (Akai APC40 / APC Mini / LPD8 / Launchpad Genérico)"
            >
              MIDI{midiSnap.connected ? ' ON' : ''}
            </button>
            <button
              class="pill"
              class:active={showStage3D}
              onclick={() => (showStage3D = !showStage3D)}
              title="Mostrar u ocultar el visualizador 3D en vivo"
            >
              {showStage3D ? '3D ON' : '3D'}
            </button>
            <button
              class="pill"
              class:output-live={frozen}
              onclick={() => { frozen = !frozen; showToast(frozen ? 'FREEZE activado (escena congelada)' : 'FREEZE desactivado'); }}
              title="Freeze (estilo FreeStyler X2): congela los cambios de escena"
            >
              {frozen ? 'FREEZE ON' : 'Freeze'}
            </button>
            <button
              class="pill"
              class:blackout={show.blackout}
              onclick={() => { if (show) { show.blackout = !show.blackout; void pushControls(); } }}
              title="Apagón general"
            >
              Negro
            </button>
          </div>
        </div>

        {#if showStage3D && (tab === 'pads' || tab === 'cues')}
          <StageVisualizer3D
            selectedIds={show.selected_fixture_ids}
            {frozen}
            blackout={show.blackout}
            onSelectFixture={toggleFixture}
            onContextMenuFixture={openFixtureContextMenu}
            {stageDesign}
            compact={tab === 'cues'}
          />
        {/if}

        {#if tab === 'pads'}
          <div class="panel ls-fixture-selector">
            <div class="ls-section-head">
              <div>
                <strong>Fixtures seleccionados y orden de secuencia</strong>
                <small>{targetIds.length} de {show.fixtures.length} fixture(s) · Usa ◀/▶ para definir el orden en el escenario y en las secuencias</small>
              </div>
              <div class="actions-row">
                <button class="pill ghost" class:active={show.selected_fixture_ids.length === 0} onclick={selectAllFixtures}>Todos</button>
                {#each groupNames as group (group)}
                  <button class="pill ghost" onclick={() => selectGroup(group)}>{group}</button>
                {/each}
              </div>
            </div>
            {#if show.fixtures.length === 0}
              <div class="ls-empty">
                Todavía no hay fixtures parcheados. Andá a
                <button class="ls-link" onclick={() => (tab = 'fixtures')}>Fixtures</button>
                o al
                <button class="ls-link" onclick={() => { tab = 'catalog'; void loadOflIndex(false); }}>Catálogo</button>
                para añadir uno.
              </div>
            {:else}
              <div class="ls-fixture-chips">
                {#each show.fixtures as fixture, fIdx (fixture.id)}
                  <div class="ls-fixture-chip-wrap">
                    <button
                      class="ls-order-btn"
                      onclick={() => moveFixture(fIdx, -1)}
                      disabled={fIdx === 0}
                      title="Mover antes en la secuencia"
                    >◀</button>
                    <button
                      class="ls-fixture-chip"
                      class:selected={isFixtureSelected(fixture.id)}
                      onclick={() => toggleFixture(fixture.id)}
                      title={`#${fIdx + 1} ${fixture.name} · ${fixture.group || 'Sin grupo'} · ${fixture.movement} / ${fixture.effect}`}
                    >
                      <span class="ls-order-num">#{fIdx + 1}</span>
                      <span class="dot"></span>
                      <span>{fixture.name}</span>
                      <small>{fixture.group || '—'}</small>
                    </button>
                    <button
                      class="ls-order-btn"
                      onclick={() => moveFixture(fIdx, 1)}
                      disabled={fIdx === show.fixtures.length - 1}
                      title="Mover después en la secuencia"
                    >▶</button>
                  </div>
                {/each}
              </div>
            {/if}
          </div>

          <div class="ls-pads-grid">
            <div class="panel ls-pad-panel">
              <div class="ls-section-head">
                <div>
                  <strong>Movimientos</strong>
                  <small>Aplican a los fixtures seleccionados</small>
                </div>
                <span class="chip purple">{baseMovement ? padLabel(baseMovement) : 'Mixto'}</span>
              </div>
              <div class="ls-pad-grid">
                {#each movementPads as pad (pad.id)}
                  <button
                    class="ls-pad movement"
                    class:custom={pad.custom}
                    class:active={baseMovement === pad.id}
                    onclick={() => void applyBasePad('movement', pad.id)}
                  >
                    <span class="ls-pad-label">{pad.label}</span>
                    <span class="ls-pad-id">{pad.custom ? 'propio' : pad.id.replace('mov.', '')}</span>
                  </button>
                {/each}
              </div>
              <div class="ls-sliders">
                <label class="ls-control">
                  <span>Tamaño</span>
                  <input type="range" min="0" max="1.5" step="0.01" bind:value={show.movement_size} onchange={pushControls} />
                  <b>{Math.round(show.movement_size * 100)}%</b>
                </label>
                <label class="ls-control">
                  <span>Velocidad</span>
                  <input type="range" min="0.2" max="3" step="0.05" bind:value={show.movement_speed} onchange={pushControls} />
                  <b>{show.movement_speed.toFixed(2)}x</b>
                </label>
              </div>
            </div>

            <div class="panel ls-pad-panel">
              <div class="ls-section-head">
                <div>
                  <strong>Efectos y colores</strong>
                  <small>
                    {show.mix_mode
                      ? 'Mezcla activa: mantené presionado un pad para superponerlo; al soltar vuelve el efecto base.'
                      : 'Clic para aplicar el efecto/color base a los fixtures seleccionados.'}
                  </small>
                </div>
                <button
                  class="ls-mix-btn"
                  class:active={show.mix_mode}
                  onclick={toggleMixMode}
                  title="Superposición temporal de efectos y colores"
                >
                  Mezclar efectos
                </button>
              </div>
              <div class="ls-pad-grid effects">
                {#each effectPads as pad (pad.id)}
                  <button
                    class="ls-pad effect"
                    class:custom={pad.custom}
                    class:color-pad={pad.group === 'color' || !!pad.color}
                    class:active={baseEffect === pad.id && !show.mix_mode}
                    class:active-base={baseEffect === pad.id && show.mix_mode}
                    class:override={show.override_effect === pad.id}
                    style={pad.color ? `--pad-color:${pad.color}` : ''}
                    onclick={() => { if (!show?.mix_mode) void applyBasePad('effect', pad.id); }}
                    onpointerdown={(event) => effectPointerDown(event, pad.id)}
                    onpointerup={() => effectPointerUp(pad.id)}
                    onpointercancel={() => effectPointerUp(pad.id)}
                    title={show.mix_mode ? 'Mantener presionado para superponer' : 'Aplicar como efecto base'}
                  >
                    {#if pad.color}
                      <span class="ls-color-dot" style={`background:${pad.color}`}></span>
                    {/if}
                    <span class="ls-pad-label">{pad.label}</span>
                    {#if !pad.color}
                      <span class="ls-pad-id">{pad.custom ? 'propio' : pad.id.replace('fx.', '')}</span>
                    {/if}
                  </button>
                {/each}
              </div>
              <div class="ls-sliders">
                <label class="ls-control">
                  <span>Velocidad efecto</span>
                  <input type="range" min="0.2" max="3" step="0.05" bind:value={show.effect_speed} onchange={pushControls} />
                  <b>{show.effect_speed.toFixed(2)}x</b>
                </label>
                <span class="ls-mix-state" class:active={show.mix_mode}>
                  {show.mix_mode ? 'MEZCLA TEMPORAL ACTIVA' : 'CAPA BASE'}
                </span>
              </div>
            </div>
          </div>
        {:else if tab === 'cues'}
          <div class="ls-cues-grid">
            <div class="panel">
              <div class="ls-section-head">
                <div>
                  <strong>Override Buttons (FreeStyler X2)</strong>
                  <small>Intervenciones instantáneas en vivo sobre los fixtures activos</small>
                </div>
                {#if overridePad}
                  <button class="pill ghost" onclick={() => void fireQuickOverride('release')}>Soltar Override</button>
                {/if}
              </div>
              <div class="ls-override-row">
                <button class="pill" onclick={() => void fireQuickOverride('home')}>Home / Centro</button>
                <button class="pill" class:active={overridePad === 'white'} onclick={() => void fireQuickOverride('white')}>Blinder Blanco</button>
                <button class="pill" class:active={overridePad === 'strobe'} onclick={() => void fireQuickOverride('strobe')}>Strobe Máximo</button>
                <button class="pill" class:active={overridePad === 'rainbow'} onclick={() => void fireQuickOverride('rainbow')}>Arcoíris Total</button>
                <button class="pill" class:active={overridePad === 'pulse'} onclick={() => void fireQuickOverride('pulse')}>Pulso Club</button>
                <button class="pill ghost" onclick={() => void fireQuickOverride('release')}>Limpiar Override</button>
              </div>
            </div>

            <div class="panel">
              <div class="ls-section-head">
                <div>
                  <strong>Cue List · Secuenciador de Escenas</strong>
                  <small>Guarda el estado completo de tus luces y reprodúcelo al ritmo del BPM</small>
                </div>
                <div class="actions-row">
                  <button class="btn-primary small" onclick={() => (cuePlaying = !cuePlaying)} disabled={cues.length === 0}>
                    {cuePlaying ? 'Pausar Cue List' : 'Reproducir Cue List'}
                  </button>
                  <button class="pill ghost" onclick={() => stepCue(-1)} disabled={cues.length === 0}>◀ Ant</button>
                  <button class="pill ghost" onclick={() => stepCue(1)} disabled={cues.length === 0}>Sig ▶</button>
                  <select class="map-select compact" bind:value={cueStepBeats} title="Duración de cada escena en beats">
                    <option value={4}>4 beats</option>
                    <option value={8}>8 beats</option>
                    <option value={16}>16 beats</option>
                    <option value={32}>32 beats</option>
                  </select>
                </div>
              </div>

              <div class="actions-row" style="margin-top:8px;">
                <input class="map-input" style="flex:1" bind:value={cueNameDraft} placeholder="Nombre de la escena (ej. Intro Azul, Drop Strobe)…" />
                <button class="btn-primary small" onclick={saveCurrentAsCue}>+ Guardar escena actual</button>
              </div>

              <div class="ls-cue-list">
                {#each cues as cue, idx (cue.id)}
                  <div class="ls-cue-row" class:active={activeCueIndex === idx}>
                    <button class="ls-cue-fire" onclick={() => void fireCue(idx)}>
                      <b>{idx + 1}. {cue.name}</b>
                      <small>{cue.fixtures.length} fixture(s) · Master {Math.round(cue.master * 100)}%</small>
                    </button>
                    <div class="ls-cue-actions">
                      <button class="mini-btn" onclick={() => moveCue(idx, -1)} disabled={idx === 0} title="Subir en la secuencia">▲</button>
                      <button class="mini-btn" onclick={() => moveCue(idx, 1)} disabled={idx === cues.length - 1} title="Bajar en la secuencia">▼</button>
                      <button class="mini-btn danger" onclick={() => deleteCue(idx)} title="Eliminar escena">×</button>
                    </div>
                  </div>
                {/each}
                {#if cues.length === 0}
                  <p class="hint" style="margin-top:8px;">Configura un movimiento y color en Pads, y pulsa «Guardar escena actual» para armar tu Cue List.</p>
                {/if}
              </div>
            </div>

            <div class="panel">
              <div class="ls-section-head">
                <div>
                  <strong>Submasters</strong>
                  <small>Faders independientes de intensidad y velocidad</small>
                </div>
              </div>
              <div class="arena-sliders">
                <div class="arena-slider-row">
                  <span>Master</span>
                  <input type="range" min="0" max="1" step="0.01" bind:value={show.master} onchange={pushControls} />
                  <b>{Math.round(show.master * 100)}%</b>
                </div>
                <div class="arena-slider-row">
                  <span>Tamaño Mov</span>
                  <input type="range" min="0" max="1" step="0.01" bind:value={show.movement_size} onchange={pushControls} />
                  <b>{Math.round(show.movement_size * 100)}%</b>
                </div>
                <div class="arena-slider-row">
                  <span>Vel. Mov</span>
                  <input type="range" min="0.1" max="4" step="0.05" bind:value={show.movement_speed} onchange={pushControls} />
                  <b>{show.movement_speed.toFixed(2)}×</b>
                </div>
                <div class="arena-slider-row">
                  <span>Vel. Efecto</span>
                  <input type="range" min="0.1" max="4" step="0.05" bind:value={show.effect_speed} onchange={pushControls} />
                  <b>{show.effect_speed.toFixed(2)}×</b>
                </div>
              </div>
            </div>
          </div>
        {:else if tab === 'stage3d'}
          <div class="ls-stage3d-layout">
            <div class="ls-stage3d-side">
              <div class="panel ls-panel">
                <div class="ls-section-head">
                  <div>
                    <strong>Truss por metros (Opcional)</strong>
                    <small>Configurá tipo, metros y altura antes de añadirlo al escenario</small>
                  </div>
                </div>
                <div class="actions-row" style="flex-wrap:wrap; margin-bottom:8px;">
                  <button class="mini-pill" onclick={() => applyStagePreset('club')}>Club 8m</button>
                  <button class="mini-pill" onclick={() => applyStagePreset('festival')}>Festival</button>
                  <button class="mini-pill" onclick={() => applyStagePreset('totem')}>Tótems Chauvet</button>
                  <button class="mini-pill" onclick={() => applyStagePreset('empty')}>Vacío</button>
                </div>
                <div class="ls-truss-form">
                  <label class="map-field">
                    <span>Tipo de estructura</span>
                    <select
                      class="map-select"
                      bind:value={trussDraft.kind}
                      onchange={() => {
                        if (trussDraft.kind === 'horizontal') {
                          trussDraft.name = `Puente ${trussDraft.lengthM}m`;
                          trussDraft.heightM = 4.2;
                        } else if (trussDraft.kind === 'vertical') {
                          trussDraft.name = `Tótem ${trussDraft.heightM}m`;
                          trussDraft.lengthM = 0.35;
                          trussDraft.heightM = 2.5;
                          trussDraft.y = 0;
                        } else if (trussDraft.kind === 'arch') {
                          trussDraft.name = `Arco ${trussDraft.lengthM}m`;
                          trussDraft.lengthM = 8;
                          trussDraft.heightM = 4.6;
                          trussDraft.y = 0;
                        } else {
                          trussDraft.name = 'Cabina DJ';
                          trussDraft.lengthM = 3.2;
                          trussDraft.heightM = 1.1;
                          trussDraft.y = 0;
                        }
                      }}
                    >
                      <option value="horizontal">Puente Truss horizontal</option>
                      <option value="vertical">Torre / Tótem vertical</option>
                      <option value="arch">Arco 3D</option>
                      <option value="booth">Cabina DJ / Tarima</option>
                    </select>
                  </label>
                  <label class="map-field">
                    <span>Nombre</span>
                    <input class="map-input" bind:value={trussDraft.name} placeholder="Puente 8m" />
                  </label>
                  <div class="ls-truss-grid-2">
                    <label class="map-field">
                      <span>{trussDraft.kind === 'vertical' ? 'Ancho (m)' : 'Largo (m)'}</span>
                      <input class="num-input" type="number" min="0.3" max="20" step="0.5" bind:value={trussDraft.lengthM} />
                    </label>
                    <label class="map-field">
                      <span>Altura (m)</span>
                      <input class="num-input" type="number" min="0.4" max="10" step="0.2" bind:value={trussDraft.heightM} />
                    </label>
                  </div>
                  <div class="ls-truss-grid-3">
                    <label class="map-field">
                      <span>X (m)</span>
                      <input class="num-input" type="number" min="-10" max="10" step="0.5" bind:value={trussDraft.x} />
                    </label>
                    <label class="map-field">
                      <span>Prof. Z (m)</span>
                      <input class="num-input" type="number" min="-8" max="6" step="0.5" bind:value={trussDraft.z} />
                    </label>
                    <label class="map-field">
                      <span>Giro Y (°)</span>
                      <input class="num-input" type="number" min="-180" max="180" step="15" bind:value={trussDraft.rotY} />
                    </label>
                  </div>
                  <div class="actions-row" style="justify-content:space-between; margin-top:4px;">
                    <label class="map-check">
                      <input type="checkbox" bind:checked={stageSnap} />
                      Imán a Truss
                    </label>
                    <button class="btn-primary small" onclick={addTrussToStage}>+ Añadir Truss</button>
                  </div>
                </div>

                {#if stageDesign.trusses.length > 0}
                  <div class="ls-truss-list">
                    {#each stageDesign.trusses as truss (truss.id)}
                      <div class="ls-truss-item">
                        <div>
                          <strong>{truss.name}</strong>
                          <small>
                            {truss.kind === 'vertical'
                              ? `H ${truss.heightM.toFixed(1)}m · X ${truss.x.toFixed(1)}m · Z ${truss.z.toFixed(1)}m`
                              : `${truss.lengthM.toFixed(1)}m · H ${truss.heightM.toFixed(1)}m · Z ${truss.z.toFixed(1)}m`}
                          </small>
                        </div>
                        <button class="mini-btn danger" onclick={() => removeTrussFromStage(truss.id)} title="Quitar estructura">×</button>
                      </div>
                    {/each}
                  </div>
                {:else}
                  <p class="hint" style="margin-top:6px;">Sin trusses añadidos (opcional). Podés colocar luces directo en el piso o en altura libre.</p>
                {/if}
              </div>

              <div class="panel ls-panel">
                <div class="ls-section-head">
                  <div>
                    <strong>Fixtures parcheados</strong>
                    <small>Arrastrá al escenario 3D · Clic derecho para Universo/DMX</small>
                  </div>
                  <button class="pill ghost" onclick={() => (tab = 'fixtures')}>+ Parchear</button>
                </div>
                {#if show.fixtures.length === 0}
                  <div class="ls-empty">
                    No hay fixtures creados todavía. Crealos en
                    <button class="ls-link" onclick={() => (tab = 'fixtures')}>Fixtures</button>
                    o en
                    <button class="ls-link" onclick={() => { tab = 'catalog'; void loadOflIndex(false); }}>Catálogo</button>.
                  </div>
                {:else}
                  <div class="ls-draggable-fixtures">
                    {#each show.fixtures as fixture, fIdx (fixture.id)}
                      {@const placed = !!stageDesign.placements[fixture.id]}
                      {@const uniIdx = show.universes.findIndex((u) => u.id === fixture.universe_id)}
                      <div
                        class="ls-drag-fixture"
                        class:placed
                        draggable="true"
                        role="button"
                        tabindex="0"
                        ondragstart={(e) => {
                          e.dataTransfer?.setData('application/x-osvj-fixture', fixture.id);
                          e.dataTransfer?.setData('text/plain', fixture.id);
                          if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
                        }}
                        oncontextmenu={(e) => {
                          e.preventDefault();
                          openFixtureContextMenu(fixture.id, e.clientX, e.clientY);
                        }}
                        onclick={() => toggleFixture(fixture.id)}
                        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') toggleFixture(fixture.id); }}
                      >
                        <div class="ls-drag-fixture-main">
                          <span class="ls-order-num">#{fIdx + 1}</span>
                          <div>
                            <strong>{fixture.name}</strong>
                            <small>U{uniIdx >= 0 ? uniIdx + 1 : 1} · DMX {fixture.address} ({channelsFor(fixture)}ch)</small>
                          </div>
                        </div>
                        <span class="chip" class:green={placed} class:purple={!placed}>
                          {placed ? 'Ubicada' : 'Auto'}
                        </span>
                      </div>
                    {/each}
                  </div>
                {/if}
              </div>
            </div>

            <div class="ls-stage3d-main">
              <StageVisualizer3D
                selectedIds={show.selected_fixture_ids}
                {frozen}
                blackout={show.blackout}
                onSelectFixture={toggleFixture}
                {stageDesign}
                designerMode={true}
                snapEnabled={stageSnap}
                onDropFixture={placeFixtureOnStage}
                onMoveFixture={placeFixtureOnStage}
                onContextMenuFixture={openFixtureContextMenu}
              />
            </div>
          </div>
        {:else if tab === 'fixtures'}
          <div class="panel ls-panel">
            <div class="ls-section-head">
              <div>
                <strong>Universos DMX (Art-Net + USB DMX)</strong>
                <small>512 canales por universo · Soporta Art-Net UDP, Chauvet USB DMX, ENTTEC DMX USB Pro y Open DMX / FTDI</small>
              </div>
              <div class="actions-row">
                <button class="pill ghost" onclick={() => void refreshUsbDevices(true)} disabled={usbScanning}>
                  {usbScanning ? 'Buscando USB…' : 'Detectar USB DMX'}
                </button>
                <button class="pill" onclick={addUniverse}>Añadir universo</button>
              </div>
            </div>
            <div class="ls-universe-list">
              {#each show.universes as universe, index (universe.id)}
                {@const isUsb = isUsbTransport(universe.transport)}
                <div class="ls-universe-card">
                  <div class="ls-universe-head">
                    <span class="chip purple">U{index + 1}</span>
                    <input
                      class="map-input"
                      value={universe.name}
                      oninput={(event) => { universe.name = event.currentTarget.value; }}
                      onchange={() => void applyConfig()}
                    />
                  </div>
                  <div class="ls-universe-fields">
                    <label class="map-field">
                      <span>Salida / Protocolo</span>
                      <select
                        class="map-select"
                        value={universe.transport ?? 'artnet'}
                        onchange={(event) => {
                          const nextTransport = event.currentTarget.value;
                          universe.transport = nextTransport;
                          if (isUsbTransport(nextTransport) && !universe.usb_port && usbDevices.length > 0) {
                            universe.usb_port = usbDevices[0].port_name;
                          }
                          void applyConfig();
                        }}
                      >
                        <option value="artnet">Art-Net (Red UDP)</option>
                        <option value="usb_chauvet">Chauvet DJ Xpress USB (Win / Mac / Linux)</option>
                        <option value="usb_enttec_pro">ENTTEC DMX USB Pro / DMXking</option>
                        <option value="usb_open_dmx">Open DMX USB / FTDI RS-485</option>
                      </select>
                    </label>
                    {#if universe.transport === 'usb_chauvet'}
                      <label class="map-field">
                        <span>Universo Xpress (0–15)</span>
                        <input
                          class="num-input"
                          type="number"
                          min="0"
                          max="15"
                          value={universe.artnet_universe}
                          onchange={(event) => {
                            universe.artnet_universe = Math.max(0, Math.min(15, Number(event.currentTarget.value) || 0));
                            void applyConfig();
                          }}
                        />
                      </label>
                      <div class="map-field">
                        <span>Driver ShowXpress</span>
                        <span class="chip" class:green={!!chauvetXpress?.available} class:yellow={!chauvetXpress?.available}>
                          {chauvetXpress?.available
                            ? chauvetXpress.interfaces || 'Driver efk_hardware listo'
                            : 'Instalá ShowXpress'}
                        </span>
                      </div>
                    {:else if isUsb}
                      <label class="map-field">
                        <span>Puerto USB / COM</span>
                        {#if usbDevices.length > 0}
                          <select
                            class="map-select"
                            value={universe.usb_port ?? ''}
                            onchange={(event) => {
                              universe.usb_port = event.currentTarget.value;
                              void applyConfig();
                            }}
                          >
                            <option value="">— Selecciona un puerto —</option>
                            {#each usbDevices as dev (dev.port_name)}
                              <option value={dev.port_name}>{dev.label}</option>
                            {/each}
                            {#if universe.usb_port && !usbDevices.some((d) => d.port_name === universe.usb_port)}
                              <option value={universe.usb_port}>{universe.usb_port} (manual)</option>
                            {/if}
                          </select>
                        {:else}
                          <input
                            class="map-input"
                            placeholder="COM3 o /dev/ttyUSB0"
                            value={universe.usb_port ?? ''}
                            oninput={(event) => { universe.usb_port = event.currentTarget.value; }}
                            onchange={() => void applyConfig()}
                          />
                        {/if}
                      </label>
                    {:else}
                      <label class="map-field">
                        <span>Universo Art-Net</span>
                        <input
                          class="num-input"
                          type="number"
                          min="0"
                          max="32767"
                          value={universe.artnet_universe}
                          onchange={(event) => {
                            universe.artnet_universe = Math.max(0, Math.min(32767, Number(event.currentTarget.value) || 0));
                            void applyConfig();
                          }}
                        />
                      </label>
                      <label class="map-field">
                        <span>Destino IP</span>
                        <input
                          class="map-input"
                          value={universe.target}
                          oninput={(event) => { universe.target = event.currentTarget.value; }}
                          onchange={() => void applyConfig()}
                        />
                      </label>
                    {/if}
                    <label class="map-check">
                      <input
                        type="checkbox"
                        checked={universe.enabled}
                        onchange={(event) => { universe.enabled = event.currentTarget.checked; void applyConfig(); }}
                      />
                      Enviar
                    </label>
                    <button
                      class="pill ghost"
                      onclick={() => removeUniverse(universe.id)}
                      disabled={show.universes.length <= 1}
                    >
                      Quitar
                    </button>
                  </div>
                  <div class="ls-universe-status">
                    <span class="chip" class:green={!!universeStatus(universe.id)?.sent && !universeStatus(universe.id)?.error}>
                      {universe.transport === 'usb_chauvet'
                        ? `Chauvet Xpress U${universe.artnet_universe}`
                        : isUsb
                          ? `USB · ${universe.usb_port || 'sin puerto'}`
                          : `Art-Net U${universe.artnet_universe}`} · {universeStatus(universe.id)?.sent ?? 0} paq.
                    </span>
                    {#if universeStatus(universe.id)?.error}
                      <span class="chip yellow" title={universeStatus(universe.id)?.error ?? ''}>{universeStatus(universe.id)?.error}</span>
                    {/if}
                  </div>
                </div>
              {/each}
            </div>
            {#if show.universes.some((u) => u.transport === 'usb_chauvet')}
              <p class="hint" style="margin-top:8px;">
                Chauvet DJ Xpress (Windows, macOS y Linux): OSVJ carga dinámicamente <code>efk_hardware.dll</code> / <code>efk_hardware.dylib</code> / <code>efk_hardware.so</code> desde tu instalación de Chauvet ShowXpress (o <code>OSVJ_SHOWXPRESS_DIR</code>) sin necesidad de tener ShowXpress abierto, para enviar DMX512 directo a Xpress 100, 512, 512S y 512 Plus.
              </p>
            {/if}
          </div>

          <div class="panel ls-panel">
            <div class="ls-section-head">
              <div>
                <strong>Parcheo de fixtures</strong>
                <small>{show.fixtures.length} fixture(s) · perfil, modo, universo y dirección DMX</small>
              </div>
              <button class="btn-primary small" onclick={() => void addFixture()}>Añadir fixture</button>
            </div>
            {#if show.fixtures.length === 0}
              <div class="ls-empty">Sin fixtures. Añadí uno y elegí perfil, modo, universo y dirección.</div>
            {:else}
              <div class="ls-fixture-table">
                <div class="ls-fixture-row ls-fixture-header">
                  <span>Nombre</span><span>Perfil</span><span>Modo</span><span>Universo</span><span>Dirección</span><span>Grupo</span><span></span>
                </div>
                {#each show.fixtures as fixture, fIdx (fixture.id)}
                  <div class="ls-fixture-row">
                    <input
                      class="map-input"
                      value={fixture.name}
                      oninput={(event) => { fixture.name = event.currentTarget.value; }}
                      onchange={() => void applyConfig()}
                    />
                    <select
                      class="map-select"
                      value={fixture.profile_id}
                      onchange={(event) => {
                        fixture.profile_id = event.currentTarget.value;
                        fixture.mode_index = 0;
                        void applyConfig();
                      }}
                    >
                      {#each profiles as profile (profile.id)}
                        <option value={profile.id}>{profile.manufacturer} · {profile.name}</option>
                      {/each}
                    </select>
                    <select
                      class="map-select"
                      value={fixture.mode_index}
                      onchange={(event) => {
                        fixture.mode_index = Number(event.currentTarget.value);
                        void applyConfig();
                      }}
                    >
                      {#each profileById(fixture.profile_id)?.modes ?? [] as mode, modeIndex (modeIndex)}
                        <option value={modeIndex}>{mode.name} ({mode.channels.length}ch)</option>
                      {/each}
                    </select>
                    <select
                      class="map-select"
                      value={fixture.universe_id}
                      onchange={(event) => {
                        fixture.universe_id = event.currentTarget.value;
                        void applyConfig();
                      }}
                    >
                      {#each show.universes as universe, index (universe.id)}
                        <option value={universe.id}>U{index + 1} · {universe.name}</option>
                      {/each}
                    </select>
                    <div class="ls-address-cell">
                      <input
                        class="num-input"
                        type="number"
                        min="1"
                        max={Math.max(1, 513 - channelsFor(fixture))}
                        value={fixture.address}
                        onchange={(event) => {
                          fixture.address = Math.max(
                            1,
                            Math.min(513 - channelsFor(fixture), Number(event.currentTarget.value) || 1),
                          );
                          void applyConfig();
                        }}
                      />
                      <small>1–{channelsFor(fixture)}</small>
                    </div>
                    <input
                      class="map-input"
                      value={fixture.group}
                      placeholder="Grupo"
                      oninput={(event) => { fixture.group = event.currentTarget.value; }}
                      onchange={() => void applyConfig()}
                    />
                    <div class="ls-row-actions">
                      <button class="mini-btn" onclick={() => moveFixture(fIdx, -1)} disabled={fIdx === 0} title="Subir en orden de secuencia">▲</button>
                      <button class="mini-btn" onclick={() => moveFixture(fIdx, 1)} disabled={fIdx === show.fixtures.length - 1} title="Bajar en orden de secuencia">▼</button>
                      <button class="mini-btn danger" onclick={() => removeFixture(fixture.id)} title="Eliminar fixture">×</button>
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        {:else if tab === 'catalog'}
          <div class="ls-catalog-grid">
            <div class="panel ls-panel">
              <div class="ls-section-head">
                <div>
                  <strong>Catálogo integrado</strong>
                  <small>Perfiles genéricos listos para parchear</small>
                </div>
              </div>
              <input class="map-input wide ls-search" placeholder="Buscar fixture integrado…" bind:value={catalogQuery} />
              <div class="ls-catalog-list">
                {#each builtinFiltered as profile (profile.id)}
                  <div class="ls-catalog-item">
                    <div>
                      <strong>{profile.name}</strong>
                      <small>{profile.manufacturer} · {profile.category} · {profile.modes[0]?.channels.length ?? 0} canales</small>
                    </div>
                    <button class="pill" onclick={() => void addFixture(profile)}>Añadir</button>
                  </div>
                {/each}
              </div>
            </div>

            <div class="panel ls-panel">
              <div class="ls-section-head">
                <div>
                  <strong>Open Fixture Library (online)</strong>
                  <small>Catálogo abierto por marca/modelo, con caché local</small>
                </div>
                <button class="pill" onclick={() => void loadOflIndex(true)} disabled={oflLoading}>
                  {oflLoading ? 'Cargando…' : 'Actualizar índice'}
                </button>
              </div>
              {#if oflError}
                <p class="hint">Sin conexión con el catálogo online ({oflError}). El catálogo integrado sigue disponible.</p>
              {/if}
              <input class="map-input wide ls-search" placeholder="Buscar marca o modelo: sharpy, beam, wash, par…" bind:value={oflQuery} />
              {#if oflLoading}
                <div class="empty-state small">
                  <div class="spinner"></div>
                  <span>Descargando índice de fixtures…</span>
                </div>
              {:else}
                <div class="ls-catalog-summary">
                  {oflLoaded ? `${oflMatchCount} resultado(s) de ${oflEntries.length} fixtures` : 'Índice online no cargado'}
                </div>
                <div class="ls-catalog-list">
                  {#each oflFiltered as entry (entry.path)}
                    <div class="ls-catalog-item">
                      <div>
                        <strong>{entry.label}</strong>
                        <small>{entry.path}</small>
                      </div>
                      <button class="pill" onclick={() => void importOfl(entry)} disabled={oflImporting !== null}>
                        {oflImporting === entry.path ? 'Importando…' : 'Importar y añadir'}
                      </button>
                    </div>
                  {/each}
                  {#if oflFiltered.length === 0 && oflEntries.length > 0}
                    <p class="hint">Sin resultados para «{oflQuery}».</p>
                  {/if}
                </div>
              {/if}
              <p class="hint">
                Perfiles de Open Fixture Library (MIT). Se importan a tu catálogo local; no se copian perfiles de software comercial.
              </p>
            </div>
          </div>
        {:else if tab === 'creator'}
          <div class="panel ls-panel ls-creator">
            <div class="ls-section-head">
              <div>
                <strong>Constructor</strong>
                <small>Creá movimientos y efectos simples o complejos y guardalos en el launchpad</small>
              </div>
              <div class="ls-subtabs">
                <button class:active={creatorKind === 'movement'} onclick={() => (creatorKind = 'movement')}>Movimiento</button>
                <button class:active={creatorKind === 'effect'} onclick={() => (creatorKind = 'effect')}>Efecto</button>
                <button class:active={creatorKind === 'fixture'} onclick={() => (creatorKind = 'fixture')}>Fixture</button>
              </div>
            </div>

            {#if creatorKind === 'movement'}
              <div class="ls-builder">
                <div class="ls-builder-card">
                  <div class="ls-section-head">
                    <div>
                      <strong>Nuevo movimiento</strong>
                      <small>Elegí una forma, su tamaño, velocidad y desfase entre fixtures</small>
                    </div>
                  </div>
                  <div class="ls-builder-fields">
                    <label class="map-field">
                      <span>Nombre</span>
                      <input class="map-input" bind:value={movementDraft.name} placeholder="Ej: Cuadrado lento" />
                    </label>
                    <label class="map-field">
                      <span>Forma</span>
                      <select class="map-select" bind:value={movementDraft.shape}>
                        {#each movementShapes as shape (shape.id)}
                          <option value={shape.id}>{shape.label}</option>
                        {/each}
                      </select>
                    </label>
                  </div>
                  <div class="ls-sliders">
                    <label class="ls-control">
                      <span>Ancho</span>
                      <input type="range" min="10" max="100" step="1" bind:value={movementDraft.width} />
                      <b>{movementDraft.width}%</b>
                    </label>
                    <label class="ls-control">
                      <span>Alto</span>
                      <input type="range" min="10" max="100" step="1" bind:value={movementDraft.height} />
                      <b>{movementDraft.height}%</b>
                    </label>
                  </div>
                  <div class="ls-sliders">
                    <label class="ls-control">
                      <span>Velocidad</span>
                      <input type="range" min="0.2" max="3" step="0.05" bind:value={movementDraft.speed} />
                      <b>{movementDraft.speed.toFixed(2)}x</b>
                    </label>
                    <label class="ls-control">
                      <span>Desfase fixtures</span>
                      <input type="range" min="0" max="100" step="1" bind:value={movementDraft.spread} />
                      <b>{movementDraft.spread}%</b>
                    </label>
                  </div>
                  <div class="ls-checks">
                    <label class="map-check"><input type="checkbox" bind:checked={movementDraft.reverse} /> Invertir sentido</label>
                    <label class="map-check"><input type="checkbox" bind:checked={movementDraft.mirror} /> Espejar fixtures alternos</label>
                  </div>
                  <div class="actions-row">
                    <button class="btn-primary small" onclick={() => void saveCustomMovement()}>Guardar en launchpad</button>
                  </div>
                </div>
                <div class="ls-builder-card">
                  <div class="ls-section-head">
                    <div>
                      <strong>Vista previa</strong>
                      <small>{movementShapes.find((shape) => shape.id === movementDraft.shape)?.label}</small>
                    </div>
                  </div>
                  <div class="ls-builder-preview">
                    <svg viewBox="0 0 200 120" preserveAspectRatio="xMidYMid meet">
                      <line x1="100" y1="8" x2="100" y2="112" stroke="rgba(255,255,255,0.1)" stroke-width="1"/>
                      <line x1="12" y1="60" x2="188" y2="60" stroke="rgba(255,255,255,0.1)" stroke-width="1"/>
                      <path d={movementPreviewPath} fill="none" stroke="#c04bff" stroke-width="2.5" stroke-linejoin="round" stroke-linecap="round" />
                      <circle cx="100" cy="60" r="2" fill="rgba(255,255,255,0.4)" />
                    </svg>
                  </div>
                  <div class="ls-custom-list">
                    {#if show.custom_movements.length === 0}
                      <p class="hint">Todavía no creaste movimientos propios. Los que guardes aparecen acá y en el launchpad de Pads.</p>
                    {:else}
                      {#each show.custom_movements as custom (custom.id)}
                        <div class="ls-custom-item">
                          <div>
                            <strong>{custom.label}</strong>
                            <small>{movementShapes.find((shape) => shape.id === custom.shape)?.label} · {Math.round(custom.width * 100)}×{Math.round(custom.height * 100)}% · {custom.speed.toFixed(2)}x</small>
                          </div>
                          <div class="actions-row">
                            <button class="pill" onclick={() => void applyCustomMovement(custom.id)}>Aplicar</button>
                            <button class="mini-btn danger" onclick={() => void removeCustomMovement(custom.id)} title="Eliminar del launchpad">×</button>
                          </div>
                        </div>
                      {/each}
                    {/if}
                  </div>
                </div>
              </div>
            {:else if creatorKind === 'effect'}
              <div class="ls-builder">
                <div class="ls-builder-card">
                  <div class="ls-section-head">
                    <div>
                      <strong>Nuevo efecto</strong>
                      <small>Combiná color, movimiento de color e intensidad; guardalo como pad</small>
                    </div>
                  </div>
                  <div class="ls-builder-fields">
                    <label class="map-field">
                      <span>Nombre</span>
                      <input class="map-input" bind:value={effectDraft.name} placeholder="Ej: Strobe rojo" />
                    </label>
                    <label class="map-field">
                      <span>Modo de color</span>
                      <select class="map-select" bind:value={effectDraft.color_mode}>
                        {#each colorModes as mode (mode.id)}
                          <option value={mode.id}>{mode.label}</option>
                        {/each}
                      </select>
                    </label>
                    <label class="map-field">
                      <span>Intensidad</span>
                      <select class="map-select" bind:value={effectDraft.dimmer_mode}>
                        {#each dimmerModes as mode (mode.id)}
                          <option value={mode.id}>{mode.label}</option>
                        {/each}
                      </select>
                    </label>
                  </div>
                  <div class="ls-color-list">
                    {#each effectDraft.colors as color, index (index)}
                      <div class="ls-color-item">
                        <input type="color" aria-label={`Color ${index + 1}`} bind:value={effectDraft.colors[index]} />
                        <span>{color}</span>
                        <button
                          class="mini-btn danger"
                          onclick={() => removeEffectColor(index)}
                          disabled={effectDraft.colors.length <= 1}
                          title="Quitar color"
                        >×</button>
                      </div>
                    {/each}
                    <button class="pill ghost" onclick={addEffectColor} disabled={effectDraft.colors.length >= 4}>+ Color</button>
                  </div>
                  <div class="ls-sliders">
                    <label class="ls-control">
                      <span>Velocidad</span>
                      <input type="range" min="0.2" max="3" step="0.05" bind:value={effectDraft.speed} />
                      <b>{effectDraft.speed.toFixed(2)}x</b>
                    </label>
                    <label class="ls-control">
                      <span>Desfase fixtures</span>
                      <input type="range" min="0" max="100" step="1" bind:value={effectDraft.spread} />
                      <b>{effectDraft.spread}%</b>
                    </label>
                  </div>
                  <div class="ls-sliders">
                    <label class="ls-control">
                      <span>Profundidad</span>
                      <input type="range" min="0" max="100" step="1" bind:value={effectDraft.depth} />
                      <b>{effectDraft.depth}%</b>
                    </label>
                  </div>
                  <div class="actions-row">
                    <button class="btn-primary small" onclick={() => void saveCustomEffect()}>Guardar en launchpad</button>
                  </div>
                </div>
                <div class="ls-builder-card">
                  <div class="ls-section-head">
                    <div>
                      <strong>Vista previa</strong>
                      <small>{colorModes.find((mode) => mode.id === effectDraft.color_mode)?.label} · {dimmerModes.find((mode) => mode.id === effectDraft.dimmer_mode)?.label}</small>
                    </div>
                  </div>
                  <div class="ls-effect-swatch" style={effectPreviewStyle}></div>
                  <div class="ls-custom-list">
                    {#if show.custom_effects.length === 0}
                      <p class="hint">Todavía no creaste efectos propios. Los que guardes aparecen acá y en el launchpad de Pads.</p>
                    {:else}
                      {#each show.custom_effects as custom (custom.id)}
                        <div class="ls-custom-item">
                          <div>
                            <strong>{custom.label}</strong>
                            <small>{colorModes.find((mode) => mode.id === custom.color_mode)?.label} · {dimmerModes.find((mode) => mode.id === custom.dimmer_mode)?.label} · {custom.speed.toFixed(2)}x</small>
                          </div>
                          <div class="actions-row">
                            <button class="pill" onclick={() => void applyCustomEffect(custom.id)}>Aplicar</button>
                            <button class="mini-btn danger" onclick={() => void removeCustomEffect(custom.id)} title="Eliminar del launchpad">×</button>
                          </div>
                        </div>
                      {/each}
                    {/if}
                  </div>
                </div>
              </div>
            {:else}
              <div class="ls-section-head">
                <div>
                  <strong>Creador de fixtures</strong>
                  <small>Definí los canales en orden DMX y guardá el perfil en tu catálogo</small>
                </div>
              </div>
              <div class="ls-creator-head">
                <label class="map-field">
                  <span>Fabricante</span>
                  <input class="map-input" bind:value={creator.manufacturer} placeholder="Genérico" />
                </label>
                <label class="map-field">
                  <span>Modelo</span>
                  <input class="map-input" bind:value={creator.name} placeholder="Mi Moving Head" />
                </label>
                <label class="map-field">
                  <span>Categoría</span>
                  <input class="map-input" bind:value={creator.category} />
                </label>
                <label class="map-field">
                  <span>Modo</span>
                  <input class="map-input" bind:value={creator.mode} />
                </label>
              </div>
              <div class="ls-creator-channels">
                {#each creator.channels as channel, index (index)}
                  <div class="ls-creator-channel">
                    <span class="ls-channel-index">{index + 1}</span>
                    <input class="map-input" bind:value={channel.name} />
                    <select class="map-select" bind:value={channel.function}>
                      {#each creatorFunctions as fn (fn.id)}
                        <option value={fn.id}>{fn.label}</option>
                      {/each}
                    </select>
                    <button
                      class="mini-btn danger"
                      onclick={() => removeCreatorChannel(index)}
                      disabled={creator.channels.length <= 1}
                    >×</button>
                  </div>
                {/each}
              </div>
              <div class="actions-row">
                <button class="pill" onclick={addCreatorChannel}>Añadir canal</button>
                <button class="btn-primary small" onclick={() => void saveCreatorProfile()}>Guardar perfil</button>
              </div>
            {/if}
          </div>
        {/if}
      </div>

      <footer class="resource-bar">
        <span class="res-status">
          <span class="dot" class:green={show.output_enabled && !show.blackout}></span>
          {show.output_enabled ? (show.blackout ? 'Salida en negro' : 'Salida DMX activa') : 'Salida DMX desactivada'}
        </span>
        <span class="res-spacer"></span>
        {#each status as st (st.id)}
          <span class="res-item" title={st.error ?? (isUsbTransport(st.transport) ? st.usb_port : st.target)}>
            {st.name}: {isUsbTransport(st.transport) ? `USB ${st.usb_port || '—'}` : `U${st.artnet_universe}`} · {st.sent} paq.
          </span>
        {/each}
        <span class="chip purple">{show.fixtures.length} fixture(s)</span>
      </footer>
    {/if}
  </div>

  {#if fixtureCtxMenu && show}
    {@const fx = ctxFixture()}
    {#if fx}
      {@const pl = ctxPlacement(fx.id)}
      <div
        class="ls-ctx-backdrop"
        role="presentation"
        onclick={closeFixtureContextMenu}
        oncontextmenu={(e) => { e.preventDefault(); closeFixtureContextMenu(); }}
      ></div>
      <div
        class="ls-ctx-menu"
        style={`left:${fixtureCtxMenu.x}px; top:${fixtureCtxMenu.y}px;`}
        role="dialog"
        aria-label={`Opciones DMX de ${fx.name}`}
      >
        <div class="ls-ctx-head">
          <div>
            <strong>{fx.name}</strong>
            <small>{profileById(fx.profile_id)?.name ?? fx.profile_id} · {channelsFor(fx)} canales</small>
          </div>
          <button class="mini-btn" onclick={closeFixtureContextMenu} title="Cerrar">×</button>
        </div>

        <div class="ls-ctx-body">
          <label class="map-field">
            <span>Universo DMX</span>
            <select
              class="map-select"
              value={fx.universe_id}
              onchange={(e) => {
                fx.universe_id = e.currentTarget.value;
                void applyConfig();
              }}
            >
              {#each show.universes as u, idx (u.id)}
                <option value={u.id}>
                  U{idx + 1} · {u.name} ({isUsbTransport(u.transport) ? `USB ${u.usb_port || 'sin puerto'}` : `Art-Net ${u.artnet_universe}`})
                </option>
              {/each}
            </select>
          </label>

          <div class="ls-ctx-addr-row">
            <label class="map-field" style="flex:1">
              <span>Dirección DMX (1–{Math.max(1, 513 - channelsFor(fx))})</span>
              <input
                class="num-input"
                type="number"
                min="1"
                max={Math.max(1, 513 - channelsFor(fx))}
                value={fx.address}
                onchange={(e) => {
                  fx.address = Math.max(
                    1,
                    Math.min(513 - channelsFor(fx), Number(e.currentTarget.value) || 1),
                  );
                  void applyConfig();
                }}
              />
            </label>
            <button class="mini-pill" onclick={() => autoAssignFreeAddress(fx)} title="Asignar primera dirección libre en este universo">
              Libre
            </button>
          </div>

          <label class="map-field">
            <span>Grupo</span>
            <input
              class="map-input"
              value={fx.group}
              placeholder="Ej. Truss, Piso, Chauvet"
              oninput={(e) => { fx.group = e.currentTarget.value; }}
              onchange={() => void applyConfig()}
            />
          </label>

          <div class="ls-ctx-checks">
            <label class="map-check">
              <input
                type="checkbox"
                checked={fx.invert_pan}
                onchange={(e) => { fx.invert_pan = e.currentTarget.checked; void applyConfig(); }}
              />
              Invertir Pan
            </label>
            <label class="map-check">
              <input
                type="checkbox"
                checked={fx.invert_tilt}
                onchange={(e) => { fx.invert_tilt = e.currentTarget.checked; void applyConfig(); }}
              />
              Invertir Tilt
            </label>
          </div>

          <div class="ls-ctx-sep"></div>

          <label class="map-field">
            <span>Montaje en escenario 3D</span>
            <select
              class="map-select"
              value={pl.mount}
              onchange={(e) => {
                const mount = e.currentTarget.value as FixtureMount;
                const y = mount === 'floor' ? 0.28 : mount === 'totem' ? 2.4 : Math.max(2.5, pl.y);
                placeFixtureOnStage(fx.id, { ...pl, mount, y });
              }}
            >
              <option value="hanging">Colgado en Truss</option>
              <option value="floor">Piso / Escenario</option>
              <option value="totem">Sobre Tótem</option>
            </select>
          </label>

          <div class="ls-truss-grid-3">
            <label class="map-field">
              <span>X (m)</span>
              <input
                class="num-input"
                type="number"
                min="-10"
                max="10"
                step="0.2"
                value={pl.x}
                onchange={(e) => placeFixtureOnStage(fx.id, { ...pl, x: clampCoord(Number(e.currentTarget.value) || 0, -10, 10) })}
              />
            </label>
            <label class="map-field">
              <span>Y (m)</span>
              <input
                class="num-input"
                type="number"
                min="0.2"
                max="10"
                step="0.2"
                value={pl.y}
                onchange={(e) => placeFixtureOnStage(fx.id, { ...pl, y: clampCoord(Number(e.currentTarget.value) || 0.28, 0.28, 10) })}
              />
            </label>
            <label class="map-field">
              <span>Z (m)</span>
              <input
                class="num-input"
                type="number"
                min="-8"
                max="6"
                step="0.2"
                value={pl.z}
                onchange={(e) => placeFixtureOnStage(fx.id, { ...pl, z: clampCoord(Number(e.currentTarget.value) || -2.2, -8, 6) })}
              />
            </label>
          </div>

          <div class="ls-ctx-actions">
            <button
              class="pill ghost"
              onclick={() => { clearFixturePlacement(fx.id); closeFixtureContextMenu(); }}
              title="Volver a posición automática en escenario"
            >
              Reset 3D
            </button>
            <button
              class="pill danger"
              onclick={() => { removeFixture(fx.id); clearFixturePlacement(fx.id); closeFixtureContextMenu(); }}
            >
              Eliminar luz
            </button>
          </div>
        </div>
      </div>
    {/if}
  {/if}

  {#if midiModalOpen}
    <MidiModal snapshot={midiSnap} onClose={() => (midiModalOpen = false)} />
  {/if}
  {#if toast}
    <div class="toast">{toast}</div>
  {/if}
</div>

<style>
  .ls-stage3d-layout {
    display: grid;
    grid-template-columns: 330px minmax(0, 1fr);
    gap: 12px;
    align-items: start;
  }
  @media (max-width: 980px) {
    .ls-stage3d-layout {
      grid-template-columns: 1fr;
    }
  }
  .ls-stage3d-side {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .ls-stage3d-main {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .ls-truss-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ls-truss-grid-2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }
  .ls-truss-grid-3 {
    display: grid;
    grid-template-columns: 1fr 1fr 1fr;
    gap: 6px;
  }
  .ls-truss-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 10px;
    max-height: 170px;
    overflow-y: auto;
  }
  .ls-truss-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 8px;
    background: rgba(15, 23, 42, 0.45);
    border: 1px solid rgba(148, 163, 184, 0.14);
  }
  .ls-truss-item strong {
    display: block;
    font-size: 12px;
  }
  .ls-truss-item small {
    font-size: 10.5px;
    color: var(--text-muted, rgba(226, 232, 240, 0.65));
  }
  .ls-draggable-fixtures {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 260px;
    overflow-y: auto;
  }
  .ls-drag-fixture {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 7px 9px;
    border-radius: 9px;
    background: rgba(15, 23, 42, 0.55);
    border: 1px solid rgba(167, 139, 250, 0.22);
    cursor: grab;
    transition: border-color 0.15s ease, background 0.15s ease;
  }
  .ls-drag-fixture:hover {
    border-color: rgba(56, 189, 248, 0.65);
    background: rgba(30, 41, 59, 0.72);
  }
  .ls-drag-fixture:active {
    cursor: grabbing;
  }
  .ls-drag-fixture-main {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .ls-drag-fixture-main strong {
    display: block;
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ls-drag-fixture-main small {
    display: block;
    font-size: 10.5px;
    color: var(--text-muted, rgba(226, 232, 240, 0.65));
  }
  .ls-ctx-backdrop {
    position: fixed;
    inset: 0;
    z-index: 940;
  }
  .ls-ctx-menu {
    position: fixed;
    z-index: 950;
    width: 300px;
    background: var(--bg-elevated, #141024);
    border: 1px solid rgba(167, 139, 250, 0.42);
    border-radius: 12px;
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.62);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    backdrop-filter: blur(18px);
  }
  .ls-ctx-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-bottom: 6px;
    border-bottom: 1px solid rgba(148, 163, 184, 0.16);
  }
  .ls-ctx-head strong {
    display: block;
    font-size: 13px;
  }
  .ls-ctx-head small {
    display: block;
    font-size: 11px;
    color: var(--text-muted, rgba(226, 232, 240, 0.65));
  }
  .ls-ctx-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ls-ctx-addr-row {
    display: flex;
    align-items: flex-end;
    gap: 6px;
  }
  .ls-ctx-checks {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .ls-ctx-sep {
    height: 1px;
    background: rgba(148, 163, 184, 0.16);
    margin: 2px 0;
  }
  .ls-ctx-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: 4px;
  }
</style>
