<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke, convertFileSrc } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow, type Window } from '@tauri-apps/api/window';
  import DxvGpuCanvas from './DxvGpuCanvas.svelte';
  import { invalidateDxvCache, probeDxv, type DxvProbeInfo } from './dxvGpu';
  import logoFull from './assets/logo-full.png';
  import logoMark from './assets/logo-mark.png';
  import LightShow from './LightShow.svelte';
  import LedWallBuilder, { type LedMappingExport } from './LedWallBuilder.svelte';
  import MappedOutputCanvas, { type LayerGroupState } from './MappedOutputCanvas.svelte';
  import LiveComposite, {
    type CompositeFx,
    type CompositeLayer,
    type CompositeTransform,
    type MasterCompositionFx,
  } from './LiveComposite.svelte';
  import { language, initLanguage, setLanguage, locale, translated } from './i18n';
  import { THEMES, loadSavedTheme, saveTheme, type ThemeId } from './themes';
  import { midiEngine, type MidiAction, type MidiEngineSnapshot } from './midi';
  import MidiModal from './MidiModal.svelte';
  import LiveInputsModal, { type LiveInputAssignment } from './LiveInputsModal.svelte';

  interface DriveDto {
    name: string;
    path: string;
  }
  interface SettingsDto {
    work_size: [number, number];
    target_fps: number;
    auto_dxv: boolean;
    dxv_height: number;
  }
  interface ClipDto {
    name: string;
    kind: string;
    path: string | null;
    subtitle: string;
    speed: number;
    loop_play: boolean;
    triggerMode?: 'normal' | 'piano';
    playMode?: 'loop' | 'once' | 'bounce';
    bpmSync?: boolean;
    inPoint?: number;
    outPoint?: number;
    cuePoints?: (number | null)[];
    seekRequest?: { frac: number; nonce: number };
    textContent?: string;
    textColor?: string;
    solidColor?: string;
  }
  interface LayerDto {
    name: string;
    opacity: number;
    visible: boolean;
    blend: string;
    crossfade: string;
    transform: CompositeTransform;
    clips: (ClipDto | null)[];
    transitionDuration?: number;
  }
  interface ProjectMediaDto {
    name: string;
    kind: string;
    path: string | null;
  }
  interface SliceDto {
    name: string;
    enabled: boolean;
    src: [number, number, number, number];
    dst: [number, number, number, number];
    opacity: number;
    softness: number;
    warp: [number, number, number, number, number, number, number, number];
    shape: 'rect' | 'ellipse';
    corner: number;
    sourceLayer?: string;
    rotation?: number;
  }
  interface OutputDto {
    name: string;
    width: number;
    height: number;
    test_pattern: boolean;
    monitor: number | null;
    slices: SliceDto[];
  }
  interface ProjectDto {
    name: string;
    bpm: number;
    crossfader: number;
    master_opacity: number;
    columns: number;
    layers: LayerDto[];
    media: ProjectMediaDto[];
    outputs: OutputDto[];
    selected_output: number;
  }
  interface UpdateInfo {
    version: string;
    tag: string;
    name: string;
    url: string;
    notes: string;
    publishedAt: string;
    downloadUrl: string | null;
    assets: { name: string; url: string; size: number }[];
  }
  interface MappingDrag {
    outputIndex: number;
    sliceIndices: number[];
    mode: 'move' | 'resize';
    startX: number;
    startY: number;
    startDsts: Record<number, [number, number, number, number]>;
    scaleX: number;
    scaleY: number;
  }
  interface MarqueeBox {
    x1: number;
    y1: number;
    x2: number;
    y2: number;
  }
  interface PreviewInfo {
    clock: string;
    screen: string;
    slice_name: string;
    slice_size: string;
  }
  interface PreviewRequest {
    output: OutputDto;
    info: PreviewInfo;
  }
  interface BootstrapDto {
    app_name: string;
    version: string;
    data_dir: string;
    ffmpeg_available: boolean;
    drives: DriveDto[];
    quick_dirs: DriveDto[];
    project: ProjectDto;
    settings: SettingsDto;
  }
  interface MediaItemDto {
    path: string;
    name: string;
    kind: string;
    is_dir: boolean;
    size: number;
  }
  interface CrumbDto {
    name: string;
    path: string;
  }
  interface ListingDto {
    dir: string;
    parent: string | null;
    crumbs: CrumbDto[];
    items: MediaItemDto[];
  }
  interface LiveClip {
    clip: ClipDto;
    column: number;
  }
  interface ResourceDto {
    cpu: number;
    ram: number;
  }
  interface ThumbResult {
    data: string;
    from_cache: boolean;
  }
  interface EngineCacheDto {
    cached: boolean;
    version: string;
  }
  interface MonitorDto {
    index: number;
    name: string;
    width: number;
    height: number;
    x: number;
    y: number;
    scale_factor: number;
    is_primary: boolean;
  }
  interface ContextMenuState {
    x: number;
    y: number;
    layer: number;
    column: number | null;
  }

  type Panel = 'convert' | 'settings' | 'mapping' | 'led' | 'fx';

  const warpCorners = [
    { label: 'Sup. izq.', offset: 0 },
    { label: 'Sup. der.', offset: 2 },
    { label: 'Inf. der.', offset: 4 },
    { label: 'Inf. izq.', offset: 6 },
  ] as const;

  const blendModes = [
    { id: 'normal', label: 'Normal' },
    { id: 'add', label: 'Sumar (Add)' },
    { id: 'screen', label: 'Trama (Screen)' },
    { id: 'multiply', label: 'Multiplicar' },
    { id: 'lighten', label: 'Aclarar' },
    { id: 'darken', label: 'Oscurecer' },
    { id: 'overlay', label: 'Superponer' },
    { id: 'difference', label: 'Diferencia' },
    { id: 'exclusion', label: 'Exclusión' },
    { id: 'hard-light', label: 'Luz dura' },
    { id: 'soft-light', label: 'Luz suave' },
  ] as const;

  function defaultFx(): CompositeFx {
    return {
      brightness: 1,
      contrast: 1,
      saturation: 1,
      hue: 0,
      blur: 0,
      invert: 0,
      grayscale: 0,
      sepia: 0,
      strobe: 0,
      border: 0,
      borderColor: '#c04bff',
      vignette: 0,
      scanlines: 0,
      glitch: 0,
      mirrorX: false,
      mirrorY: false,
      zoomPulse: 0,
    };
  }

  function hasActiveFx(layerIndex: number): boolean {
    const fx = layerFx[layerIndex];
    if (!fx) return false;
    return (
      Math.abs(fx.brightness - 1) > 0.01 ||
      Math.abs(fx.contrast - 1) > 0.01 ||
      Math.abs(fx.saturation - 1) > 0.01 ||
      Math.abs(fx.hue) > 1 ||
      fx.blur > 0.1 ||
      fx.invert > 0.01 ||
      fx.grayscale > 0.01 ||
      fx.sepia > 0.01 ||
      fx.strobe > 0.01 ||
      fx.border > 0.01 ||
      fx.vignette > 0.01 ||
      fx.scanlines > 0.01 ||
      fx.glitch > 0.01 ||
      fx.mirrorX ||
      fx.mirrorY ||
      fx.zoomPulse > 0.01
    );
  }

  function defaultTransform(): CompositeTransform {
    return { x: 0, y: 0, scale: 1, rotation: 0 };
  }

  const icons: Record<string, string> = {
    studio:
      '<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M3 9h18M8 9v11M14 9v11"/>',
    fx: '<path d="M12 3v3M12 18v3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M3 12h3M18 12h3M4.9 19.1 7 17M17 7l2.1-2.1"/><circle cx="12" cy="12" r="3.5"/>',
    led: '<rect x="3" y="4" width="7" height="7" rx="1.5"/><rect x="14" y="4" width="7" height="7" rx="1.5"/><rect x="3" y="13" width="7" height="7" rx="1.5"/><rect x="14" y="13" width="7" height="7" rx="1.5"/>',
    mapping:
      '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M7 8h5v4H7zM8 20h8M12 16v4"/>',
    convert:
      '<path d="M4 7h11l-3-3M20 17H9l3 3"/><path d="M20 7v5H4V7M4 17v-5h16v5"/>',
    settings:
      '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.9.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.9 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.9l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.9.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.9-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.9V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1Z"/>',
    search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.2-3.2"/>',
    folder: '<path d="M3 7.5A1.5 1.5 0 0 1 4.5 6h5l2 2.5h8A1.5 1.5 0 0 1 21 10v8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18z"/>',
    play: '<path d="m8 5 11 7-11 7z" fill="currentColor" stroke="none"/>',
    pause:
      '<rect x="6" y="5" width="4" height="14" rx="1" fill="currentColor" stroke="none"/><rect x="14" y="5" width="4" height="14" rx="1" fill="currentColor" stroke="none"/>',
    save: '<path d="M5 3h11l4 4v13a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1Z"/><path d="M8 3v6h7V3M8 21v-7h8v7"/>',
    up: '<path d="m18 15-6-6-6 6"/>',
    menu: '<path d="M4 7h16M4 12h16M4 17h16"/>',
    refresh:
      '<path d="M20 11a8 8 0 0 0-14.9-3M4 5v4h4M4 13a8 8 0 0 0 14.9 3M20 19v-4h-4"/>',
    stop: '<rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor" stroke="none"/>',
    launch: '<path d="M5 19 19 5M9 5h10v10"/>',
  };

  let boot = $state<BootstrapDto | null>(null);
  let project = $state<ProjectDto | null>(null);
  let settings = $state<SettingsDto>({
    work_size: [1280, 720],
    target_fps: 60,
    auto_dxv: false,
    dxv_height: 720,
  });
  let panel = $state<Panel | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let listing = $state<ListingDto | null>(null);
  let loadingDir = $state(false);
  let selectedItem = $state<MediaItemDto | null>(null);
  let query = $state('');
  let thumbs = $state<Record<string, string>>({});
  let activeCell = $state<{ layer: number; column: number } | null>({ layer: 0, column: 0 });
  let liveClips = $state<Record<number, LiveClip>>({});
  let soloLayer = $state<number | null>(null);
  let layerFx = $state<Record<number, CompositeFx>>({});
  const GROUP_COLORS = ['#2bd4ff', '#c04bff', '#ff5f8f', '#28c840', '#febc2e', '#ff7a18'];
  let layerGroups = $state<LayerGroupState[]>(loadLayerGroups());
  let showOutputsMonitor = $state<boolean>(true);
  interface LayerGroupStateLocal {
    id: string;
    name: string;
    clipsByLayer: (ClipDto | null)[][];
  }

  let activeColumn = $state<number | null>(null);
  let quantize = $state<'off' | 'beat' | 'bar' | '2bars'>('off');
  let autopilot = $state<'off' | 'forward' | 'random'>('off');
  let autopilotBeats = $state<number>(16);
  let totalBeats = 0;
  let pendingTrigger = $state<{ type: 'column'; column: number } | { type: 'cell'; layer: number; column: number } | null>(null);
  let decks = $state<LayerGroupStateLocal[]>([]);
  let activeDeckIndex = $state<number>(0);

  function snapshotCurrentDeckClips(): (ClipDto | null)[][] {
    if (!project) return [];
    return project.layers.map((l) => l.clips.map((c) => (c ? { ...c } : null)));
  }

  function ensureDecksInitialized() {
    if (!project || decks.length > 0) return;
    decks = [{ id: 'deck-1', name: 'Deck 1', clipsByLayer: snapshotCurrentDeckClips() }];
    activeDeckIndex = 0;
  }

  function switchDeck(index: number) {
    if (!project || index < 0 || index >= decks.length || index === activeDeckIndex) return;
    // Guarda los clips actuales en el deck saliente sin detener lo que está EN VIVO.
    decks[activeDeckIndex].clipsByLayer = snapshotCurrentDeckClips();
    activeDeckIndex = index;
    const incoming = decks[index].clipsByLayer;
    project.layers.forEach((layer, li) => {
      const row = incoming[li];
      layer.clips = Array.from({ length: project!.columns }, (_, ci) => (row?.[ci] ? { ...row[ci]! } : null));
    });
    showToast(`Deck activo: ${decks[index].name}`);
  }

  function addDeck() {
    if (!project) return;
    ensureDecksInitialized();
    decks[activeDeckIndex].clipsByLayer = snapshotCurrentDeckClips();
    const num = decks.length + 1;
    const emptyClips = project.layers.map(() => Array.from({ length: project!.columns }, () => null));
    decks = [...decks, { id: `deck-${Date.now().toString(36)}`, name: `Deck ${num}`, clipsByLayer: emptyClips }];
    switchDeck(decks.length - 1);
  }

  function loadLayerGroups(): LayerGroupState[] {
    try {
      const raw = localStorage.getItem('osvj.layerGroups');
      if (raw) {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) return parsed as LayerGroupState[];
      }
    } catch {
      // ignore
    }
    return [];
  }

  function persistLayerGroups() {
    try {
      localStorage.setItem('osvj.layerGroups', JSON.stringify(layerGroups));
    } catch {
      // ignore
    }
  }

  function addLayerGroup() {
    const num = layerGroups.length + 1;
    const id = `g-${Date.now().toString(36)}-${num}`;
    const color = GROUP_COLORS[(num - 1) % GROUP_COLORS.length];
    layerGroups = [
      ...layerGroups,
      {
        id,
        name: `Grupo ${num}`,
        color,
        opacity: 1,
        visible: true,
        parentGroupId: null,
        layerIndices: activeCell ? [activeCell.layer] : [0],
      },
    ];
    persistLayerGroups();
    showToast(`Grupo ${num} creado`);
  }

  function removeLayerGroup(groupId: string) {
    layerGroups = layerGroups
      .filter((g) => g.id !== groupId)
      .map((g) => (g.parentGroupId === groupId ? { ...g, parentGroupId: null } : g));
    persistLayerGroups();
  }

  function toggleLayerInGroup(groupId: string, layerIdx: number) {
    layerGroups = layerGroups.map((g) => {
      if (g.id !== groupId) return g;
      const exists = g.layerIndices.includes(layerIdx);
      const next = exists
        ? g.layerIndices.filter((i) => i !== layerIdx)
        : [...g.layerIndices, layerIdx].sort((a, b) => a - b);
      return { ...g, layerIndices: next };
    });
    persistLayerGroups();
  }

  function isDescendantGroup(candidateParentId: string, childId: string, seen = new Set<string>()): boolean {
    if (candidateParentId === childId || seen.has(candidateParentId)) return true;
    seen.add(candidateParentId);
    const parent = layerGroups.find((g) => g.id === candidateParentId);
    if (!parent || !parent.parentGroupId) return false;
    return isDescendantGroup(parent.parentGroupId, childId, seen);
  }

  function setGroupParent(groupId: string, parentId: string | null) {
    if (parentId && isDescendantGroup(parentId, groupId)) {
      showToast('No se puede crear un bucle entre grupos');
      return;
    }
    layerGroups = layerGroups.map((g) => (g.id === groupId ? { ...g, parentGroupId: parentId } : g));
    persistLayerGroups();
  }

  function ejectGroupLayers(groupId: string) {
    const collect = (id: string, acc: Set<number>, seen = new Set<string>()) => {
      if (seen.has(id)) return;
      seen.add(id);
      const g = layerGroups.find((item) => item.id === id);
      if (!g) return;
      for (const li of g.layerIndices) acc.add(li);
      for (const child of layerGroups) {
        if (child.parentGroupId === id) collect(child.id, acc, seen);
      }
    };
    const indices = new Set<number>();
    collect(groupId, indices);
    for (const li of indices) clearLayer(li);
  }

  function groupsForLayer(layerIdx: number): LayerGroupState[] {
    return layerGroups.filter((g) => g.layerIndices.includes(layerIdx));
  }

  function effectiveGroupModifier(layerIdx: number): { visible: boolean; opacity: number } {
    const direct = layerGroups.filter((g) => g.layerIndices.includes(layerIdx));
    if (direct.length === 0) return { visible: true, opacity: 1 };
    let visible = true;
    let opacity = 1;
    const visit = (g: LayerGroupState, seen = new Set<string>()) => {
      if (seen.has(g.id)) return;
      seen.add(g.id);
      if (!g.visible) visible = false;
      opacity *= g.opacity;
      if (g.parentGroupId) {
        const parent = layerGroups.find((p) => p.id === g.parentGroupId);
        if (parent) visit(parent, seen);
      }
    };
    for (const g of direct) visit(g);
    return { visible, opacity };
  }
  let playing = $state(false);
  let blackout = $state(false);
  let beatIndex = $state(0);
  let tapTimes: number[] = [];
  let outputWindowOpen = $state(false);
  let outputChannel: BroadcastChannel | null = null;
  let dragMediaItem = $state<MediaItemDto | null>(null);
  let dropTargetCell = $state<{ layer: number; column: number } | null>(null);
  let pointerDrag = $state<{ item: MediaItemDto; x: number; y: number } | null>(null);
  let pointerDragCandidate: { item: MediaItemDto; startX: number; startY: number } | null = null;
  let suppressNextCardClick = false;
  let osDragActive = $state(false);
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let inspectorTab = $state<'clip' | 'layer' | 'fx' | 'comp'>('clip');
  let libraryTab = $state<'files' | 'sources'>('files');
  let midiModalOpen = $state(false);
  let liveInputsModalOpen = $state(false);

  function createExternalInputSlot(
    layerIndex: number,
    columnIndex: number,
    kind: 'capture' | 'mobile' | 'ndi' | 'stream',
  ) {
    if (!project) return;
    const layer = project.layers[layerIndex];
    if (!layer) return;
    const labels: Record<'capture' | 'mobile' | 'ndi' | 'stream', { name: string; sub: string }> = {
      capture: { name: 'Capturadora (sin asignar)', sub: 'Slot Capturadora · Asigna en Entradas' },
      mobile: { name: 'Cámara Móvil (esperando)', sub: 'Slot Móvil · Conecta en Entradas' },
      ndi: { name: 'Entrada NDI (sin asignar)', sub: 'Slot NDI · Selecciona en Entradas' },
      stream: { name: 'Stream RTMP (sin asignar)', sub: 'Slot RTMP · Conecta en Entradas' },
    };
    const meta = labels[kind];
    layer.clips[columnIndex] = {
      name: meta.name,
      kind,
      path: null,
      subtitle: meta.sub,
      speed: 1,
      loop_play: true,
    };
    selectCell(layerIndex, columnIndex);
    showToast(`${meta.name} creado en ${layer.name} · Col ${columnIndex + 1}`);
  }

  function assignLiveInput(input: LiveInputAssignment, launchNow: boolean) {
    if (!project) return;
    // 1. Si la celda activa ya es un slot de este tipo, usarla.
    // 2. Si no, buscar una celda/slot existente de este mismo tipo (priorizando slots sin asignar).
    let target = activeCell ?? { layer: 0, column: 0 };
    const activeClip = project.layers[target.layer]?.clips?.[target.column] ?? null;
    if (!(activeClip && activeClip.kind === input.kind)) {
      let unassignedMatch: { layer: number; column: number } | null = null;
      let anyMatch: { layer: number; column: number } | null = null;
      for (let li = 0; li < project.layers.length; li += 1) {
        const clips = project.layers[li].clips;
        for (let ci = 0; ci < clips.length; ci += 1) {
          const c = clips[ci];
          if (c && c.kind === input.kind) {
            if (!c.path && !unassignedMatch) unassignedMatch = { layer: li, column: ci };
            if (!anyMatch) anyMatch = { layer: li, column: ci };
          }
        }
      }
      if (unassignedMatch) target = unassignedMatch;
      else if (anyMatch) target = anyMatch;
    }

    const layer = project.layers[target.layer];
    if (!layer) return;
    const clip: ClipDto = {
      name: input.name,
      kind: input.kind,
      path: input.path,
      subtitle: input.subtitle,
      speed: 1,
      loop_play: true,
    };
    layer.clips[target.column] = clip;
    // Si esa celda ya estaba lanzada en EN VIVO, actualiza el stream en caliente sin cortes!
    if (liveClips[target.layer]?.column === target.column) {
      liveClips = { ...liveClips, [target.layer]: { clip, column: target.column } };
    }
    selectCell(target.layer, target.column);
    if (launchNow) triggerCell(target.layer, target.column);
    else showToast(`Entrada «${input.name}» asignada a ${layer.name} · Col ${target.column + 1}`);
    liveInputsModalOpen = false;
  }
  let midiSnap = $state<MidiEngineSnapshot>(midiEngine.getSnapshot());
  let midiPulse = $state(false);
  let midiPulseTimer: ReturnType<typeof setTimeout> | undefined;

  function handleStudioMidiAction(action: MidiAction) {
    if (appMode !== 'studio' || !project) return;
    midiPulse = true;
    if (midiPulseTimer) clearTimeout(midiPulseTimer);
    midiPulseTimer = setTimeout(() => (midiPulse = false), 140);

    if (action.kind === 'triggerCell') {
      if (action.layer < project.layers.length && action.column < project.columns) {
        triggerCell(action.layer, action.column);
      }
    } else if (action.kind === 'triggerColumn') {
      if (action.column < project.columns) triggerColumn(action.column);
    } else if (action.kind === 'layerOpacity') {
      const l = project.layers[action.layer];
      if (l) l.opacity = Math.max(0, Math.min(1, action.value));
    } else if (action.kind === 'master') {
      project.master_opacity = Math.max(0, Math.min(1, action.value));
    } else if (action.kind === 'crossfader') {
      project.crossfader = Math.max(0, Math.min(1, action.value));
    } else if (action.kind === 'blackout') {
      blackout = !blackout;
    } else if (action.kind === 'stopAll') {
      stopAll();
    } else if (action.kind === 'playToggle') {
      togglePlay();
    } else if (action.kind === 'tapTempo') {
      tapTempo();
    }
  }

  $effect(() => {
    if (!project || appMode !== 'studio' || !midiSnap.connected || !midiSnap.ledFeedback) return;
    const grid: ('off' | 'filled' | 'playing' | 'selected')[][] = project.layers.map((layer, li) =>
      layer.clips.map((clip, ci) => {
        if (liveClips[li]?.column === ci && clip) return 'playing';
        if (activeCell?.layer === li && activeCell?.column === ci) return 'selected';
        return clip ? 'filled' : 'off';
      }),
    );
    midiEngine.syncMatrixLeds(grid);
  });

  function defaultMasterFx(): MasterCompositionFx {
    return {
      brightness: 1,
      contrast: 1,
      saturation: 1,
      hue: 0,
      invert: 0,
      strobe: 0,
      fftBand: 'low',
      fftScale: 0.35,
      fftBrightness: 0.25,
    };
  }
  let masterFx = $state<MasterCompositionFx>(defaultMasterFx());
  let fftEnabled = $state(false);
  let fftGain = $state(1.4);
  let fftBands = $state({ low: 0, mid: 0, high: 0 });
  let fftLevel = $derived.by(() => {
    if (!fftEnabled) return 0;
    const raw =
      masterFx.fftBand === 'low'
        ? fftBands.low
        : masterFx.fftBand === 'mid'
          ? fftBands.mid
          : masterFx.fftBand === 'high'
            ? fftBands.high
            : (fftBands.low + fftBands.mid + fftBands.high) / 3;
    return Math.min(1, raw * fftGain);
  });
  let fftAudioCtx: AudioContext | null = null;
  let fftStream: MediaStream | null = null;
  let fftRaf = 0;

  async function toggleAudioFft() {
    if (fftEnabled) {
      fftEnabled = false;
      cancelAnimationFrame(fftRaf);
      fftStream?.getTracks().forEach((t) => t.stop());
      fftStream = null;
      if (fftAudioCtx) {
        void fftAudioCtx.close().catch(() => {});
        fftAudioCtx = null;
      }
      fftBands = { low: 0, mid: 0, high: 0 };
      showToast('Audio FFT desactivado');
      return;
    }
    try {
      if (!navigator.mediaDevices?.getUserMedia) {
        throw new Error('Captura de audio no disponible en este WebView');
      }
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const ctx = new AudioContext();
      const source = ctx.createMediaStreamSource(stream);
      const analyser = ctx.createAnalyser();
      analyser.fftSize = 256;
      analyser.smoothingTimeConstant = 0.72;
      source.connect(analyser);
      fftStream = stream;
      fftAudioCtx = ctx;
      fftEnabled = true;
      const data = new Uint8Array(analyser.frequencyBinCount);
      const tick = () => {
        if (!fftEnabled) return;
        analyser.getByteFrequencyData(data);
        let low = 0;
        let mid = 0;
        let high = 0;
        for (let i = 0; i < 8; i += 1) low += data[i];
        for (let i = 8; i < 36; i += 1) mid += data[i];
        for (let i = 36; i < 96; i += 1) high += data[i];
        fftBands = {
          low: low / (8 * 255),
          mid: mid / (28 * 255),
          high: high / (60 * 255),
        };
        fftRaf = requestAnimationFrame(tick);
      };
      fftRaf = requestAnimationFrame(tick);
      showToast('Audio FFT activo (Graves / Medios / Agudos)');
    } catch (err) {
      showToast(`Audio FFT: ${String(err)}`);
    }
  }

  interface BuiltinSourceDef {
    id: string;
    name: string;
    kind: 'builtin' | 'solid' | 'text';
    subtitle: string;
    color: string;
  }
  const BUILTIN_SOURCES: BuiltinSourceDef[] = [
    { id: 'src-plasma', name: 'Plasma', kind: 'builtin', subtitle: 'Generador Shader', color: '#c04bff' },
    { id: 'src-rings', name: 'Anillos', kind: 'builtin', subtitle: 'Generador Radial', color: '#2bd4ff' },
    { id: 'src-stripes', name: 'Franjas', kind: 'builtin', subtitle: 'Barrido Geométrico', color: '#ff3ea5' },
    { id: 'src-checker', name: 'Damero', kind: 'builtin', subtitle: 'Patrón Club', color: '#8b5cf6' },
    { id: 'src-stars', name: 'Estrellas', kind: 'builtin', subtitle: 'Campo Espacial', color: '#38bdf8' },
    { id: 'src-spiral', name: 'Espiral', kind: 'builtin', subtitle: 'Túnel Hipnótico', color: '#f43f5e' },
    { id: 'src-gradient', name: 'Gradiente', kind: 'builtin', subtitle: 'Degradado Vivo', color: '#10b981' },
    { id: 'src-solid', name: 'Color Sólido', kind: 'solid', subtitle: 'Fondo / Blinder', color: '#c04bff' },
    { id: 'src-text', name: 'Texto en Vivo', kind: 'text', subtitle: 'Título / DJ / Aviso', color: '#ffffff' },
  ];

  function assignBuiltinSource(src: BuiltinSourceDef, launchNow = false) {
    if (!project) return;
    const target = activeCell ?? { layer: 0, column: 0 };
    const layer = project.layers[target.layer];
    if (!layer) return;
    const clip: ClipDto = {
      name: src.name,
      kind: src.kind,
      path: null,
      subtitle: src.subtitle,
      speed: 1,
      loop_play: true,
      triggerMode: 'normal',
      playMode: 'loop',
      bpmSync: false,
      inPoint: 0,
      outPoint: 1,
      cuePoints: [0, 0.25, 0.5, 0.75],
      textContent: src.kind === 'text' ? 'OSVJ EN VIVO' : undefined,
      textColor: src.kind === 'text' ? '#ffffff' : undefined,
      solidColor: src.kind === 'solid' ? src.color : undefined,
    };
    layer.clips[target.column] = clip;
    selectCell(target.layer, target.column);
    if (launchNow) triggerCell(target.layer, target.column);
    else showToast(`Fuente «${src.name}» asignada a ${layer.name} · Col ${target.column + 1}`);
  }

  let seekNonceCounter = 1;
  function jumpToCuePoint(clip: ClipDto, frac: number) {
    seekNonceCounter += 1;
    clip.seekRequest = { frac, nonce: seekNonceCounter };
    // Si este clip está activo en alguna capa, actualiza también liveClips para disparar el seek inmediato
    for (const [liKey, entry] of Object.entries(liveClips)) {
      if (entry && entry.clip === clip) {
        liveClips = { ...liveClips, [Number(liKey)]: { ...entry, clip } };
      }
    }
  }

  let pianoActiveCell: { layer: number; column: number } | null = null;
  function onCellPointerDown(layerIndex: number, columnIndex: number) {
    const clip = project?.layers[layerIndex]?.clips?.[columnIndex];
    if (!clip || clip.triggerMode !== 'piano') return;
    pianoActiveCell = { layer: layerIndex, column: columnIndex };
    executeCellNow(layerIndex, columnIndex);
  }
  function onCellPointerUp(layerIndex: number, columnIndex: number) {
    if (pianoActiveCell && pianoActiveCell.layer === layerIndex && pianoActiveCell.column === columnIndex) {
      pianoActiveCell = null;
      clearLayer(layerIndex);
    }
  }
  let theme = $state<ThemeId>(loadSavedTheme());
  let monitorsHeight = $state<number>(loadSavedNumber('osvj.monitorsHeight', 185, 105, 440));
  let previewWidth = $state<number>(loadSavedNumber('osvj.previewWidth', 240, 140, 520));
  let leftWidth = $state<number>(loadSavedNumber('osvj.leftWidth', 268, 180, 440));
  let rightWidth = $state<number>(loadSavedNumber('osvj.rightWidth', 292, 220, 460));
  let resizingSplit = $state<'h' | 'v' | null>(null);
  let monitors = $state<MonitorDto[]>([]);
  let selectedOutputMonitor = $state<number | null>(null);
  let outputWidthPx = $state<number>(1280);
  let outputHeightPx = $state<number>(720);
  let outputFullscreen = $state<boolean>(false);
  let outputMenuOpen = $state<boolean>(false);
  let contextMenu = $state<ContextMenuState | null>(null);
  let libraryContextMenu = $state<{ x: number; y: number; item: MediaItemDto } | null>(null);
  let editingProjectName = $state(false);
  let layoutLocked = $state<boolean>(
    typeof localStorage !== 'undefined' && localStorage.getItem('osvj.layoutLocked') === '1',
  );
  type MonitorSlot = 'live' | 'outputs' | 'preview';
  type DockSlot = 'left' | 'center' | 'right';
  function loadOrder<T extends string>(key: string, fallback: T[]): T[] {
    try {
      const raw = localStorage.getItem(key);
      if (raw) {
        const parsed = JSON.parse(raw) as T[];
        if (Array.isArray(parsed) && parsed.length === fallback.length && fallback.every((k) => parsed.includes(k))) {
          return parsed;
        }
      }
    } catch {
      // ignore
    }
    return [...fallback];
  }
  let monitorOrder = $state<MonitorSlot[]>(loadOrder<MonitorSlot>('osvj.monitorOrder', ['live', 'outputs', 'preview']));
  let dockOrder = $state<DockSlot[]>(loadOrder<DockSlot>('osvj.dockOrder', ['left', 'center', 'right']));
  let draggingMonitor = $state<MonitorSlot | null>(null);
  let draggingDock = $state<DockSlot | null>(null);

  function toggleLayoutLock() {
    layoutLocked = !layoutLocked;
    try {
      localStorage.setItem('osvj.layoutLocked', layoutLocked ? '1' : '0');
    } catch {
      // ignore
    }
    showToast(layoutLocked ? 'Diseño bloqueado (protegido para En Vivo)' : 'Diseño desbloqueado: arrastra monitores o bloques para reordenar');
  }

  function swapMonitorOrder(from: MonitorSlot, to: MonitorSlot) {
    if (layoutLocked || from === to) return;
    const next = [...monitorOrder];
    const i = next.indexOf(from);
    const j = next.indexOf(to);
    if (i >= 0 && j >= 0) {
      [next[i], next[j]] = [next[j], next[i]];
      monitorOrder = next;
      try { localStorage.setItem('osvj.monitorOrder', JSON.stringify(next)); } catch {}
    }
  }

  function swapDockOrder(from: DockSlot, to: DockSlot) {
    if (layoutLocked || from === to) return;
    const next = [...dockOrder];
    const i = next.indexOf(from);
    const j = next.indexOf(to);
    if (i >= 0 && j >= 0) {
      [next[i], next[j]] = [next[j], next[i]];
      dockOrder = next;
      try { localStorage.setItem('osvj.dockOrder', JSON.stringify(next)); } catch {}
    }
  }

  function isMovVideo(item: { name: string; kind: string }): boolean {
    return item.kind === 'video' && item.name.toLowerCase().endsWith('.mov');
  }

  function openLibraryContextMenu(event: MouseEvent, item: MediaItemDto) {
    if (item.is_dir) return;
    event.preventDefault();
    event.stopPropagation();
    contextMenu = null;
    const menuW = 230;
    const menuH = 200;
    const x = Math.min(event.clientX, window.innerWidth - menuW - 12);
    const y = Math.min(event.clientY, window.innerHeight - menuH - 12);
    libraryContextMenu = { x: Math.max(8, x), y: Math.max(8, y), item };
  }

  function convertClipPathNow(path: string) {
    convertPath = path;
    convertOutput = null;
    panel = 'convert';
  }
  let replacePrompt = $state<{
    item: MediaItemDto;
    layer: number;
    column: number;
    existingName: string;
  } | null>(null);
  let lastRightClick: { key: string; time: number } = { key: '', time: 0 };
  let menuOpen = $state(false);

  function getWindowHandle(): Window | null {
    if (appWindow) return appWindow;
    try {
      appWindow = getCurrentWindow();
      return appWindow;
    } catch {
      return null;
    }
  }

  async function windowClose(event: MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
    try {
      await invoke('window_action', { action: 'close' });
    } catch {
      try {
        await getWindowHandle()?.close();
      } catch {
        // ignore
      }
    }
  }

  async function windowMinimize(event: MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
    try {
      await invoke('window_action', { action: 'minimize' });
    } catch {
      try {
        await getWindowHandle()?.minimize();
      } catch {
        // ignore
      }
    }
  }

  async function windowToggleMaximize(event?: MouseEvent) {
    event?.preventDefault();
    event?.stopPropagation();
    try {
      await invoke('window_action', { action: 'toggle_maximize' });
    } catch {
      try {
        await getWindowHandle()?.toggleMaximize();
      } catch {
        // ignore
      }
    }
  }

  async function refreshMonitors() {
    try {
      monitors = await invoke<MonitorDto[]>('list_monitors');
    } catch {
      monitors = [];
    }
  }

  function startLeftResize(event: PointerEvent) {
    if (layoutLocked) return;
    event.preventDefault();
    resizingSplit = 'v';
    const startX = event.clientX;
    const startW = leftWidth;
    const onMove = (e: PointerEvent) => {
      leftWidth = Math.round(Math.min(440, Math.max(180, startW + (e.clientX - startX))));
    };
    const onUp = () => {
      resizingSplit = null;
      window.removeEventListener('pointermove', onMove);
      try {
        localStorage.setItem('osvj.leftWidth', String(leftWidth));
      } catch {
        // ignore
      }
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp, { once: true });
  }

  function startRightResize(event: PointerEvent) {
    if (layoutLocked) return;
    event.preventDefault();
    resizingSplit = 'v';
    const startX = event.clientX;
    const startW = rightWidth;
    const onMove = (e: PointerEvent) => {
      rightWidth = Math.round(Math.min(460, Math.max(220, startW - (e.clientX - startX))));
    };
    const onUp = () => {
      resizingSplit = null;
      window.removeEventListener('pointermove', onMove);
      try {
        localStorage.setItem('osvj.rightWidth', String(rightWidth));
      } catch {
        // ignore
      }
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp, { once: true });
  }

  function resetLayout() {
    leftWidth = 268;
    rightWidth = 292;
    monitorsHeight = 185;
    previewWidth = 240;
    monitorOrder = ['live', 'outputs', 'preview'];
    dockOrder = ['left', 'center', 'right'];
    try {
      localStorage.removeItem('osvj.leftWidth');
      localStorage.removeItem('osvj.rightWidth');
      localStorage.removeItem('osvj.monitorsHeight');
      localStorage.removeItem('osvj.previewWidth');
      localStorage.removeItem('osvj.monitorOrder');
      localStorage.removeItem('osvj.dockOrder');
    } catch {
      // ignore
    }
    showToast('Diseño de paneles restablecido');
  }

  function handleRightClickTarget(event: MouseEvent, layerIndex: number, columnIndex: number | null) {
    event.preventDefault();
    event.stopPropagation();
    libraryContextMenu = null;
    if (columnIndex !== null) {
      selectCell(layerIndex, columnIndex);
    }
    const menuW = 235;
    const menuH = 310;
    const x = Math.min(event.clientX, window.innerWidth - menuW - 12);
    const y = Math.min(event.clientY, window.innerHeight - menuH - 12);
    contextMenu = { x: Math.max(8, x), y: Math.max(8, y), layer: layerIndex, column: columnIndex };
  }

  function removeLayerAt(layerIndex: number) {
    if (!project || project.layers.length <= 1) {
      showToast('Debe quedar al menos una capa');
      return;
    }
    project.layers.splice(layerIndex, 1);
    const nextLive: Record<number, LiveClip> = {};
    for (const [k, v] of Object.entries(liveClips)) {
      const idx = Number(k);
      if (idx < layerIndex) nextLive[idx] = v;
      else if (idx > layerIndex) nextLive[idx - 1] = v;
    }
    liveClips = nextLive;
    if (soloLayer === layerIndex) soloLayer = null;
    else if (soloLayer !== null && soloLayer > layerIndex) soloLayer -= 1;
    if (activeCell) {
      activeCell = {
        layer: Math.min(activeCell.layer, project.layers.length - 1),
        column: activeCell.column,
      };
    }
    showToast(`Capa ${layerIndex + 1} eliminada`);
  }

  function applyFxPreset(layerIndex: number, preset: 'strobe' | 'glitch' | 'neon' | 'bw' | 'clear') {
    if (preset === 'clear') {
      resetLayerFx(layerIndex);
      return;
    }
    const base = defaultFx();
    if (preset === 'strobe') {
      layerFx = { ...layerFx, [layerIndex]: { ...base, strobe: 0.55, contrast: 1.35, zoomPulse: 0.35 } };
      showToast('Preset: Club Strobe');
    } else if (preset === 'glitch') {
      layerFx = { ...layerFx, [layerIndex]: { ...base, glitch: 0.75, scanlines: 0.45, contrast: 1.25 } };
      showToast('Preset: Cyber Glitch');
    } else if (preset === 'neon') {
      layerFx = {
        ...layerFx,
        [layerIndex]: { ...base, border: 0.45, borderColor: '#00f5d4', saturation: 1.65, vignette: 0.4 },
      };
      showToast('Preset: Neon Retro');
    } else if (preset === 'bw') {
      layerFx = { ...layerFx, [layerIndex]: { ...base, grayscale: 1, contrast: 1.75, vignette: 0.5 } };
      showToast('Preset: B&N Alto Contraste');
    }
  }

  function loadSavedNumber(key: string, fallback: number, min: number, max: number): number {
    try {
      const raw = localStorage.getItem(key);
      if (raw !== null) {
        const parsed = Number(raw);
        if (Number.isFinite(parsed)) return Math.min(max, Math.max(min, parsed));
      }
    } catch {
      // ignore storage errors
    }
    return fallback;
  }

  function applyTheme(id: ThemeId) {
    theme = id;
    saveTheme(id);
    const label = THEMES.find((t) => t.id === id)?.name ?? id;
    showToast(`Tema: ${label}`);
  }

  function cycleTheme() {
    const idx = THEMES.findIndex((t) => t.id === theme);
    const next = THEMES[(idx + 1) % THEMES.length];
    if (next) applyTheme(next.id);
  }

  function startHorizontalResize(event: PointerEvent) {
    if (layoutLocked) return;
    event.preventDefault();
    resizingSplit = 'h';
    const startY = event.clientY;
    const startHeight = monitorsHeight;
    const onMove = (e: PointerEvent) => {
      monitorsHeight = Math.round(Math.min(440, Math.max(105, startHeight + (e.clientY - startY))));
    };
    const onUp = () => {
      resizingSplit = null;
      window.removeEventListener('pointermove', onMove);
      try {
        localStorage.setItem('osvj.monitorsHeight', String(monitorsHeight));
      } catch {
        // ignore
      }
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp, { once: true });
  }

  function startVerticalResize(event: PointerEvent) {
    if (layoutLocked) return;
    event.preventDefault();
    resizingSplit = 'v';
    const startX = event.clientX;
    const startWidth = previewWidth;
    const onMove = (e: PointerEvent) => {
      // Arrastrar a la izquierda agranda PREVIEW; a la derecha agranda EN VIVO.
      previewWidth = Math.round(Math.min(520, Math.max(140, startWidth - (e.clientX - startX))));
    };
    const onUp = () => {
      resizingSplit = null;
      window.removeEventListener('pointermove', onMove);
      try {
        localStorage.setItem('osvj.previewWidth', String(previewWidth));
      } catch {
        // ignore
      }
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp, { once: true });
  }

  function hitTestCell(clientX: number, clientY: number): { layer: number; column: number } | null {
    const elements = document.elementsFromPoint(clientX, clientY);
    for (const el of elements) {
      const cellEl = (el as HTMLElement).closest?.('.cell[data-layer][data-col]') as HTMLElement | null;
      if (cellEl) {
        const layer = Number(cellEl.dataset.layer);
        const column = Number(cellEl.dataset.col);
        if (Number.isInteger(layer) && Number.isInteger(column)) {
          return { layer, column };
        }
      }
    }
    return null;
  }

  function startLibraryPointerDrag(event: PointerEvent, item: MediaItemDto) {
    if (event.button !== 0 || item.is_dir) return;
    pointerDragCandidate = { item, startX: event.clientX, startY: event.clientY };
    const onMove = (e: PointerEvent) => {
      if (!pointerDragCandidate) return;
      const dist = Math.hypot(e.clientX - pointerDragCandidate.startX, e.clientY - pointerDragCandidate.startY);
      if (!pointerDrag && dist < 6) return;
      pointerDrag = { item: pointerDragCandidate.item, x: e.clientX, y: e.clientY };
      dropTargetCell = hitTestCell(e.clientX, e.clientY);
    };
    const onUp = (e: PointerEvent) => {
      window.removeEventListener('pointermove', onMove);
      if (pointerDrag) {
        const hit = hitTestCell(e.clientX, e.clientY);
        if (hit) {
          assignItemToCell(pointerDrag.item, hit.layer, hit.column);
        }
        suppressNextCardClick = true;
        setTimeout(() => {
          suppressNextCardClick = false;
        }, 60);
      }
      pointerDragCandidate = null;
      pointerDrag = null;
      dropTargetCell = null;
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp, { once: true });
  }

  async function handleOsDrop(paths: string[], physX: number, physY: number) {
    osDragActive = false;
    dropTargetCell = null;
    if (!project || paths.length === 0) return;
    const dpr = window.devicePixelRatio || 1;
    const hit = hitTestCell(physX / dpr, physY / dpr) ?? hitTestCell(physX, physY) ?? activeCell ?? { layer: 0, column: 0 };
    try {
      const items = await invoke<MediaItemDto[]>('classify_dropped_files', { paths });
      if (items.length === 0) {
        showToast('Ningún archivo arrastrado es un medio compatible');
        return;
      }
      const cols = project.columns || 8;
      let placed = 0;
      for (let i = 0; i < items.length; i += 1) {
        const col = hit.column + i;
        if (col >= cols) break;
        assignItemToCell(items[i], hit.layer, col);
        placed += 1;
      }
      ensureThumbs(items);
      if (placed > 1) {
        showToast(`${placed} clips añadidos en Capa ${hit.layer + 1}`);
      }
    } catch (err) {
      showToast(`No se pudieron importar los archivos: ${String(err)}`);
    }
  }

  function addLayer() {
    if (!project) return;
    const idx = project.layers.length + 1;
    project.layers.push({
      name: `Capa ${idx}`,
      opacity: 1,
      visible: true,
      blend: 'normal',
      crossfade: 'Off',
      transform: defaultTransform(),
      clips: Array.from({ length: project.columns }, () => null),
    });
    showToast(`Capa ${idx} añadida`);
  }

  function resyncBeat() {
    beatIndex = 0;
    showToast('Compás resincronizado');
  }
  let toast = $state<string | null>(null);
  let convertPath = $state<string | null>(null);
  let convertBusy = $state(false);
  let convertOutput = $state<string | null>(null);
  let convertFrames = $state(0);
  let convertTotalFrames = $state(0);
  let convertPercent = $state(0);
  let convertFpsSpeed = $state(0);
  let convertBackend = $state('');
  let convertDone = $state(false);
  let previewSrc = $state<string | null>(null);
  let previewDxvInfo = $state<DxvProbeInfo | null>(null);
  let previewKind = $state<string>('none');
  let previewName = $state<string>('Sin selección');
  let previewSubtitle = $state<string>('Elige un medio o una celda de la matriz');
  let appWindow: Window | null = null;
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let thumbQueue: string[] = [];
  let thumbRunning = 0;
  let resource = $state<ResourceDto>({ cpu: 0, ram: 0 });
  let phase = $state<'splash' | 'ready'>('splash');
  let appMode = $state<'chooser' | 'studio' | 'lightshow'>('chooser');
  let showModeChooser = $state(false);
  let skipRequested = false;
  let preloadPercent = $state(0);
  let preloadCached = $state(0);
  let preloadNew = $state(0);
  let preloadSteps = $state([
    { key: 'engine', label: 'Preparando motor y shaders', state: 'active', detail: '' },
    { key: 'library', label: 'Leyendo biblioteca', state: 'pending', detail: '' },
    { key: 'thumbs', label: 'Generando miniaturas', state: 'pending', detail: '' },
  ]);
  let convertPrompt = $state<{ paths: string[] } | null>(null);
  let batchProgress = $state<{
    active: boolean;
    current: string;
    done: number;
    total: number;
  } | null>(null);
  let batchModalHidden = $state(false);
  let selectedSlice = $state(0);
  let selectedSlices = $state<number[]>([0]);
  let marquee = $state<MarqueeBox | null>(null);
  let showLayerOverlay = $state(false);
  let overlayLayerIndex = $state(0);
  let slicePreview = $state<string | null>(null);
  let slicePreviewBusy = $state(false);
  let slicePreviewTimer: ReturnType<typeof setTimeout> | undefined;
  let previewInFlight = false;
  let pendingPreviewRequest: PreviewRequest | null = null;
  let lastPreviewStarted = 0;
  let clockText = $state(formatClock(new Date()));
  let mapCanvasEl = $state<HTMLDivElement | null>(null);
  let mapDrag: MappingDrag | null = null;
  let updatePrompt = $state<UpdateInfo | null>(null);
  let updateAvailable = $state<UpdateInfo | null>(null);
  let updateChecking = $state(false);
  let updateError = $state<string | null>(null);

  let statusLabel = $derived(
    loading
      ? 'Cargando estudio…'
      : panel === 'settings'
        ? 'Ajustes abiertos'
        : panel === 'mapping'
          ? 'Mapeo de salida abierto'
          : panel === 'led'
            ? 'Creador de pantallas LED abierto'
            : panel === 'fx'
              ? 'Panel de efectos FX abierto'
              : panel === 'convert'
                ? 'Convertidor DXV3 abierto'
                : listing
                  ? `Listo · ${listing.dir}`
                  : 'Listo',
  );

  let activeOutput = $derived.by(() => {
    if (!project || !project.outputs || project.outputs.length === 0) return null;
    const index = Math.min(Math.max(project.selected_output ?? 0, 0), project.outputs.length - 1);
    return project.outputs[index] ?? null;
  });

  let activeSlice = $derived.by(() => {
    if (!activeOutput || activeOutput.slices.length === 0) return null;
    const index = Math.min(Math.max(selectedSlice, 0), activeOutput.slices.length - 1);
    return activeOutput.slices[index] ?? null;
  });

  async function refreshResources() {
    try {
      resource = await invoke<ResourceDto>('resource_usage');
    } catch {
      // El monitor es opcional; si falla no interrumpe la sesión.
    }
  }

  let filteredItems = $derived(
    (listing?.items ?? []).filter((item) => {
      const q = query.trim().toLowerCase();
      return !q || item.name.toLowerCase().includes(q);
    }),
  );

  let folderItems = $derived(filteredItems.filter((item) => item.is_dir));
  let movVideoItems = $derived(filteredItems.filter((item) => !item.is_dir && isMovVideo(item)));
  let mp4VideoItems = $derived(
    filteredItems.filter((item) => !item.is_dir && item.kind === 'video' && !isMovVideo(item)),
  );
  let imageItems = $derived(
    filteredItems.filter((item) => !item.is_dir && item.kind !== 'video'),
  );

  let liveLayers = $derived(
    project
      ? project.layers.map((layer, index) => ({
          layer,
          index,
          live: liveClips[index] ?? null,
        }))
      : [],
  );

  let liveTop = $derived(
    [...liveLayers]
      .reverse()
      .find(
        (entry) =>
          entry.live !== null &&
          entry.layer.visible &&
          (soloLayer === null || soloLayer === entry.index),
      ) ?? null,
  );

  let compositeLayers = $derived<CompositeLayer[]>(
    project
      ? project.layers.map((layer, index) => {
          const live = liveClips[index]?.clip ?? null;
          const grpMod = effectiveGroupModifier(index);
          return {
            index,
            name: layer.name,
            opacity: layer.opacity * grpMod.opacity,
            visible: layer.visible && grpMod.visible,
            blend: layer.blend || 'normal',
            crossfade: layer.crossfade || 'Off',
            transform: layer.transform ?? defaultTransform(),
            fx: layerFx[index] ?? defaultFx(),
            transitionDuration: layer.transitionDuration ?? 0.25,
            clip: live
              ? {
                  name: live.name,
                  kind: live.kind,
                  path: live.path,
                  speed: live.speed ?? 1,
                  loop_play: live.loop_play ?? true,
                  triggerMode: live.triggerMode ?? 'normal',
                  playMode: live.playMode ?? (live.loop_play === false ? 'once' : 'loop'),
                  bpmSync: live.bpmSync ?? false,
                  inPoint: live.inPoint ?? 0,
                  outPoint: live.outPoint ?? 1,
                  seekRequest: live.seekRequest,
                  textContent: live.textContent,
                  textColor: live.textColor,
                  solidColor: live.solidColor,
                }
              : null,
          };
        })
      : [],
  );

  let liveCount = $derived(liveLayers.filter((entry) => entry.live !== null).length);

  let activeLayer = $derived(
    activeCell && project ? (project.layers[activeCell.layer] ?? null) : null,
  );

  let activeLayerName = $derived(activeLayer?.name ?? '');

  let activeCellClip = $derived(
    activeCell && project
      ? (project.layers[activeCell.layer]?.clips?.[activeCell.column] ?? null)
      : null,
  );

  function getLayerFx(layerIndex: number): CompositeFx {
    return layerFx[layerIndex] ?? defaultFx();
  }

  function updateLayerFx(layerIndex: number, patch: Partial<CompositeFx>) {
    const current = layerFx[layerIndex] ?? defaultFx();
    layerFx = { ...layerFx, [layerIndex]: { ...current, ...patch } };
  }

  function resetLayerFx(layerIndex: number) {
    layerFx = { ...layerFx, [layerIndex]: defaultFx() };
    showToast(`FX de Capa ${layerIndex + 1} reiniciados`);
  }

  function resetLayerTransform(layerIndex: number) {
    const layer = project?.layers[layerIndex];
    if (!layer) return;
    layer.transform = defaultTransform();
    showToast(`Transformación de Capa ${layerIndex + 1} reiniciada`);
  }

  function cycleCrossfade(layerIndex: number) {
    const layer = project?.layers[layerIndex];
    if (!layer) return;
    layer.crossfade = layer.crossfade === 'Off' ? 'A' : layer.crossfade === 'A' ? 'B' : 'Off';
  }

  function toggleSolo(layerIndex: number) {
    soloLayer = soloLayer === layerIndex ? null : layerIndex;
  }

  function clearLayer(layerIndex: number) {
    if (!liveClips[layerIndex]) return;
    const next = { ...liveClips };
    delete next[layerIndex];
    liveClips = next;
    if (Object.keys(next).length === 0) {
      activeColumn = null;
      playing = false;
    }
  }

  function clearCell(layerIndex: number, columnIndex: number) {
    const layer = project?.layers[layerIndex];
    if (!layer || !layer.clips[columnIndex]) return;
    layer.clips[columnIndex] = null;
    if (liveClips[layerIndex]?.column === columnIndex) {
      clearLayer(layerIndex);
    }
    showToast(`Celda borrada · Capa ${layerIndex + 1} · Col ${columnIndex + 1}`);
  }

  function tapTempo() {
    if (!project) return;
    const now = performance.now();
    if (tapTimes.length > 0 && now - tapTimes[tapTimes.length - 1] > 2200) {
      tapTimes = [];
    }
    tapTimes.push(now);
    if (tapTimes.length > 6) tapTimes.shift();
    if (tapTimes.length >= 2) {
      let sum = 0;
      for (let i = 1; i < tapTimes.length; i += 1) {
        sum += tapTimes[i] - tapTimes[i - 1];
      }
      const avgMs = sum / (tapTimes.length - 1);
      const bpm = Math.round((60000 / avgMs) * 2) / 2;
      project.bpm = Math.min(240, Math.max(40, bpm));
    }
    beatIndex = 0;
  }

  function scaleBpm(factor: number) {
    if (!project) return;
    project.bpm = Math.min(240, Math.max(40, Math.round(project.bpm * factor * 2) / 2));
  }

  async function toggleLiveOutput(forceOpen = false) {
    try {
      broadcastOutputState();
      if (forceOpen && outputWindowOpen) {
        await invoke<boolean>('toggle_live_output', {
          monitor: selectedOutputMonitor,
          width: outputWidthPx,
          height: outputHeightPx,
          fullscreen: outputFullscreen,
        });
      }
      const opened = await invoke<boolean>('toggle_live_output', {
        monitor: selectedOutputMonitor,
        width: outputWidthPx,
        height: outputHeightPx,
        fullscreen: outputFullscreen,
      });
      outputWindowOpen = opened;
      outputMenuOpen = false;
      if (opened) {
        broadcastOutputState();
        setTimeout(() => broadcastOutputState(), 250);
        const targetLabel =
          selectedOutputMonitor !== null
            ? monitors[selectedOutputMonitor]?.name ?? `Monitor ${selectedOutputMonitor + 1}`
            : `Salida Virtual (${outputWidthPx}×${outputHeightPx})`;
        showToast(`Salida en vivo conectada: ${targetLabel}`);
      } else {
        showToast('Ventana de salida en vivo cerrada');
      }
    } catch (err) {
      showToast(`Salida en vivo: ${String(err)}`);
    }
  }

  function broadcastOutputState() {
    if (!project) return;
    const out = activeOutput;
    const payload = {
      type: 'state',
      layers: JSON.parse(JSON.stringify(compositeLayers)),
      layerGroups: JSON.parse(JSON.stringify(layerGroups)),
      masterOpacity: project.master_opacity,
      crossfader: project.crossfader,
      soloLayer,
      playing: playing && appMode === 'studio',
      blackout,
      bpm: project.bpm,
      outputConfig: out
        ? {
            name: out.name,
            width: out.width,
            height: out.height,
            test_pattern: out.test_pattern,
            slices: out.slices.map((s) => ({
              name: s.name,
              enabled: s.enabled,
              src: [...s.src],
              dst: [...s.dst],
              opacity: s.opacity,
              softness: s.softness,
              shape: s.shape,
              corner: s.corner,
              sourceLayer: s.sourceLayer ?? 'composition',
              rotation: s.rotation ?? 0,
            })),
          }
        : null,
      masterFx: { ...masterFx },
      fftLevel,
    };
    outputChannel?.postMessage(payload);
    void invoke('push_live_output_state', { payload }).catch(() => {});
  }

  function applyLedMapping(exported: LedMappingExport) {
    if (!project) return;
    const newOutput: OutputDto = {
      name: exported.name,
      width: exported.width,
      height: exported.height,
      test_pattern: exported.enableTestCard,
      monitor: selectedOutputMonitor,
      slices: exported.slices.map((s) => ({ ...s, sourceLayer: s.sourceLayer ?? 'composition' })),
    };
    project.outputs.push(newOutput);
    project.selected_output = project.outputs.length - 1;
    selectedSlice = 0;
    outputWidthPx = exported.width;
    outputHeightPx = exported.height;
    panel = 'mapping';
    broadcastOutputState();
    showToast(`Pantalla LED creada con ${exported.slices.length} corte(s) en Mapeo`);
  }

  function previewVideoSync(node: HTMLVideoElement, shouldPlay: boolean) {
    function apply(active: boolean) {
      if (active) {
        if (node.paused) void node.play().catch(() => {});
      } else if (!node.paused) {
        node.pause();
      }
    }
    apply(shouldPlay);
    return {
      update(next: boolean) {
        apply(next);
      },
      destroy() {
        node.pause();
      },
    };
  }

  function showToast(message: string) {
    toast = message;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), 2600);
  }

  function parseVersion(value: string): number[] | null {
    const match = value.trim().match(/^v?(\d+)\.(\d+)\.(\d+)(?:[-+].*)?$/i);
    return match ? [Number(match[1]), Number(match[2]), Number(match[3])] : null;
  }

  function compareVersions(a: number[], b: number[]): number {
    for (let index = 0; index < 3; index += 1) {
      const diff = (a[index] ?? 0) - (b[index] ?? 0);
      if (diff !== 0) return diff;
    }
    return 0;
  }

  function formatDate(iso: string): string {
    const date = new Date(iso);
    return Number.isNaN(date.getTime())
      ? iso
      : date.toLocaleDateString(locale(), { year: 'numeric', month: 'short', day: 'numeric' });
  }

  async function checkForUpdates(manual = false) {
    if (updateChecking) return;
    updateChecking = true;
    updateError = null;
    try {
      const response = await fetch('https://api.github.com/repos/byKarpe/OSVJ/releases?per_page=30', {
        headers: { Accept: 'application/vnd.github+json' },
      });
      if (!response.ok) {
        throw new Error(`GitHub respondió ${response.status}`);
      }
      const releases = (await response.json()) as Array<Record<string, unknown>>;
      const current = parseVersion(`v${boot?.version ?? '0.0.0'}`) ?? [0, 0, 0];
      let best: { version: number[]; info: UpdateInfo } | null = null;
      for (const release of releases) {
        if (!release || release.draft || release.prerelease) continue;
        const tag = String(release.tag_name ?? '');
        const version = parseVersion(tag);
        if (!version || compareVersions(version, current) <= 0) continue;
        if (best && compareVersions(version, best.version) <= 0) continue;
        const rawAssets = Array.isArray(release.assets)
          ? (release.assets as Array<Record<string, unknown>>)
          : [];
        const assets = rawAssets.map((asset) => ({
          name: String(asset.name ?? ''),
          url: String(asset.browser_download_url ?? ''),
          size: Number(asset.size ?? 0),
        }));
        const preferred =
          assets.find(
            (asset) => /win|windows/i.test(asset.name) && /\.(zip|exe|msi)$/i.test(asset.name),
          ) ??
          assets.find((asset) => /\.(zip|exe|msi)$/i.test(asset.name)) ??
          assets[0] ??
          null;
        best = {
          version,
          info: {
            version: version.join('.'),
            tag,
            name: String(release.name ?? tag),
            url: String(release.html_url ?? 'https://github.com/byKarpe/OSVJ/releases'),
            notes: String(release.body ?? '').trim(),
            publishedAt: String(release.published_at ?? ''),
            downloadUrl: preferred?.url ?? null,
            assets,
          },
        };
      }
      updateAvailable = best?.info ?? null;
      if (best) {
        const skipped =
          typeof localStorage !== 'undefined'
            ? localStorage.getItem('osvj.skipUpdateVersion')
            : null;
        if (manual || skipped !== best.info.version) {
          updatePrompt = best.info;
        }
        if (manual) showToast(`Nueva versión disponible: v${best.info.version}`);
      } else if (manual) {
        showToast(`Tenés la última versión (v${boot?.version ?? '—'})`);
      }
    } catch (err) {
      updateError = String(err);
      if (manual) showToast(`No se pudo comprobar actualizaciones: ${String(err)}`);
    } finally {
      updateChecking = false;
    }
  }

  async function openReleaseUrl(url: string) {
    try {
      await invoke('open_external', { url });
    } catch (err) {
      showToast(`No se pudo abrir el enlace: ${String(err)}`);
    }
  }

  async function openUpdateDownload() {
    const url =
      updateAvailable?.downloadUrl ??
      updateAvailable?.url ??
      updatePrompt?.downloadUrl ??
      updatePrompt?.url ??
      'https://github.com/byKarpe/OSVJ/releases';
    await openReleaseUrl(url);
  }

  async function openReleasePage() {
    await openReleaseUrl('https://github.com/byKarpe/OSVJ/releases');
  }

  function dismissUpdate(never = false) {
    if (never && updatePrompt && typeof localStorage !== 'undefined') {
      localStorage.setItem('osvj.skipUpdateVersion', updatePrompt.version);
    }
    updatePrompt = null;
  }

  function roundMap(value: number): number {
    return Math.round(value * 10) / 10;
  }

  function clampMap(value: number, min: number, max: number): number {
    return Math.min(Math.max(value, min), max);
  }

  function makeSlice(width: number, height: number, number: number, full = false): SliceDto {
    return {
      name: full ? `Pantalla ${number}` : `Corte ${number}`,
      enabled: true,
      src: [0, 0, 1, 1],
      dst: full ? [0, 0, width, height] : [width * 0.18, height * 0.18, width * 0.64, height * 0.64],
      opacity: 1,
      softness: 0,
      warp: [0, 0, 0, 0, 0, 0, 0, 0],
      shape: 'rect',
      corner: 0,
    };
  }

  function makeOutput(number: number, width = 1280, height = 720): OutputDto {
    return {
      name: `Salida ${number}`,
      width,
      height,
      test_pattern: false,
      monitor: null,
      slices: [makeSlice(width, height, number, true)],
    };
  }

  function selectOutput(index: number) {
    if (!project || !project.outputs[index]) return;
    project.selected_output = index;
    selectedSlice = 0;
  }

  function addOutput() {
    if (!project) return;
    const number = project.outputs.length + 1;
    const width = settings.work_size[0] || 1280;
    const height = settings.work_size[1] || 720;
    project.outputs.push(makeOutput(number, width, height));
    project.selected_output = project.outputs.length - 1;
    selectedSlice = 0;
    showToast(`Salida ${number} creada`);
  }

  function duplicateOutput() {
    if (!project || !activeOutput) return;
    const clone = JSON.parse(JSON.stringify(activeOutput)) as OutputDto;
    clone.name = `${activeOutput.name || 'Salida'} copia`;
    project.outputs.push(clone);
    project.selected_output = project.outputs.length - 1;
    selectedSlice = 0;
    showToast('Salida duplicada');
  }

  function removeOutput() {
    if (!project || project.outputs.length <= 1) return;
    const index = project.selected_output;
    project.outputs.splice(index, 1);
    project.selected_output = Math.min(index, project.outputs.length - 1);
    selectedSlice = 0;
    showToast('Salida eliminada');
  }

  function addSlice(full = false) {
    if (!activeOutput) return;
    const number = activeOutput.slices.length + 1;
    activeOutput.slices.push(
      makeSlice(Math.max(activeOutput.width, 1), Math.max(activeOutput.height, 1), number, full),
    );
    selectedSlice = activeOutput.slices.length - 1;
  }

  function duplicateSlice() {
    if (!activeOutput || !activeSlice) return;
    const copy = JSON.parse(JSON.stringify(activeSlice)) as SliceDto;
    copy.name = `${activeSlice.name || 'Corte'} copia`;
    copy.dst = [
      copy.dst[0] + 24,
      copy.dst[1] + 24,
      copy.dst[2],
      copy.dst[3],
    ];
    activeOutput.slices.push(copy);
    selectedSlice = activeOutput.slices.length - 1;
  }

  function removeSlice(index: number) {
    if (!activeOutput) return;
    activeOutput.slices.splice(index, 1);
    selectedSlice = Math.min(selectedSlice, Math.max(activeOutput.slices.length - 1, 0));
  }

  function resetWarp(slice: SliceDto) {
    slice.warp = [0, 0, 0, 0, 0, 0, 0, 0];
  }

  function fillSlice(slice: SliceDto) {
    if (!activeOutput) return;
    slice.src = [0, 0, 1, 1];
    slice.dst = [0, 0, Math.max(activeOutput.width, 1), Math.max(activeOutput.height, 1)];
  }

  function centerSlice(slice: SliceDto) {
    if (!activeOutput) return;
    slice.dst = [
      (activeOutput.width - slice.dst[2]) * 0.5,
      (activeOutput.height - slice.dst[3]) * 0.5,
      slice.dst[2],
      slice.dst[3],
    ];
  }

  function fitSlice16x9(slice: SliceDto) {
    if (!activeOutput) return;
    const canvasW = Math.max(activeOutput.width, 1);
    const canvasH = Math.max(activeOutput.height, 1);
    const targetH = Math.min((canvasW / 16) * 9, canvasH);
    const targetW = targetH * (16 / 9);
    slice.dst = [
      (canvasW - targetW) * 0.5,
      (canvasH - targetH) * 0.5,
      targetW,
      targetH,
    ];
  }

  function selectSliceIndex(index: number, event?: MouseEvent | PointerEvent) {
    if (!activeOutput) return;
    const clamped = Math.min(Math.max(index, 0), Math.max(0, activeOutput.slices.length - 1));
    if (event?.shiftKey) {
      const from = Math.min(selectedSlice, clamped);
      const to = Math.max(selectedSlice, clamped);
      const next = new Set(selectedSlices);
      for (let i = from; i <= to; i += 1) next.add(i);
      selectedSlices = [...next].sort((a, b) => a - b);
      selectedSlice = clamped;
    } else if (event?.ctrlKey || event?.metaKey) {
      if (selectedSlices.includes(clamped)) {
        const filtered = selectedSlices.filter((i) => i !== clamped);
        selectedSlices = filtered.length > 0 ? filtered : [clamped];
      } else {
        selectedSlices = [...selectedSlices, clamped].sort((a, b) => a - b);
      }
      selectedSlice = clamped;
    } else {
      selectedSlice = clamped;
      selectedSlices = [clamped];
    }
  }

  function selectAllSlices() {
    if (!activeOutput) return;
    selectedSlices = activeOutput.slices.map((_, i) => i);
    selectedSlice = 0;
  }

  function bulkSetSliceSource(sourceLayer: string) {
    if (!activeOutput) return;
    for (const idx of selectedSlices) {
      const slice = activeOutput.slices[idx];
      if (slice) slice.sourceLayer = sourceLayer;
    }
    showToast(`Fuente aplicada a ${selectedSlices.length} corte(s)`);
  }

  function bulkSetSliceEnabled(enabled: boolean) {
    if (!activeOutput) return;
    for (const idx of selectedSlices) {
      const slice = activeOutput.slices[idx];
      if (slice) slice.enabled = enabled;
    }
  }

  function rotateSliceBy(index: number, deltaDeg = 90) {
    if (!activeOutput) return;
    const slice = activeOutput.slices[index];
    if (!slice) return;
    slice.rotation = (((slice.rotation ?? 0) + deltaDeg) % 360 + 360) % 360;
  }

  function bulkRotateSlices(deltaDeg = 90) {
    if (!activeOutput) return;
    for (const idx of selectedSlices) {
      const slice = activeOutput.slices[idx];
      if (slice) {
        slice.rotation = (((slice.rotation ?? 0) + deltaDeg) % 360 + 360) % 360;
      }
    }
    showToast(`Rotados ${selectedSlices.length} corte(s) +${deltaDeg}°`);
  }

  function bulkSetSliceOpacity(opacity: number) {
    if (!activeOutput) return;
    for (const idx of selectedSlices) {
      const slice = activeOutput.slices[idx];
      if (slice) slice.opacity = opacity;
    }
  }

  function removeSelectedSlices() {
    if (!activeOutput || selectedSlices.length === 0) return;
    const toRemove = new Set(selectedSlices);
    activeOutput.slices = activeOutput.slices.filter((_, i) => !toRemove.has(i));
    selectedSlice = 0;
    selectedSlices = activeOutput.slices.length > 0 ? [0] : [];
    showToast(`${toRemove.size} corte(s) eliminados`);
  }

  function startLayerOverlayDrag(event: PointerEvent, mode: 'move' | 'resize') {
    if (!project || !mapCanvasEl) return;
    const layer = project.layers[overlayLayerIndex];
    if (!layer) return;
    event.preventDefault();
    event.stopPropagation();
    const rect = mapCanvasEl.getBoundingClientRect();
    const startX = event.clientX;
    const startY = event.clientY;
    const origX = layer.transform.x;
    const origY = layer.transform.y;
    const origScale = layer.transform.scale;

    const onMove = (e: PointerEvent) => {
      const dx = (e.clientX - startX) / Math.max(1, rect.width);
      const dy = (e.clientY - startY) / Math.max(1, rect.height);
      if (mode === 'move') {
        layer.transform.x = Math.round(Math.min(1, Math.max(-1, origX + dx * 2)) * 1000) / 1000;
        layer.transform.y = Math.round(Math.min(1, Math.max(-1, origY + dy * 2)) * 1000) / 1000;
      } else {
        const delta = Math.max(dx, dy) * 2;
        layer.transform.scale = Math.round(Math.min(4, Math.max(0.1, origScale + delta)) * 100) / 100;
      }
    };
    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp, { once: true });
  }

  function startCanvasMarquee(event: PointerEvent) {
    if (event.button !== 0 || !activeOutput || !mapCanvasEl) return;
    event.preventDefault();
    const rect = mapCanvasEl.getBoundingClientRect();
    const toPctX = (clientX: number) => Math.min(100, Math.max(0, ((clientX - rect.left) / Math.max(1, rect.width)) * 100));
    const toPctY = (clientY: number) => Math.min(100, Math.max(0, ((clientY - rect.top) / Math.max(1, rect.height)) * 100));
    const startX = toPctX(event.clientX);
    const startY = toPctY(event.clientY);
    marquee = { x1: startX, y1: startY, x2: startX, y2: startY };

    const updateSelection = (box: MarqueeBox) => {
      if (!activeOutput) return;
      const minX = Math.min(box.x1, box.x2);
      const maxX = Math.max(box.x1, box.x2);
      const minY = Math.min(box.y1, box.y2);
      const maxY = Math.max(box.y1, box.y2);
      const outW = Math.max(1, activeOutput.width);
      const outH = Math.max(1, activeOutput.height);
      const hits: number[] = [];
      activeOutput.slices.forEach((slice, idx) => {
        if (!slice.enabled) return;
        const sx1 = (slice.dst[0] / outW) * 100;
        const sy1 = (slice.dst[1] / outH) * 100;
        const sx2 = ((slice.dst[0] + slice.dst[2]) / outW) * 100;
        const sy2 = ((slice.dst[1] + slice.dst[3]) / outH) * 100;
        const intersects = sx1 <= maxX && sx2 >= minX && sy1 <= maxY && sy2 >= minY;
        if (intersects) hits.push(idx);
      });
      if (hits.length > 0) {
        selectedSlices = hits;
        selectedSlice = hits[0];
      }
    };

    const onMove = (e: PointerEvent) => {
      const box = { x1: startX, y1: startY, x2: toPctX(e.clientX), y2: toPctY(e.clientY) };
      marquee = box;
      updateSelection(box);
    };
    const onUp = () => {
      marquee = null;
      window.removeEventListener('pointermove', onMove);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp, { once: true });
  }

  function startMapDrag(event: PointerEvent, index: number, mode: 'move' | 'resize') {
    if (!project || !activeOutput || !mapCanvasEl) return;
    const slice = activeOutput.slices[index];
    if (!slice) return;
    event.preventDefault();
    event.stopPropagation();

    if (event.shiftKey || event.ctrlKey || event.metaKey) {
      selectSliceIndex(index, event);
      return;
    }

    // Si el corte ya pertenece a una selección múltiple y estamos moviendo,
    // movemos todo el grupo junto en el lienzo.
    const moveGroup = mode === 'move' && selectedSlices.length > 1 && selectedSlices.includes(index);
    const indices = moveGroup ? [...selectedSlices] : [index];
    if (!moveGroup) {
      selectedSlice = index;
      selectedSlices = [index];
    } else {
      selectedSlice = index;
    }

    const startDsts: Record<number, [number, number, number, number]> = {};
    for (const idx of indices) {
      const s = activeOutput.slices[idx];
      if (s) startDsts[idx] = [...s.dst] as [number, number, number, number];
    }

    const rect = mapCanvasEl.getBoundingClientRect();
    mapDrag = {
      outputIndex: project.selected_output,
      sliceIndices: indices,
      mode,
      startX: event.clientX,
      startY: event.clientY,
      startDsts,
      scaleX: activeOutput.width / Math.max(rect.width, 1),
      scaleY: activeOutput.height / Math.max(rect.height, 1),
    };
    window.addEventListener('pointermove', onMapPointerMove);
    window.addEventListener('pointerup', stopMapDrag, { once: true });
  }

  function onMapPointerMove(event: PointerEvent) {
    if (!mapDrag || !project) return;
    const output = project.outputs[mapDrag.outputIndex];
    if (!output) return;
    const dx = (event.clientX - mapDrag.startX) * mapDrag.scaleX;
    const dy = (event.clientY - mapDrag.startY) * mapDrag.scaleY;
    for (const idx of mapDrag.sliceIndices) {
      const slice = output.slices[idx];
      const base = mapDrag.startDsts[idx];
      if (!slice || !base) continue;
      if (mapDrag.mode === 'move') {
        slice.dst = [
          roundMap(clampMap(base[0] + dx, -8192, 8192)),
          roundMap(clampMap(base[1] + dy, -8192, 8192)),
          base[2],
          base[3],
        ];
      } else {
        slice.dst = [
          base[0],
          base[1],
          roundMap(clampMap(base[2] + dx, 8, 8192)),
          roundMap(clampMap(base[3] + dy, 8, 8192)),
        ];
      }
    }
  }

  function stopMapDrag() {
    mapDrag = null;
    window.removeEventListener('pointermove', onMapPointerMove);
    flushSlicePreview();
  }

  const PREVIEW_INTERVAL_MS = 120;

  function formatClock(date: Date): string {
    const pad = (value: number) => String(value).padStart(2, '0');
    return `${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
  }

  function queueSlicePreview(request: PreviewRequest) {
    pendingPreviewRequest = request;
    flushSlicePreview();
  }

  function flushSlicePreview() {
    if (previewInFlight || !pendingPreviewRequest) return;
    const now = performance.now();
    const wait = PREVIEW_INTERVAL_MS - (now - lastPreviewStarted);
    if (wait > 0) {
      if (!slicePreviewTimer) {
        slicePreviewTimer = setTimeout(() => {
          slicePreviewTimer = undefined;
          flushSlicePreview();
        }, wait);
      }
      return;
    }
    const request = pendingPreviewRequest;
    pendingPreviewRequest = null;
    previewInFlight = true;
    lastPreviewStarted = now;
    slicePreviewBusy = true;
    invoke<string | null>('output_preview', { output: request.output, info: request.info })
      .then((data) => {
        if (data) slicePreview = data;
      })
      .catch((err) => {
        showToast(`Vista previa: ${String(err)}`);
      })
      .finally(() => {
        previewInFlight = false;
        if (pendingPreviewRequest) {
          flushSlicePreview();
        } else {
          slicePreviewBusy = false;
        }
      });
  }

  $effect(() => {
    if (!project) return;
    // Sincroniza estado y configuración de salida/carta de ajuste hacia la ventana en vivo.
    void compositeLayers;
    void layerGroups.length;
    for (const g of layerGroups) {
      void g.visible;
      void g.opacity;
      void g.parentGroupId;
      void g.layerIndices.length;
    }
    void project.master_opacity;
    void project.crossfader;
    void project.bpm;
    void soloLayer;
    void playing;
    void blackout;
    void appMode;
    void masterFx.brightness;
    void masterFx.contrast;
    void masterFx.saturation;
    void masterFx.hue;
    void masterFx.invert;
    void masterFx.strobe;
    void masterFx.fftBand;
    void masterFx.fftScale;
    void masterFx.fftBrightness;
    if (activeOutput) {
      void activeOutput.width;
      void activeOutput.height;
      void activeOutput.test_pattern;
      void activeOutput.slices.length;
      for (const s of activeOutput.slices) {
        void s.enabled;
        void s.opacity;
        void s.shape;
        void s.corner;
        void s.sourceLayer;
        void s.dst[0];
        void s.dst[1];
        void s.dst[2];
        void s.dst[3];
        void s.src[0];
        void s.src[1];
        void s.src[2];
        void s.src[3];
        void s.rotation;
      }
    }
    broadcastOutputState();
  });

  $effect(() => {
    if (!playing || blackout || appMode !== 'studio' || !project) return;
    const bpm = Math.min(240, Math.max(40, Number(project.bpm) || 120));
    const intervalMs = Math.round(60000 / bpm);
    const beatTimer = setInterval(() => {
      beatIndex = (beatIndex + 1) % 4;
      totalBeats += 1;

      // Disparo cuantizado al beat / compás (estilo Resolume Arena)
      if (pendingTrigger) {
        const due =
          quantize === 'beat' ||
          (quantize === 'bar' && beatIndex === 0) ||
          (quantize === '2bars' && totalBeats % 8 === 0);
        if (due) {
          const req = pendingTrigger;
          pendingTrigger = null;
          if (req.type === 'column') executeColumnNow(req.column);
          else executeCellNow(req.layer, req.column);
        }
      }

      // Piloto automático sincronizado al BPM
      if (autopilot !== 'off' && totalBeats % autopilotBeats === 0 && project) {
        const nonEmptyCols: number[] = [];
        for (let c = 0; c < project.columns; c += 1) {
          if (project.layers.some((l) => l.clips[c] !== null)) nonEmptyCols.push(c);
        }
        if (nonEmptyCols.length > 0) {
          let nextCol = nonEmptyCols[0];
          if (autopilot === 'random') {
            const choices = nonEmptyCols.length > 1 ? nonEmptyCols.filter((c) => c !== activeColumn) : nonEmptyCols;
            nextCol = choices[Math.floor(Math.random() * choices.length)];
          } else if (activeColumn !== null) {
            const pos = nonEmptyCols.indexOf(activeColumn);
            nextCol = nonEmptyCols[(pos + 1) % nonEmptyCols.length];
          }
          executeColumnNow(nextCol);
        }
      }
    }, intervalMs);
    return () => clearInterval(beatTimer);
  });

  function formatSize(bytes: number): string {
    if (!bytes) return '';
    const mb = bytes / 1_048_576;
    if (mb >= 1024) return `${(mb / 1024).toFixed(2)} GB`;
    if (mb >= 1) return `${mb.toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  function kindLabel(kind: string): string {
    switch (kind) {
      case 'video':
        return 'Vídeo';
      case 'image':
        return 'Imagen';
      case 'animated':
        return 'GIF';
      case 'audio':
        return 'Audio';
      case 'builtin':
        return 'Generador';
      case 'sequence':
        return 'Secuencia';
      default:
        return kind;
    }
  }

  function canPreview(kind: string, path: string | null | undefined): boolean {
    if (!path) return false;
    const lower = path.toLowerCase();
    // Los .mov DXV del motor no los decodifica WebView2: se muestra tarjeta.
    if (lower.includes('osvj\\dxv\\') || lower.includes('osvj/dxv/')) return false;
    return ['video', 'image', 'animated'].includes(kind);
  }

  function setPreview(name: string, kind: string, path: string | null, subtitle: string) {
    previewName = name;
    previewKind = kind;
    previewSubtitle = subtitle;
    previewSrc = canPreview(kind, path) ? convertFileSrc(path as string) : null;
    previewDxvInfo = null;
    if (kind === 'video' && path) {
      const targetPath = path;
      void probeDxv(targetPath).then((info) => {
        if (previewName === name && info?.is_dxv) {
          previewDxvInfo = info;
        }
      });
    }
  }

  function ensureThumbs(items: MediaItemDto[]) {
    const wanted = items
      .filter(
        (item) =>
          !item.is_dir &&
          ['video', 'image', 'animated'].includes(item.kind) &&
          !thumbs[item.path],
      )
      .slice(0, 20);
    for (const item of wanted) {
      if (!thumbQueue.includes(item.path)) thumbQueue.push(item.path);
    }
    pumpThumbs();
  }

  async function pumpThumbs() {
    while (thumbRunning < 2 && thumbQueue.length > 0) {
      const path = thumbQueue.shift() as string;
      thumbRunning += 1;
      invoke<ThumbResult | null>('thumbnail', { path })
        .then((result) => {
          if (result) thumbs = { ...thumbs, [path]: result.data };
        })
        .catch(() => {})
        .finally(() => {
          thumbRunning -= 1;
          pumpThumbs();
        });
    }
  }

  async function openDir(path?: string | null, autoThumbs = true) {
    loadingDir = true;
    try {
      listing = await invoke<ListingDto>('list_media', { dir: path ?? null });
      selectedItem = null;
      if (autoThumbs) ensureThumbs(listing.items);
    } catch (err) {
      showToast(String(err));
    } finally {
      loadingDir = false;
    }
  }

  const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

  function setStep(index: number, state: string, detail = '') {
    preloadSteps[index].state = state;
    preloadSteps[index].detail = detail;
    preloadSteps = [...preloadSteps];
  }

  function isDxvPath(path: string | null | undefined): boolean {
    if (!path) return false;
    const lower = path.toLowerCase();
    return (
      lower.includes('osvj\\dxv\\') ||
      lower.includes('osvj/dxv/') ||
      lower.endsWith('_dxv3.mov')
    );
  }

  function pendingNonDxvPaths(): string[] {
    if (!project) return [];
    const paths = new Set<string>();
    for (const media of project.media) {
      if (media.kind === 'video' && media.path && !isDxvPath(media.path)) {
        paths.add(media.path);
      }
    }
    for (const layer of project.layers) {
      for (const clip of layer.clips) {
        if (clip && clip.kind === 'video' && clip.path && !isDxvPath(clip.path)) {
          paths.add(clip.path);
        }
      }
    }
    return [...paths];
  }

  async function finishSplash() {
    phase = 'ready';
    appMode = 'chooser';
    showModeChooser = true;
  }

  async function chooseStudioMode() {
    appMode = 'studio';
    showModeChooser = false;
    await maybeAskConvert();
  }

  function chooseLightShowMode() {
    appMode = 'lightshow';
    showModeChooser = false;
    convertPrompt = null;
  }

  async function maybeAskConvert() {
    if (typeof localStorage !== 'undefined' && localStorage.getItem('osvj.skipDxvPrompt') === '1') {
      return;
    }
    const paths = pendingNonDxvPaths();
    if (paths.length === 0) return;
    let missing = paths;
    try {
      missing = await invoke<string[]>('dxv_missing', { paths });
    } catch {
      // Si falla la comprobación de caché se muestran los candidatos.
    }
    if (missing.length > 0) {
      convertPrompt = { paths: missing };
    }
  }

  async function finishWithoutPreload() {
    if (!listing) {
      try {
        listing = await invoke<ListingDto>('list_media', { dir: null });
      } catch (err) {
        showToast(String(err));
      }
    }
    preloadPercent = 100;
    await finishSplash();
  }

  function skipPreload() {
    skipRequested = true;
    if (boot) {
      void finishWithoutPreload();
    }
  }

  async function runPreload() {
    if (skipRequested) {
      await finishWithoutPreload();
      return;
    }
    setStep(0, 'active', 'Comprobando caché…');
    let engineCached = false;
    try {
      const engine = await invoke<EngineCacheDto>('prepare_engine_cache');
      engineCached = engine.cached;
    } catch {
      // Si falla la caché de motor se sigue arrancando.
    }
    await wait(engineCached ? 160 : 420);
    if (skipRequested) {
      await finishWithoutPreload();
      return;
    }
    setStep(0, 'done', engineCached ? 'Shaders en caché' : 'Shaders compilados');
    preloadPercent = 22;
    if (skipRequested) {
      await finishWithoutPreload();
      return;
    }

    setStep(1, 'active');
    try {
      listing = await invoke<ListingDto>('list_media', { dir: null });
    } catch (err) {
      showToast(String(err));
    }
    setStep(1, 'done', listing ? `${listing.items.length} elementos` : '');
    preloadPercent = 40;
    if (skipRequested) {
      await finishWithoutPreload();
      return;
    }

    const targets = (listing?.items ?? [])
      .filter(
        (item) =>
          !item.is_dir &&
          ['video', 'image', 'animated'].includes(item.kind) &&
          !thumbs[item.path],
      )
      .slice(0, 24);
    preloadCached = 0;
    preloadNew = 0;
    setStep(2, 'active', targets.length === 0 ? 'Sin miniaturas pendientes' : `${targets.length} medios`);
    let nextIndex = 0;
    let completed = 0;
    const worker = async () => {
      while (!skipRequested) {
        const index = nextIndex;
        nextIndex += 1;
        if (index >= targets.length) {
          return;
        }
        const item = targets[index];
        setStep(2, 'active', `${Math.min(completed + 1, targets.length)} de ${targets.length} · ${item.name}`);
        try {
          const result = await invoke<ThumbResult | null>('thumbnail', { path: item.path });
          if (result) {
            thumbs = { ...thumbs, [item.path]: result.data };
            if (result.from_cache) preloadCached += 1;
            else preloadNew += 1;
          }
        } catch {
          // Una miniatura fallida no detiene la precarga.
        }
        completed += 1;
        preloadPercent = 40 + Math.round((completed / Math.max(targets.length, 1)) * 56);
        setStep(2, 'active', `${completed} de ${targets.length} · ${item.name}`);
      }
    };
    await Promise.all([worker(), worker()]);
    if (skipRequested) {
      await finishWithoutPreload();
      return;
    }
    if (targets.length === 0) {
      setStep(2, 'done', 'Todo en caché');
    } else {
      const detail =
        preloadNew > 0
          ? `${preloadCached} en caché · ${preloadNew} nuevas`
          : `${preloadCached} en caché`;
      setStep(2, 'done', detail);
    }
    preloadPercent = 100;
    await wait(240);
    await finishSplash();
  }

  function dismissConvertPrompt(never = false) {
    if (never && typeof localStorage !== 'undefined') {
      localStorage.setItem('osvj.skipDxvPrompt', '1');
    }
    convertPrompt = null;
  }

  async function convertPromptNow() {
    const paths = convertPrompt?.paths ?? [];
    convertPrompt = null;
    if (paths.length === 0) return;
    batchModalHidden = false;
    batchProgress = {
      active: true,
      current: paths[0].split(/[\\/]/).pop() ?? '',
      done: 0,
      total: paths.length,
    };
    for (let index = 0; index < paths.length; index += 1) {
      const path = paths[index];
      batchProgress.current = path.split(/[\\/]/).pop() ?? '';
      batchProgress.done = index;
      try {
        await invoke<string>('convert_video', {
          path,
          targetHeight: settings.dxv_height || 720,
        });
      } catch (err) {
        showToast(`No se pudo convertir ${batchProgress.current}: ${err}`);
      }
      batchProgress.done = index + 1;
    }
    batchProgress = null;
    batchModalHidden = false;
    showToast('Conversión a DXV3 completada');
  }

  async function pickFolder() {
    const path = await invoke<string | null>('pick_folder');
    if (path) await openDir(path);
  }

  function activateItem(item: MediaItemDto) {
    if (item.is_dir) {
      openDir(item.path);
      return;
    }
    selectedItem = item;
    setPreview(item.name, item.kind, item.path, item.path);
  }

  function selectCell(layer: number, column: number) {
    activeCell = { layer, column };
    const clip = project?.layers[layer]?.clips?.[column];
    if (clip) {
      setPreview(clip.name, clip.kind, clip.path, clip.path ?? clip.subtitle);
    } else {
      setPreview('Celda vacía', 'none', null, `Capa ${layer + 1} · Columna ${column + 1}`);
    }
  }

  function executeColumnNow(column: number) {
    if (!project) return;
    const next: Record<number, LiveClip> = { ...liveClips };
    let launched = 0;
    for (let l = 0; l < project.layers.length; l += 1) {
      const clip = project.layers[l]?.clips?.[column];
      if (clip) {
        next[l] = { clip, column };
        launched += 1;
      }
    }
    if (launched === 0) {
      showToast(`La columna ${column + 1} está vacía`);
      return;
    }
    liveClips = next;
    activeColumn = column;
    playing = true;
    blackout = false;
    const main = [...project.layers].reverse().map((layer) => layer.clips[column]).find(Boolean);
    if (main) setPreview(main.name, main.kind, main.path, main.path ?? main.subtitle);
    showToast(`Columna ${column + 1} lanzada · ${launched} clip(s)`);
  }

  function triggerColumn(column: number) {
    if (playing && quantize !== 'off') {
      pendingTrigger = { type: 'column', column };
      showToast(`Columna ${column + 1} en cola (${quantize})…`);
      return;
    }
    executeColumnNow(column);
  }

  function executeCellNow(layerIndex: number, columnIndex: number) {
    const clip = project?.layers[layerIndex]?.clips?.[columnIndex];
    if (!clip) {
      selectCell(layerIndex, columnIndex);
      return;
    }
    selectCell(layerIndex, columnIndex);
    liveClips = { ...liveClips, [layerIndex]: { clip, column: columnIndex } };
    activeColumn = columnIndex;
    playing = true;
    blackout = false;
    showToast(`Capa ${layerIndex + 1} · «${clip.name}» lanzado`);
  }

  function triggerCell(layerIndex: number, columnIndex: number) {
    const clip = project?.layers[layerIndex]?.clips?.[columnIndex];
    if (!clip) {
      selectCell(layerIndex, columnIndex);
      return;
    }
    if (playing && quantize !== 'off') {
      pendingTrigger = { type: 'cell', layer: layerIndex, column: columnIndex };
      showToast(`«${clip.name}» en cola (${quantize})…`);
      return;
    }
    executeCellNow(layerIndex, columnIndex);
  }

  function stopAll() {
    liveClips = {};
    activeColumn = null;
    soloLayer = null;
    playing = false;
    showToast('Todas las capas detenidas (X)');
  }

  function togglePlay() {
    if (!playing && liveLayers.every((entry) => entry.live === null)) {
      showToast('Lanza una columna o un clip para empezar');
      return;
    }
    playing = !playing;
    showToast(playing ? 'Reloj en marcha' : 'Reloj en pausa');
  }

  function assignItemToCell(
    item: MediaItemDto,
    layerIndex: number,
    columnIndex: number,
    confirmIfOccupied = true,
  ) {
    if (!project || item.is_dir) return;
    const layer = project.layers[layerIndex];
    if (!layer) return;
    const existing = layer.clips[columnIndex];
    if (confirmIfOccupied && existing && existing.path !== item.path) {
      replacePrompt = {
        item,
        layer: layerIndex,
        column: columnIndex,
        existingName: existing.name,
      };
      return;
    }
    const clip: ClipDto = {
      name: item.name,
      kind: item.kind,
      path: item.path,
      subtitle: kindLabel(item.kind),
      speed: 1,
      loop_play: true,
    };
    layer.clips[columnIndex] = clip;
    if (!project.media.some((m) => m.path === item.path)) {
      project.media.push({ name: item.name, kind: item.kind, path: item.path });
    }
    activeCell = { layer: layerIndex, column: columnIndex };
    setPreview(clip.name, clip.kind, clip.path, clip.path ?? clip.subtitle);
    showToast(`«${item.name}» en ${layer.name} · Columna ${columnIndex + 1}`);
  }

  function confirmReplaceClip() {
    if (!replacePrompt) return;
    const req = replacePrompt;
    replacePrompt = null;
    assignItemToCell(req.item, req.layer, req.column, false);
  }

  function assignSelectedToCell() {
    if (!selectedItem || selectedItem.is_dir) return;
    const target = activeCell ?? { layer: 0, column: 0 };
    assignItemToCell(selectedItem, target.layer, target.column);
  }

  async function persistProject() {
    if (!project) return;
    try {
      await invoke('save_project', {
        project: {
          name: project.name,
          bpm: project.bpm,
          crossfader: project.crossfader,
          master_opacity: project.master_opacity,
          layers: project.layers.map((layer) => ({
            name: layer.name,
            opacity: layer.opacity,
            visible: layer.visible,
            blend: layer.blend || 'normal',
            crossfade: layer.crossfade || 'Off',
            transform: layer.transform ?? defaultTransform(),
            clips: layer.clips.map((clip) =>
              clip
                ? {
                    name: clip.name,
                    kind: clip.kind,
                    path: clip.path,
                    speed: clip.speed ?? 1,
                    loop_play: clip.loop_play ?? true,
                  }
                : null,
            ),
          })),
          outputs: project.outputs.map((output) => ({
            name: output.name,
            width: output.width,
            height: output.height,
            test_pattern: output.test_pattern,
            monitor: output.monitor,
            slices: output.slices.map((slice) => ({
              name: slice.name,
              enabled: slice.enabled,
              src: [...slice.src],
              dst: [...slice.dst],
              opacity: slice.opacity,
              softness: slice.softness,
              warp: [...slice.warp],
              shape: slice.shape,
              corner: slice.corner,
            })),
          })),
          selected_output: project.selected_output,
        },
      });
      showToast('Proyecto guardado');
    } catch (err) {
      showToast(`No se pudo guardar: ${err}`);
    }
  }

  async function persistSettings() {
    try {
      await invoke('save_settings', {
        settings: {
          work_size: settings.work_size,
          target_fps: settings.target_fps,
          auto_dxv: settings.auto_dxv,
          dxv_height: settings.dxv_height,
        },
      });
      showToast('Ajustes guardados');
    } catch (err) {
      showToast(`No se pudieron guardar los ajustes: ${err}`);
    }
  }

  async function chooseVideo() {
    const path = await invoke<string | null>('pick_video');
    if (path) {
      convertPath = path;
      convertOutput = null;
      panel = 'convert';
    }
  }

  async function runConvert() {
    if (!convertPath) return;
    convertBusy = true;
    try {
      const result = await invoke<string>('convert_video', {
        path: convertPath,
        targetHeight: settings.dxv_height || 720,
      });
      convertOutput = result;
      showToast('Conversión DXV3 completada');
    } catch (err) {
      showToast(`Error al convertir: ${err}`);
    } finally {
      convertBusy = false;
    }
  }

  function primaryAction() {
    if (panel === 'settings') {
      persistSettings();
    } else if (panel === 'convert') {
      chooseVideo();
    } else {
      persistProject();
    }
  }

  function onSearchKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && listing && query.trim()) {
      showToast(`${filteredItems.length} resultado(s) para «${query.trim()}»`);
    }
  }

  onMount(() => {
    initLanguage();
    refreshResources();
    if (typeof BroadcastChannel !== 'undefined') {
      outputChannel = new BroadcastChannel('osvj-live-output');
      outputChannel.onmessage = (event: MessageEvent<{ type?: string }>) => {
        if (event.data?.type === 'request-state') {
          broadcastOutputState();
        }
      };
    }
    const timer = setInterval(() => {
      refreshResources();
      // Solo actualiza el reloj si el panel de mapeo está abierto con carta de ajuste.
      if (panel === 'mapping' && activeOutput?.test_pattern) {
        clockText = formatClock(new Date());
      }
    }, 1500);

    const onGlobalKeydown = (event: KeyboardEvent) => {
      if (phase !== 'ready' || appMode !== 'studio') return;
      const target = event.target as HTMLElement | null;
      const isEditing =
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable);

      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        searchInputEl?.focus();
        searchInputEl?.select();
        return;
      }
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') {
        event.preventDefault();
        void persistProject();
        return;
      }
      if (event.key === 'Escape') {
        if (contextMenu) contextMenu = null;
        else if (outputMenuOpen) outputMenuOpen = false;
        else if (menuOpen) menuOpen = false;
        else if (panel) panel = null;
        return;
      }
      if (isEditing) return;

      if (event.code === 'Space') {
        event.preventDefault();
        togglePlay();
      } else if (event.key === 'b' || event.key === 'B') {
        event.preventDefault();
        blackout = !blackout;
      } else if (event.key === 't' || event.key === 'T') {
        event.preventDefault();
        tapTempo();
      } else if (event.key >= '1' && event.key <= '8' && project) {
        const col = Number(event.key) - 1;
        if (col < project.columns) {
          event.preventDefault();
          triggerColumn(col);
        }
      }
    };
    const onGlobalContextMenu = (event: MouseEvent) => {
      const target = event.target as HTMLElement | null;
      const isTextField =
        target &&
        (target.tagName === 'TEXTAREA' ||
          (target.tagName === 'INPUT' &&
            !['range', 'checkbox', 'radio', 'color', 'button'].includes(
              (target as HTMLInputElement).type,
            )));
      if (!isTextField) {
        event.preventDefault();
      }
    };
    window.addEventListener('contextmenu', onGlobalContextMenu);
    window.addEventListener('keydown', onGlobalKeydown);

    const unsubMidiState = midiEngine.subscribeState((snap) => {
      midiSnap = snap;
    });
    const unsubMidiActions = midiEngine.subscribeActions((action) => {
      handleStudioMidiAction(action);
    });
    void midiEngine.init();

    let unlistenConvert: (() => void) | null = null;
    void listen<{
      frames?: number;
      total_frames?: number;
      percent?: number;
      fps_speed?: number;
      backend?: string;
      done?: boolean;
    }>('dxv-convert-progress', (ev) => {
      if (typeof ev.payload?.frames === 'number') convertFrames = ev.payload.frames;
      if (typeof ev.payload?.total_frames === 'number') convertTotalFrames = ev.payload.total_frames;
      if (typeof ev.payload?.percent === 'number') convertPercent = ev.payload.percent;
      if (typeof ev.payload?.fps_speed === 'number') convertFpsSpeed = ev.payload.fps_speed;
      if (typeof ev.payload?.backend === 'string') convertBackend = ev.payload.backend;
      if (ev.payload?.done) {
        convertDone = true;
        convertPercent = 100;
        invalidateDxvCache();
        if (listing?.dir) {
          void openDir(listing.dir, true);
        }
      }
    })
      .then((fn) => {
        unlistenConvert = fn;
      })
      .catch(() => {});

    return () => {
      clearInterval(timer);
      window.removeEventListener('contextmenu', onGlobalContextMenu);
      window.removeEventListener('keydown', onGlobalKeydown);
      unsubMidiState();
      unsubMidiActions();
      unlistenConvert?.();
      outputChannel?.close();
      outputChannel = null;
    };
  });

  onMount(() => {
    let unlistenDragDrop: (() => void) | null = null;
    try {
      appWindow = getCurrentWindow();
    } catch {
      appWindow = null;
    }
    void (async () => {
      if (appWindow) {
        try {
          unlistenDragDrop = await appWindow.onDragDropEvent((event) => {
            if (appMode !== 'studio') return;
            const payload = event.payload;
            if (payload.type === 'enter' || payload.type === 'over') {
              osDragActive = true;
              const dpr = window.devicePixelRatio || 1;
              const pos = payload.position;
              dropTargetCell = hitTestCell(pos.x / dpr, pos.y / dpr) ?? hitTestCell(pos.x, pos.y);
            } else if (payload.type === 'leave') {
              osDragActive = false;
              dropTargetCell = null;
            } else if (payload.type === 'drop') {
              void handleOsDrop(payload.paths, payload.position.x, payload.position.y);
            }
          });
        } catch {
          // Si el permiso de drag-drop nativo no está disponible, mantenemos appWindow intacto.
        }
      }
      await refreshMonitors();
      try {
        const data = await invoke<BootstrapDto>('bootstrap');
        boot = data;
        project = data.project;
        settings = data.settings;
        outputWidthPx = data.settings.work_size?.[0] || 1280;
        outputHeightPx = data.settings.work_size?.[1] || 720;
        if (!project.outputs || project.outputs.length === 0) {
          project.outputs = [
            makeOutput(1, data.settings.work_size?.[0] || 1280, data.settings.work_size?.[1] || 720),
          ];
          project.selected_output = 0;
        }
        if (data.project.layers[0]?.clips?.[0]) {
          selectCell(0, 0);
        }
        ensureDecksInitialized();
        await runPreload();
        setTimeout(() => {
          void checkForUpdates(false);
        }, 1600);
      } catch (err) {
        error = String(err);
        phase = 'ready';
      } finally {
        loading = false;
      }
    })();
    return () => {
      unlistenDragDrop?.();
    };
  });
</script>

<div class="shell" data-theme={theme} class:resizing-h={resizingSplit === 'h'} class:resizing-v={resizingSplit === 'v'} use:translated>
  <div class="aurora aurora-1"></div>
  <div class="aurora aurora-2"></div>

  <header class="titlebar" ondblclick={() => void windowToggleMaximize()}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="traffic" onmousedown={(e) => e.stopPropagation()}>
      <button type="button" class="close" title="Cerrar" onclick={(e) => void windowClose(e)} aria-label="Cerrar"></button>
      <button type="button" class="min" title="Minimizar" onclick={(e) => void windowMinimize(e)} aria-label="Minimizar"></button>
      <button type="button" class="max" title="Maximizar" onclick={(e) => void windowToggleMaximize(e)} aria-label="Maximizar"></button>
    </div>

    <div class="brand" data-tauri-drag-region>
      <img class="brand-mark" src={logoMark} alt="" draggable="false" />
      <span>OpenSource VJ <small>{boot ? `v${boot.version}` : ''}</small></span>
    </div>

    {#if phase === 'ready'}
      {#if appMode === 'lightshow'}
        <div class="titlebar-center" data-tauri-drag-region>
          <span class="chip purple"><span class="dot"></span> Modo LightShow · DMX</span>
        </div>
        <div class="title-actions">
          <button class="pill" onclick={() => (showModeChooser = true)}>Cambiar modo</button>
        </div>
      {:else if appMode === 'studio'}
        <div class="menu-wrap">
          <button class="pill ghost" onclick={() => (menuOpen = !menuOpen)}>
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
              {@html icons.menu}
            </svg>
            Menú
          </button>
          {#if menuOpen}
            <div class="menu-pop">
              <button onclick={() => { menuOpen = false; openDir(null); }}>Abrir carpeta de medios…</button>
              <button onclick={() => { menuOpen = false; persistProject(); }}>Guardar proyecto</button>
              <button onclick={() => { menuOpen = false; panel = 'mapping'; }}>Mapeo de salida…</button>
              <button onclick={() => { menuOpen = false; panel = 'convert'; }}>Convertir a DXV3…</button>
              <div class="menu-sep"></div>
              <button onclick={() => { menuOpen = false; resetLayout(); }}>Restablecer diseño de paneles</button>
              <button onclick={() => { menuOpen = false; panel = 'settings'; }}>Ajustes del programa</button>
              <button onclick={() => { menuOpen = false; showModeChooser = true; }}>Cambiar de modo…</button>
            </div>
          {/if}
        </div>

        <div class="titlebar-center" data-tauri-drag-region>
          <label class="omnibox" data-tauri-drag-region>
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
              {@html icons.search}
            </svg>
            <input
              bind:this={searchInputEl}
              bind:value={query}
              placeholder="Buscar medios o escribir una carpeta…"
              onkeydown={onSearchKeydown}
              onfocus={() => { menuOpen = false; }}
            />
            <span class="kbd">Ctrl K</span>
          </label>
        </div>

        <div class="title-actions">
          <button
            class="pill ghost"
            class:active={layoutLocked}
            onclick={toggleLayoutLock}
            title={layoutLocked ? 'Diseño bloqueado para evitar mover paneles en vivo (clic para desbloquear)' : 'Diseño desbloqueado: arrastra monitores y bloques para reorganizar (clic para bloquear)'}
          >
            {layoutLocked ? '🔒 Bloqueado' : '🔓 Diseño'}
          </button>
          <button
            class="pill ghost theme-btn"
            onclick={cycleTheme}
            title={`Cambiar tema (actual: ${THEMES.find((t) => t.id === theme)?.name ?? theme})`}
          >
            <span class="theme-dot"></span>
            Tema
          </button>
          <div class="lang-switch" role="group" aria-label="Idioma / Language">
            <button class:active={$language === 'es'} aria-pressed={$language === 'es'} onclick={() => setLanguage('es')}>ES</button>
            <button class:active={$language === 'en'} aria-pressed={$language === 'en'} onclick={() => setLanguage('en')}>EN</button>
          </div>
          {#if project}
            {#if editingProjectName}
              <input
                class="project-name-edit"
                bind:value={project.name}
                onblur={() => { editingProjectName = false; if (!project!.name.trim()) project!.name = 'Mi Show'; }}
                onkeydown={(e) => { if (e.key === 'Enter' || e.key === 'Escape') editingProjectName = false; }}
              />
            {:else}
              <button
                class="chip purple project-name-chip"
                onclick={() => (editingProjectName = true)}
                title="Nombre del proyecto actual (clic para renombrar)"
              >
                <span class="dot"></span> {project.name === 'Demo' ? 'Mi Show' : project.name}
              </button>
            {/if}
          {/if}
          {#if boot}
            <span class="chip" class:green={boot.ffmpeg_available}>{boot.ffmpeg_available ? 'ffmpeg listo' : 'sin ffmpeg'}</span>
          {/if}
          <button class="btn-primary" onclick={primaryAction}>
            <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
              {@html panel === 'convert' ? icons.convert : icons.save}
            </svg>
            {panel === 'settings' ? 'Guardar ajustes' : panel === 'convert' ? 'Elegir vídeo' : 'Guardar'}
          </button>
        </div>
      {/if}
    {/if}
  </header>

  {#if phase === 'splash'}
    <main class="splash">
      <div class="splash-glow"></div>
      <div class="splash-card">
        <img class="splash-logo" src={logoFull} alt="OpenSource VJ byKarpe" draggable="false" />
        <p class="splash-sub">{boot ? `v${boot.version} · Preparando el estudio` : 'Iniciando…'}</p>
        <div class="splash-progress"><i style={`width:${preloadPercent}%`}></i></div>
        <span class="splash-percent">{Math.round(preloadPercent)}%</span>
        <div class="splash-steps">
          {#each preloadSteps as step (step.key)}
            <div class="splash-step" class:done={step.state === 'done'} class:active={step.state === 'active'}>
              <span class="step-icon">
                {#if step.state === 'done'}✓{:else if step.state === 'active'}<span class="spinner tiny"></span>{:else}•{/if}
              </span>
              <span class="step-label">{step.label}</span>
              {#if step.detail}<small>{step.detail}</small>{/if}
            </div>
          {/each}
        </div>
        <button class="pill ghost splash-skip" onclick={skipPreload}>Arrancar sin precargar</button>
        <p class="splash-note">La biblioteca y las miniaturas se cargan en segundo plano mientras el estudio permanece cerrado.</p>
      </div>
    </main>
  {/if}

  {#if phase === 'ready'}
  {#if appMode === 'studio'}
  <div class="workspace">
    <nav class="sidebar">
      <button class="nav-item" class:active={panel === null} onclick={() => (panel = null)} title="Estudio">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{@html icons.studio}</svg>
        <span>Estudio</span>
      </button>
      <button class="nav-item" class:active={panel === 'fx'} onclick={() => (panel = panel === 'fx' ? null : 'fx')} title="Consola de efectos FX por capa">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{@html icons.fx}</svg>
        <span>FX</span>
      </button>
      <button class="nav-item" class:active={panel === 'led'} onclick={() => (panel = panel === 'led' ? null : 'led')} title="Creador de formas de pantallas LED">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{@html icons.led}</svg>
        <span>LED</span>
      </button>
      <button class="nav-item" class:active={panel === 'mapping'} onclick={() => (panel = panel === 'mapping' ? null : 'mapping')} title="Mapeo de salida">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{@html icons.mapping}</svg>
        <span>Mapeo</span>
      </button>
      <button class="nav-item" class:active={panel === 'convert'} onclick={() => (panel = panel === 'convert' ? null : 'convert')} title="Convertidor DXV3">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{@html icons.convert}</svg>
        <span>Convertir</span>
      </button>
      <button class="nav-item" class:active={panel === 'settings'} onclick={() => (panel = panel === 'settings' ? null : 'settings')} title="Ajustes">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{@html icons.settings}</svg>
        <span>Ajustes</span>
      </button>
      <div class="sidebar-spacer"></div>
      <span class="chip green" title="Motor"><span class="dot"></span> GPU</span>
    </nav>

    <div class="main">
      {#if loading}
        <div class="empty-state" style="margin: 40px;">
          <div class="spinner"></div>
          <span>Cargando estudio…</span>
        </div>
      {:else if error}
        <div class="empty-state" style="margin: 40px;">
          <strong>No se pudo iniciar la interfaz</strong>
          <span>{error}</span>
        </div>
      {:else}
        <div
          class="studio"
          class:layout-locked={layoutLocked}
          style={`grid-template-columns: ${dockOrder
            .map((slot) =>
              slot === 'left'
                ? `clamp(170px, ${leftWidth}px, 24vw)`
                : slot === 'right'
                  ? `clamp(200px, ${rightWidth}px, 26vw)`
                  : 'minmax(0, 1fr)',
            )
            .join(' 8px ')};`}
        >
          <!-- ================= Biblioteca ================= -->
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <aside
            class="studio-left panel"
            style={`order:${dockOrder.indexOf('left') * 2};`}
            ondragover={(e) => { if (!layoutLocked && draggingDock) e.preventDefault(); }}
            ondrop={() => { if (draggingDock) { swapDockOrder(draggingDock, 'left'); draggingDock = null; } }}
          >
            <div
              class="studio-panel-head"
              class:dock-draggable={!layoutLocked}
              draggable={!layoutLocked}
              ondragstart={() => (draggingDock = 'left')}
              ondragend={() => (draggingDock = null)}
              title={layoutLocked ? '' : 'Arrastra sobre otro bloque para reorganizar la pantalla'}
            >
              <div>
                <strong>{libraryTab === 'files' ? 'Medios' : 'Fuentes'}</strong>
                <small>{libraryTab === 'files' ? `${listing?.items.length ?? 0} elementos` : `${BUILTIN_SOURCES.length} generadores`}</small>
              </div>
              <div class="actions-row">
                <button class="mini-pill" class:active={libraryTab === 'files'} onclick={() => (libraryTab = 'files')}>Archivos</button>
                <button class="mini-pill" class:active={libraryTab === 'sources'} onclick={() => (libraryTab = 'sources')}>Fuentes</button>
                {#if libraryTab === 'files'}
                  <button class="mini-btn" onclick={() => openDir(listing?.dir ?? null)} title="Actualizar">
                    <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{@html icons.refresh}</svg>
                  </button>
                  <button class="mini-btn" onclick={pickFolder} title="Abrir carpeta">
                    <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{@html icons.folder}</svg>
                  </button>
                {/if}
              </div>
            </div>

            {#if libraryTab === 'sources'}
              <div class="library-scroll">
                <button
                  class="btn-primary small"
                  style="width:100%; margin-bottom:8px;"
                  onclick={() => (liveInputsModalOpen = true)}
                >
                  + Capturadoras · NDI · RTMP · Móvil
                </button>
                <div class="sources-grid">
                  {#each BUILTIN_SOURCES as src (src.id)}
                    <button
                      class="source-card"
                      onclick={() => assignBuiltinSource(src, false)}
                      ondblclick={() => assignBuiltinSource(src, true)}
                      title={`${src.name} · Clic: asignar a celda activa · Doble clic: asignar y lanzar`}
                    >
                      <span class="source-swatch" style={`background:${src.color};`}></span>
                      <div class="source-meta">
                        <b>{src.name}</b>
                        <small>{src.subtitle}</small>
                      </div>
                    </button>
                  {/each}
                </div>
              </div>
            {:else}
            <div class="quick-row compact">
              {#if listing?.parent}
                <button class="quick-chip" onclick={() => openDir(listing?.parent)}>
                  <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{@html icons.up}</svg>
                  Subir
                </button>
              {/if}
              {#each boot?.drives ?? [] as drive (drive.path)}
                <button class="quick-chip" onclick={() => openDir(drive.path)}>{drive.name}</button>
              {/each}
              {#each boot?.quick_dirs ?? [] as dir (dir.path)}
                <button class="quick-chip" onclick={() => openDir(dir.path)}>{dir.name}</button>
              {/each}
            </div>

            {#if listing}
              <div class="crumbs compact">
                {#each listing.crumbs as crumb, index (crumb.path)}
                  {#if index > 0}<span class="sep">/</span>{/if}
                  <button onclick={() => openDir(crumb.path)}>{crumb.name}</button>
                {/each}
              </div>
            {/if}

            <div class="library-scroll">
              {#if loadingDir}
                <div class="empty-state small">
                  <div class="spinner"></div>
                  <span>Leyendo carpeta…</span>
                </div>
              {:else if filteredItems.length === 0}
                <div class="empty-state small">
                  <strong>{query ? 'Sin resultados' : 'Carpeta vacía'}</strong>
                  <span>Abre otra carpeta.</span>
                </div>
              {:else}
                {#if folderItems.length > 0}
                  <div class="lib-group-head">Carpetas ({folderItems.length})</div>
                  <div class="library-grid">
                    {#each folderItems as item, index (item.path)}
                      <button
                        class="lib-card"
                        class:selected={selectedItem?.path === item.path}
                        style={`animation-delay: ${Math.min(index, 12) * 14}ms`}
                        onclick={() => activateItem(item)}
                        title={item.name}
                      >
                        <div class="lib-thumb"><span class="folder-glyph small"></span></div>
                        <div class="lib-name">{item.name}</div>
                        <div class="lib-sub">Carpeta</div>
                      </button>
                    {/each}
                  </div>
                {/if}

                {#if movVideoItems.length > 0}
                  <div class="lib-group-head lossless">MOV / DXV3 sin pérdidas ({movVideoItems.length})</div>
                  <div class="library-grid">
                    {#each movVideoItems as item, index (item.path)}
                      <button
                        class="lib-card"
                        class:selected={selectedItem?.path === item.path}
                        style={`animation-delay: ${Math.min(index, 12) * 14}ms`}
                        onpointerdown={(e) => startLibraryPointerDrag(e, item)}
                        onclick={() => { if (!suppressNextCardClick) activateItem(item); }}
                        ondblclick={() => { activateItem(item); assignSelectedToCell(); }}
                        oncontextmenu={(e) => openLibraryContextMenu(e, item)}
                        title={`${item.name} · Arrastra a una celda · Clic derecho: opciones`}
                      >
                        <div class="lib-thumb">
                          {#if thumbs[item.path]}
                            <img src={thumbs[item.path]} alt="" />
                          {:else}
                            <span class="lib-kind">MOV</span>
                          {/if}
                          <span class="kind-badge dxv">MOV</span>
                        </div>
                        <div class="lib-name">{item.name}</div>
                        <div class="lib-sub">{formatSize(item.size) || 'MOV'}</div>
                      </button>
                    {/each}
                  </div>
                {/if}

                {#if mp4VideoItems.length > 0}
                  <div class="lib-group-head mp4">MP4 / Otros vídeos ({mp4VideoItems.length})</div>
                  <div class="library-grid">
                    {#each mp4VideoItems as item, index (item.path)}
                      <button
                        class="lib-card"
                        class:selected={selectedItem?.path === item.path}
                        style={`animation-delay: ${Math.min(index, 12) * 14}ms`}
                        onpointerdown={(e) => startLibraryPointerDrag(e, item)}
                        onclick={() => { if (!suppressNextCardClick) activateItem(item); }}
                        ondblclick={() => { activateItem(item); assignSelectedToCell(); }}
                        oncontextmenu={(e) => openLibraryContextMenu(e, item)}
                        title={`${item.name} · Arrastra a una celda · Clic derecho: convertir a DXV3 o enviar`}
                      >
                        <div class="lib-thumb">
                          {#if thumbs[item.path]}
                            <img src={thumbs[item.path]} alt="" />
                          {:else}
                            <span class="lib-kind">{kindLabel(item.kind)}</span>
                          {/if}
                          <span class="kind-badge">MP4</span>
                        </div>
                        <div class="lib-name">{item.name}</div>
                        <div class="lib-sub">{formatSize(item.size) || kindLabel(item.kind)}</div>
                      </button>
                    {/each}
                  </div>
                {/if}

                {#if imageItems.length > 0}
                  <div class="lib-group-head">Imágenes ({imageItems.length})</div>
                  <div class="library-grid">
                    {#each imageItems as item, index (item.path)}
                      <button
                        class="lib-card"
                        class:selected={selectedItem?.path === item.path}
                        style={`animation-delay: ${Math.min(index, 12) * 14}ms`}
                        onpointerdown={(e) => startLibraryPointerDrag(e, item)}
                        onclick={() => { if (!suppressNextCardClick) activateItem(item); }}
                        ondblclick={() => { activateItem(item); assignSelectedToCell(); }}
                        oncontextmenu={(e) => openLibraryContextMenu(e, item)}
                        title={`${item.name} · Arrastra a una celda · Clic derecho: opciones`}
                      >
                        <div class="lib-thumb">
                          {#if thumbs[item.path]}
                            <img src={thumbs[item.path]} alt="" />
                          {:else}
                            <span class="lib-kind">{kindLabel(item.kind)}</span>
                          {/if}
                          <span class="kind-badge">{kindLabel(item.kind)}</span>
                        </div>
                        <div class="lib-name">{item.name}</div>
                        <div class="lib-sub">{formatSize(item.size) || kindLabel(item.kind)}</div>
                      </button>
                    {/each}
                  </div>
                {/if}
              {/if}
            </div>
            {/if}
          </aside>

          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="splitter-v studio-split"
            style="order:1;"
            onpointerdown={startLeftResize}
            ondblclick={() => { if (!layoutLocked) leftWidth = 268; }}
            title={layoutLocked ? 'Diseño bloqueado' : 'Arrastra para redimensionar la biblioteca (doble clic reinicia)'}
          ><span></span></div>

          <!-- ================= Centro: transporte + monitores + matriz ================= -->
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <section
            class="studio-center"
            style={`order:${dockOrder.indexOf('center') * 2};`}
            ondragover={(e) => { if (!layoutLocked && draggingDock) e.preventDefault(); }}
            ondrop={() => { if (draggingDock) { swapDockOrder(draggingDock, 'center'); draggingDock = null; } }}
          >
            {#if project}
              <div class="panel transport-bar">
                <button class="btn-primary play-btn" onclick={togglePlay} title="Reproducir / Pausa (Espacio)">
                  <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8">
                    {@html playing ? icons.pause : icons.play}
                  </svg>
                  {playing ? 'Pausa' : 'Play'}
                </button>
                <div class="arena-global-btns" role="group" aria-label="Controles generales de composición">
                  <button class="global-ctrl-btn eject" onclick={stopAll} title="Quitar todo / Expulsar todas las capas (X)">X</button>
                  <button class="global-ctrl-btn" class:blackout-on={blackout} onclick={() => (blackout = !blackout)} title="Blackout / Bypass general (tecla B)">B</button>
                  {#if soloLayer !== null}
                    <button class="global-ctrl-btn solo-on" onclick={() => (soloLayer = null)} title="Desactivar Solo general">S</button>
                  {/if}
                </div>
                <div class="field bpm-field">
                  <span>BPM</span>
                  <input class="num-input" type="number" min="40" max="240" step="0.5" bind:value={project.bpm} />
                  <button class="mini-pill" onclick={tapTempo} title="Tap Tempo (tecla T)">TAP</button>
                  <button class="mini-pill" onclick={resyncBeat} title="Resincronizar compás">Sync</button>
                  <button class="mini-pill" onclick={() => scaleBpm(0.5)} title="Mitad de BPM">/2</button>
                  <button class="mini-pill" onclick={() => scaleBpm(2)} title="Doble de BPM">×2</button>
                  <span class="beat-dots" aria-label="Compás">
                    {#each [0, 1, 2, 3] as b (b)}
                      <i class:lit={playing && !blackout && beatIndex === b} class:accent={b === 0}></i>
                    {/each}
                  </span>
                </div>
                <select class="map-select compact" bind:value={quantize} title="Cuantización al beat / compás (estilo Resolume Arena)">
                  <option value="off">Q: Off</option>
                  <option value="beat">Q: 1 Beat</option>
                  <option value="bar">Q: 1 Compás</option>
                  <option value="2bars">Q: 2 Compases</option>
                </select>
                <select class="map-select compact" bind:value={autopilot} title="Piloto automático de columnas al BPM">
                  <option value="off">Auto: Off</option>
                  <option value="forward">Auto: →</option>
                  <option value="random">Auto: 🔀</option>
                </select>
                <div class="field grow">
                  <span>Maestro</span>
                  <input type="range" min="0" max="1" step="0.01" bind:value={project.master_opacity} style="flex:1" />
                  <b>{Math.round(project.master_opacity * 100)}%</b>
                </div>
                <div class="field grow xf-field">
                  <button class="mini-pill xf-snap" class:active={project.crossfader <= 0.05} onclick={() => (project!.crossfader = 0)} title="Ir a Bus A">A</button>
                  <input type="range" min="0" max="1" step="0.01" bind:value={project.crossfader} style="flex:1" title="Crossfader A/B" />
                  <button class="mini-pill xf-snap" class:active={project.crossfader >= 0.95} onclick={() => (project!.crossfader = 1)} title="Ir a Bus B">B</button>
                </div>
                <button
                  class="mini-pill"
                  onclick={() => (liveInputsModalOpen = true)}
                  title="Entradas de vídeo en vivo: Capturadoras USB/HDMI, NDI, RTMP y Cámara Móvil"
                >
                  Entradas
                </button>
                <button
                  class="mini-pill midi-pill"
                  class:active={midiSnap.connected}
                  class:pulse={midiPulse}
                  onclick={() => { midiModalOpen = true; void midiEngine.init(); }}
                  title={midiSnap.connected ? `MIDI conectado (${midiSnap.inputs.length}) · Clic para configurar Akai / Launchpad / MIDI Learn` : 'Conectar controlador MIDI (Akai / Launchpad / MIDI Learn)'}
                >
                  <span class="dot" class:green={midiSnap.connected}></span>
                  MIDI
                </button>
                <button
                  class="mini-pill fft-btn"
                  class:active={fftEnabled}
                  onclick={() => void toggleAudioFft()}
                  title="Audio-Reactivo FFT (Micrófono / Línea) estilo Resolume Arena"
                >
                  FFT
                  <span class="fft-bars" aria-hidden="true">
                    <i style={`height:${Math.max(15, Math.round(fftBands.low * 100))}%`}></i>
                    <i style={`height:${Math.max(15, Math.round(fftBands.mid * 100))}%`}></i>
                    <i style={`height:${Math.max(15, Math.round(fftBands.high * 100))}%`}></i>
                  </span>
                </button>
                <button
                  class="pill"
                  class:output-live={outputWindowOpen}
                  onclick={() => { outputMenuOpen = !outputMenuOpen; if (outputMenuOpen) void refreshMonitors(); }}
                  title="Selector de salidas de vídeo (HDMI / Pantallas / Salida Virtual / PX)"
                >
                  {outputWindowOpen ? 'Salida ON ▾' : 'Salida ▾'}
                </button>
              </div>

              <div class="monitors-row" style={`height: clamp(120px, ${monitorsHeight}px, 42vh);`}>
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <div
                  class="panel monitor-panel"
                  class:dock-draggable={!layoutLocked}
                  style={`order:${monitorOrder.indexOf('live')};`}
                  draggable={!layoutLocked}
                  ondragstart={() => (draggingMonitor = 'live')}
                  ondragend={() => (draggingMonitor = null)}
                  ondragover={(e) => { if (!layoutLocked && draggingMonitor) e.preventDefault(); }}
                  ondrop={() => { if (draggingMonitor) { swapMonitorOrder(draggingMonitor, 'live'); draggingMonitor = null; } }}
                >
                  <div class="monitor-frame">
                    <div class="monitor ratio-16-9">
                      <LiveComposite
                        layers={compositeLayers}
                        masterOpacity={project.master_opacity}
                        crossfader={project.crossfader}
                        {soloLayer}
                        playing={playing && appMode === 'studio'}
                        {blackout}
                        bpm={project.bpm}
                        {masterFx}
                        {fftLevel}
                      />
                      <span class="monitor-label">
                        EN VIVO{activeColumn != null ? ` · COL ${activeColumn + 1}` : ''}{soloLayer !== null ? ` · SOLO C${soloLayer + 1}` : ''}
                      </span>
                      {#if liveCount > 0}
                        <span class="live-pill"><span class="dot"></span>{liveCount} capa(s)</span>
                      {/if}
                    </div>
                  </div>
                  <div class="monitor-caption">
                    <span>{liveTop?.live ? liveTop.live.clip.name : 'Sin señal en directo'}</span>
                    <span class="chip purple">{playing ? 'En marcha' : 'Detenido'}</span>
                  </div>
                </div>

                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <div
                  class="splitter-v"
                  onpointerdown={startVerticalResize}
                  ondblclick={() => (previewWidth = 240)}
                  title="Arrastra para cambiar el tamaño entre monitores (doble clic reinicia)"
                ><span></span></div>

                {#if showOutputsMonitor && project.outputs.length > 0}
                  <!-- svelte-ignore a11y_no_static_element_interactions -->
                  <div
                    class="panel monitor-panel outputs-monitor-panel"
                    class:dock-draggable={!layoutLocked}
                    style={`order:${monitorOrder.indexOf('outputs')};`}
                    draggable={!layoutLocked}
                    ondragstart={() => (draggingMonitor = 'outputs')}
                    ondragend={() => (draggingMonitor = null)}
                    ondragover={(e) => { if (!layoutLocked && draggingMonitor) e.preventDefault(); }}
                    ondrop={() => { if (draggingMonitor) { swapMonitorOrder(draggingMonitor, 'outputs'); draggingMonitor = null; } }}
                  >
                    <div
                      class="outputs-monitor-grid"
                      style={`grid-template-columns: repeat(${Math.min(project.outputs.length, 2)}, minmax(0, 1fr));`}
                    >
                      {#each project.outputs as out, oi (oi)}
                        <!-- svelte-ignore a11y_no_static_element_interactions -->
                        <div
                          class="output-mini-tile"
                          class:active={project.selected_output === oi}
                          onclick={() => selectOutput(oi)}
                          ondblclick={() => { selectOutput(oi); panel = 'mapping'; }}
                          title={`${out.name} (${out.width}×${out.height}) · Clic: seleccionar · Doble clic: abrir Mapeo`}
                        >
                          <div class="monitor-frame">
                            <div class="monitor ratio-16-9">
                              <MappedOutputCanvas
                                layers={compositeLayers}
                                {layerGroups}
                                outputConfig={out}
                                masterOpacity={project.master_opacity}
                                crossfader={project.crossfader}
                                {soloLayer}
                                playing={playing && appMode === 'studio'}
                                {blackout}
                                bpm={project.bpm}
                                {masterFx}
                                {fftLevel}
                                isOutputWindow={false}
                              />
                              <span class="monitor-label">
                                {out.name || `Salida ${oi + 1}`} · {out.slices.filter((s) => s.enabled).length}c
                              </span>
                            </div>
                          </div>
                        </div>
                      {/each}
                    </div>
                    <div class="monitor-caption">
                      <span>SALIDAS EN VIVO ({project.outputs.length})</span>
                      <button class="mini-pill" onclick={() => (panel = 'mapping')}>Mapeo</button>
                    </div>
                  </div>
                {/if}

                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <div
                  class="panel monitor-panel preview-side"
                  class:dock-draggable={!layoutLocked}
                  style={`order:${monitorOrder.indexOf('preview')}; flex: 0 1 clamp(150px, ${previewWidth}px, 34%);`}
                  draggable={!layoutLocked}
                  ondragstart={() => (draggingMonitor = 'preview')}
                  ondragend={() => (draggingMonitor = null)}
                  ondragover={(e) => { if (!layoutLocked && draggingMonitor) e.preventDefault(); }}
                  ondrop={() => { if (draggingMonitor) { swapMonitorOrder(draggingMonitor, 'preview'); draggingMonitor = null; } }}
                >
                  <div class="monitor-frame">
                    <div class="monitor ratio-16-9">
                      {#if previewDxvInfo?.is_dxv}
                        {#key previewDxvInfo.resolved_path}
                          <DxvGpuCanvas
                            info={previewDxvInfo}
                            layerIndex={-1}
                            playing={appMode === 'studio' && panel === null}
                            speed={1}
                          />
                        {/key}
                      {:else if previewSrc && previewKind === 'video'}
                        {#key previewSrc}
                          <video
                            src={previewSrc}
                            muted
                            loop
                            playsinline
                            use:previewVideoSync={appMode === 'studio' && panel === null}
                          ></video>
                        {/key}
                      {:else if previewSrc && (previewKind === 'image' || previewKind === 'animated')}
                        <img src={previewSrc} alt={previewName} />
                      {:else}
                        <div class="monitor-placeholder small">
                          <span>{previewKind === 'none' ? 'PREVIEW' : previewName}</span>
                          <small>{previewKind === 'none' ? 'Sin selección' : kindLabel(previewKind)}</small>
                        </div>
                      {/if}
                      <span class="monitor-label">PREVIEW</span>
                    </div>
                  </div>
                  <div class="monitor-caption">
                    <span title={previewName}>{previewName}</span>
                    <span class="chip">{kindLabel(previewKind)}</span>
                  </div>
                </div>
              </div>

              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div
                class="splitter-h"
                onpointerdown={startHorizontalResize}
                ondblclick={() => (monitorsHeight = 185)}
                title="Arrastra para cambiar el tamaño de EN VIVO / PREVIEW (doble clic reinicia)"
              ><span></span></div>

              <div class="panel matrix-panel" class:os-drop-active={osDragActive}>
                <div class="matrix-toolbar">
                  <div
                    class="matrix-title"
                    class:dock-draggable={!layoutLocked}
                    draggable={!layoutLocked}
                    ondragstart={() => (draggingDock = 'center')}
                    ondragend={() => (draggingDock = null)}
                  >
                    <strong>Lanzador de clips</strong>
                    <small>Doble clic en imagen: LIVE · Clic en nombre: PREVIEW · Clic derecho: menú completo</small>
                  </div>
                  <div class="actions-row">
                    <button class="pill ghost" onclick={addLayerGroup} title="Crear un nuevo grupo de capas">+ Grupo</button>
                    <button class="pill ghost" onclick={addLayer} title="Añadir nueva capa">+ Capa</button>
                    <button class="pill ghost" onclick={stopAll} title="Quitar todos los clips activos">Quitar todo</button>
                    <button class="pill ghost" onclick={() => (panel = 'convert')}>Convertir clip</button>
                    <button class="pill" onclick={persistProject}>Guardar</button>
                  </div>
                </div>

                {#if layerGroups.length > 0}
                  <div class="groups-strip">
                    {#each layerGroups as grp (grp.id)}
                      <div class="group-card" style={`--grp-color:${grp.color};`}>
                        <div class="group-card-head">
                          <span class="group-dot"></span>
                          <input
                            class="group-name-input"
                            bind:value={grp.name}
                            oninput={persistLayerGroups}
                            title="Nombre del grupo"
                          />
                          <button class="layer-mini-btn eject" onclick={() => ejectGroupLayers(grp.id)} title="Expulsar todas las capas del grupo (X)">X</button>
                          <button
                            class="layer-mini-btn"
                            class:off={!grp.visible}
                            onclick={() => { grp.visible = !grp.visible; persistLayerGroups(); }}
                            title="Bypass / Blackout de grupo (B)"
                          >B</button>
                          <button class="mini-btn danger" onclick={() => removeLayerGroup(grp.id)} title="Eliminar grupo">×</button>
                        </div>
                        <div class="group-card-body">
                          <div class="group-layer-pills">
                            {#each project.layers as _, li (li)}
                              <button
                                class="grp-layer-chip"
                                class:in={grp.layerIndices.includes(li)}
                                onclick={() => toggleLayerInGroup(grp.id, li)}
                                title={`Incluir/quitar Capa ${li + 1} en ${grp.name}`}
                              >C{li + 1}</button>
                            {/each}
                          </div>
                          <div class="group-controls-row">
                            <input
                              type="range"
                              min="0"
                              max="1"
                              step="0.01"
                              bind:value={grp.opacity}
                              oninput={persistLayerGroups}
                              title={`Opacidad del grupo ${Math.round(grp.opacity * 100)}%`}
                            />
                            <select
                              class="blend-select"
                              value={grp.parentGroupId ?? ''}
                              onchange={(e) => {
                                const val = (e.currentTarget as HTMLSelectElement).value;
                                setGroupParent(grp.id, val || null);
                              }}
                              title="Asignar este grupo dentro de otro grupo de capas"
                            >
                              <option value="">Sin grupo padre</option>
                              {#each layerGroups.filter((other) => other.id !== grp.id) as other (other.id)}
                                <option value={other.id}>En: {other.name}</option>
                              {/each}
                            </select>
                          </div>
                        </div>
                      </div>
                    {/each}
                  </div>
                {/if}
                <div class="matrix-wrap">
                  <div class="matrix">
                    <div class="matrix-head">
                      <div></div>
                      {#each Array(project.columns) as _, column}
                        <button
                          class="col-head"
                          class:active={activeColumn === column}
                          onclick={() => triggerColumn(column)}
                          title={`Lanzar columna ${column + 1}`}
                        >
                          <svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2">{@html icons.play}</svg>
                          {column + 1}
                        </button>
                      {/each}
                    </div>
                    {#each project.layers as layer, layerIndex (layerIndex)}
                      <div class="matrix-row">
                        <div
                          class="layer-head"
                          oncontextmenu={(e) => handleRightClickTarget(e, layerIndex, null)}
                          role="group"
                          aria-label={layer.name}
                        >
                          <div class="layer-head-top">
                            <span class="layer-title" title={`${layer.name} · Doble clic derecho: opciones`}>
                              {layer.name}
                              {#each groupsForLayer(layerIndex) as g (g.id)}
                                <span class="layer-grp-dot" style={`background:${g.color}`} title={`En grupo: ${g.name}`}></span>
                              {/each}
                            </span>
                            <div class="layer-ctrl-btns">
                              <button
                                class="layer-mini-btn eject"
                                onclick={() => clearLayer(layerIndex)}
                                disabled={!liveClips[layerIndex]}
                                title="Expulsar clip de esta capa (X)"
                              >X</button>
                              <button
                                class="layer-mini-btn"
                                class:off={!layer.visible}
                                onclick={() => (layer.visible = !layer.visible)}
                                title="Bypass / Blackout de esta capa (B)"
                              >B</button>
                              <button
                                class="layer-mini-btn solo"
                                class:on={soloLayer === layerIndex}
                                onclick={() => toggleSolo(layerIndex)}
                                title="Solo esta capa (S)"
                              >S</button>
                              <button
                                class="layer-mini-btn xf"
                                class:xf-a={layer.crossfade === 'A'}
                                class:xf-b={layer.crossfade === 'B'}
                                onclick={() => cycleCrossfade(layerIndex)}
                                title="Bus Crossfader (A / Off / B)"
                              >{layer.crossfade === 'Off' ? '—' : layer.crossfade}</button>
                              <button
                                class="layer-mini-btn fx-btn"
                                class:fx-on={hasActiveFx(layerIndex)}
                                onclick={() => {
                                  activeCell = { layer: layerIndex, column: activeCell?.column ?? 0 };
                                  inspectorTab = 'fx';
                                }}
                                title="Abrir sector de efectos de esta capa"
                              >FX</button>
                            </div>
                          </div>
                          <div class="layer-head-mid">
                            <select
                              class="blend-select"
                              bind:value={layer.blend}
                              title="Modo de mezcla de la capa"
                            >
                              {#each blendModes as mode (mode.id)}
                                <option value={mode.id}>{mode.label}</option>
                              {/each}
                            </select>
                            <span class="layer-pct">{Math.round(layer.opacity * 100)}%</span>
                          </div>
                          <input type="range" min="0" max="1" step="0.01" bind:value={layer.opacity} title={`Opacidad ${Math.round(layer.opacity * 100)}%`} />
                        </div>
                        {#each layer.clips as clip, columnIndex (columnIndex)}
                          <!-- svelte-ignore a11y_no_static_element_interactions -->
                          <div
                            class="cell"
                            data-layer={layerIndex}
                            data-col={columnIndex}
                            class:empty={!clip}
                            class:filled={!!clip}
                            class:selected={activeCell?.layer === layerIndex && activeCell?.column === columnIndex}
                            class:playing={liveClips[layerIndex]?.column === columnIndex && !!clip}
                            class:drop-over={dropTargetCell?.layer === layerIndex && dropTargetCell?.column === columnIndex}
                            onclick={() => selectCell(layerIndex, columnIndex)}
                            ondblclick={() => triggerCell(layerIndex, columnIndex)}
                            onpointerdown={() => onCellPointerDown(layerIndex, columnIndex)}
                            onpointerup={() => onCellPointerUp(layerIndex, columnIndex)}
                            onpointerleave={() => onCellPointerUp(layerIndex, columnIndex)}
                            oncontextmenu={(e) => handleRightClickTarget(e, layerIndex, columnIndex)}
                            title={clip ? `${clip.name} · Doble clic en imagen: EN VIVO · Clic en nombre: PREVIEW · Clic derecho: menú` : 'Celda vacía · Arrastra un medio aquí'}
                          >
                            {#if clip}
                              {#if clip.path && thumbs[clip.path]}
                                <img src={thumbs[clip.path]} alt="" draggable="false" />
                              {/if}
                              <span class="cell-kind">{isMovVideo(clip) ? 'DXV/MOV' : kindLabel(clip.kind)}</span>
                              <button
                                type="button"
                                class="cell-name-btn"
                                onclick={(e) => {
                                  e.stopPropagation();
                                  selectCell(layerIndex, columnIndex);
                                  showToast(`Preview: ${clip.name}`);
                                }}
                                ondblclick={(e) => e.stopPropagation()}
                                title={`Clic para ver «${clip.name}» en PREVIEW`}
                              >
                                {clip.name}
                              </button>
                            {:else}
                              <span>+</span>
                            {/if}
                          </div>
                        {/each}
                      </div>
                    {/each}
                  </div>
                </div>
                {#if decks.length > 0}
                  <div class="decks-bar">
                    {#each decks as deck, di (deck.id)}
                      <button
                        class="deck-tab"
                        class:active={activeDeckIndex === di}
                        onclick={() => switchDeck(di)}
                      >
                        {deck.name}
                      </button>
                    {/each}
                    <button class="deck-tab add" onclick={addDeck} title="Añadir nuevo Deck de clips">+ Deck</button>
                    {#if pendingTrigger}
                      <span class="chip purple" style="margin-left:auto;">En cola ({quantize})…</span>
                    {/if}
                  </div>
                {/if}
              </div>
            {/if}
          </section>

          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="splitter-v studio-split"
            style="order:3;"
            onpointerdown={startRightResize}
            ondblclick={() => { if (!layoutLocked) rightWidth = 292; }}
            title={layoutLocked ? 'Diseño bloqueado' : 'Arrastra para redimensionar el inspector y efectos (doble clic reinicia)'}
          ><span></span></div>

          <!-- ================= Derecha: ahora sonando + inspector + efectos ================= -->
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <aside
            class="studio-right"
            style={`order:${dockOrder.indexOf('right') * 2};`}
            ondragover={(e) => { if (!layoutLocked && draggingDock) e.preventDefault(); }}
            ondrop={() => { if (draggingDock) { swapDockOrder(draggingDock, 'right'); draggingDock = null; } }}
          >
            <div class="panel">
              <div
                class="panel-title"
                class:dock-draggable={!layoutLocked}
                draggable={!layoutLocked}
                ondragstart={() => (draggingDock = 'right')}
                ondragend={() => (draggingDock = null)}
                title={layoutLocked ? '' : 'Arrastra sobre otro bloque para reorganizar la pantalla'}
              >
                <span>Ahora sonando</span>
                {#if liveCount > 0}
                  <span class="chip green"><span class="dot"></span> {liveCount} activo(s)</span>
                {:else}
                  <span class="chip">En espera</span>
                {/if}
              </div>
              <div class="now-list">
                {#each liveLayers as entry (entry.index)}
                  <div class="now-row" class:live={!!entry.live}>
                    <button class="now-cell" onclick={() => selectCell(entry.index, entry.live?.column ?? 0)}>
                      <span class="now-layer">{entry.layer.name}</span>
                      <span class="now-clip">{entry.live ? entry.live.clip.name : '—'}</span>
                    </button>
                    <span class="now-col">{entry.live ? `C${entry.live.column + 1}` : ''}</span>
                    {#if entry.live}
                      <button class="icon-btn" onclick={() => { triggerCell(entry.index, entry.live?.column ?? 0); }} title="Re-lanzar">
                        <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{@html icons.launch}</svg>
                      </button>
                    {/if}
                  </div>
                {/each}
              </div>
              {#if liveCount === 0}
                <p class="hint">Lanza una columna o un clip para verlo aquí y en el monitor EN VIVO.</p>
              {/if}
            </div>

            <div class="panel inspector-panel">
              <div class="panel-title">
                <span>Inspector</span>
                <div class="inspector-tabs">
                  <button class:active={inspectorTab === 'clip'} onclick={() => (inspectorTab = 'clip')}>Clip</button>
                  <button class:active={inspectorTab === 'layer'} onclick={() => (inspectorTab = 'layer')}>Capa</button>
                  <button class:active={inspectorTab === 'fx'} onclick={() => (inspectorTab = 'fx')}>FX</button>
                  <button class:active={inspectorTab === 'comp'} onclick={() => (inspectorTab = 'comp')}>Comp</button>
                </div>
              </div>
              {#if inspectorTab === 'clip'}
                <div class="meta-list">
                  <div class="meta-row"><span>Nombre</span><b title={previewName}>{previewName}</b></div>
                  <div class="meta-row"><span>Celda activa</span><b>{activeLayerName || '—'} · Col {(activeCell?.column ?? 0) + 1}</b></div>
                  <div class="meta-row"><span>Ruta</span><b title={previewSubtitle}>{previewSubtitle || '—'}</b></div>
                </div>
                {#if activeCellClip}
                  <div class="arena-sliders">
                    <div class="arena-slider-row">
                      <span>Velocidad</span>
                      <input type="range" min="0.25" max="4" step="0.05" bind:value={activeCellClip.speed} />
                      <b>{(activeCellClip.speed ?? 1).toFixed(2)}×</b>
                    </div>
                    <div class="fx-toggle-row">
                      <select
                        class="blend-select"
                        value={activeCellClip.triggerMode ?? 'normal'}
                        onchange={(e) => { activeCellClip!.triggerMode = (e.currentTarget as HTMLSelectElement).value as 'normal' | 'piano'; }}
                        title="Estilo de disparo del clip"
                      >
                        <option value="normal">Disparo: Normal</option>
                        <option value="piano">Disparo: Piano (Hold)</option>
                      </select>
                      <select
                        class="blend-select"
                        value={activeCellClip.playMode ?? (activeCellClip.loop_play ? 'loop' : 'once')}
                        onchange={(e) => {
                          const val = (e.currentTarget as HTMLSelectElement).value as 'loop' | 'once' | 'bounce';
                          activeCellClip!.playMode = val;
                          activeCellClip!.loop_play = val !== 'once';
                        }}
                        title="Modo de reproducción"
                      >
                        <option value="loop">Loop</option>
                        <option value="once">Una vez</option>
                        <option value="bounce">Ping-Pong</option>
                      </select>
                    </div>
                    <label class="map-check compact">
                      <input
                        type="checkbox"
                        checked={activeCellClip.bpmSync ?? false}
                        onchange={(e) => { activeCellClip!.bpmSync = (e.currentTarget as HTMLInputElement).checked; }}
                      />
                      Sincronizar velocidad al BPM ({project?.bpm ?? 120})
                    </label>
                    {#if activeCellClip.kind === 'video'}
                      <div class="arena-slider-row">
                        <span>In</span>
                        <input
                          type="range"
                          min="0"
                          max="0.9"
                          step="0.02"
                          value={activeCellClip.inPoint ?? 0}
                          oninput={(e) => { activeCellClip!.inPoint = Number((e.currentTarget as HTMLInputElement).value); }}
                        />
                        <b>{Math.round((activeCellClip.inPoint ?? 0) * 100)}%</b>
                      </div>
                      <div class="arena-slider-row">
                        <span>Out</span>
                        <input
                          type="range"
                          min="0.1"
                          max="1"
                          step="0.02"
                          value={activeCellClip.outPoint ?? 1}
                          oninput={(e) => { activeCellClip!.outPoint = Number((e.currentTarget as HTMLInputElement).value); }}
                        />
                        <b>{Math.round((activeCellClip.outPoint ?? 1) * 100)}%</b>
                      </div>
                      <div class="cue-points-row">
                        <span>Cue Points</span>
                        {#each [0, 0.25, 0.5, 0.75] as frac, ci (ci)}
                          <button
                            class="mini-pill"
                            onclick={() => jumpToCuePoint(activeCellClip!, frac)}
                            title={`Saltar al ${Math.round(frac * 100)}% del vídeo`}
                          >C{ci + 1}</button>
                        {/each}
                      </div>
                    {/if}
                    {#if activeCellClip.kind === 'text'}
                      <div class="arena-slider-row">
                        <span>Texto</span>
                        <input
                          class="map-input"
                          style="flex:1"
                          value={activeCellClip.textContent ?? activeCellClip.name}
                          oninput={(e) => { activeCellClip!.textContent = (e.currentTarget as HTMLInputElement).value; }}
                          placeholder="Texto en vivo…"
                        />
                        <input
                          class="fx-color-dot"
                          type="color"
                          value={activeCellClip.textColor ?? '#ffffff'}
                          oninput={(e) => { activeCellClip!.textColor = (e.currentTarget as HTMLInputElement).value; }}
                        />
                      </div>
                    {:else if activeCellClip.kind === 'solid'}
                      <div class="arena-slider-row">
                        <span>Color</span>
                        <input
                          class="fx-color-dot"
                          type="color"
                          value={activeCellClip.solidColor ?? '#c04bff'}
                          oninput={(e) => { activeCellClip!.solidColor = (e.currentTarget as HTMLInputElement).value; }}
                        />
                        <b>{activeCellClip.solidColor ?? '#c04bff'}</b>
                      </div>
                    {/if}
                  </div>
                {/if}
                <div class="selection-actions">
                  {#if selectedItem && !selectedItem.is_dir}
                    <button class="btn-primary small" onclick={assignSelectedToCell}>Asignar a celda activa</button>
                    {#if selectedItem.kind === 'video'}
                      <button class="pill" onclick={() => { convertPath = selectedItem?.path ?? null; convertOutput = null; panel = 'convert'; }}>
                        Convertir a DXV3
                      </button>
                    {/if}
                  {:else if activeCellClip && activeCell}
                    <button class="btn-primary small" onclick={() => triggerCell(activeCell!.layer, activeCell!.column)}>
                      Lanzar clip en esta capa
                    </button>
                    <button class="pill ghost" onclick={() => clearCell(activeCell!.layer, activeCell!.column)}>
                      Quitar de la celda
                    </button>
                  {:else if selectedItem?.is_dir}
                    <button class="pill" onclick={() => openDir(selectedItem?.path ?? null)}>Abrir carpeta seleccionada</button>
                  {:else}
                    <p class="hint">Selecciona o arrastra un medio a una celda de la matriz.</p>
                  {/if}
                </div>
              {:else if inspectorTab === 'layer' && activeLayer && activeCell}
                {@const li = activeCell.layer}
                {@const canvasW = Math.max(1, settings.work_size[0] || 1280)}
                {@const canvasH = Math.max(1, settings.work_size[1] || 720)}
                <div class="arena-sliders">
                  <div class="arena-section-head">
                    <span>Transformación · {activeLayer.name}</span>
                    <button class="mini-pill" onclick={() => resetLayerTransform(li)}>Reset</button>
                  </div>
                  <div class="px-grid-2">
                    <label class="px-num">
                      <span>Pos X (px)</span>
                      <input
                        type="number"
                        step="4"
                        value={Math.round(activeLayer.transform.x * canvasW * 0.5)}
                        oninput={(e) => {
                          const px = Number((e.currentTarget as HTMLInputElement).value) || 0;
                          activeLayer.transform.x = Math.min(1, Math.max(-1, px / (canvasW * 0.5)));
                        }}
                      />
                    </label>
                    <label class="px-num">
                      <span>Pos Y (px)</span>
                      <input
                        type="number"
                        step="4"
                        value={Math.round(activeLayer.transform.y * canvasH * 0.5)}
                        oninput={(e) => {
                          const px = Number((e.currentTarget as HTMLInputElement).value) || 0;
                          activeLayer.transform.y = Math.min(1, Math.max(-1, px / (canvasH * 0.5)));
                        }}
                      />
                    </label>
                    <label class="px-num">
                      <span>Ancho (px)</span>
                      <input
                        type="number"
                        min="64"
                        max="7680"
                        step="10"
                        value={Math.round(activeLayer.transform.scale * canvasW)}
                        oninput={(e) => {
                          const px = Number((e.currentTarget as HTMLInputElement).value) || canvasW;
                          activeLayer.transform.scale = Math.min(4, Math.max(0.1, px / canvasW));
                        }}
                      />
                    </label>
                    <label class="px-num">
                      <span>Alto (px)</span>
                      <input
                        type="number"
                        min="64"
                        max="4320"
                        step="10"
                        value={Math.round(activeLayer.transform.scale * canvasH)}
                        oninput={(e) => {
                          const px = Number((e.currentTarget as HTMLInputElement).value) || canvasH;
                          activeLayer.transform.scale = Math.min(4, Math.max(0.1, px / canvasH));
                        }}
                      />
                    </label>
                  </div>
                  <div class="arena-slider-row">
                    <span>Escala</span>
                    <input type="range" min="0.1" max="3" step="0.02" bind:value={activeLayer.transform.scale} />
                    <b>{Math.round(activeLayer.transform.scale * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Pos X</span>
                    <input type="range" min="-1" max="1" step="0.01" bind:value={activeLayer.transform.x} />
                    <b>{Math.round(activeLayer.transform.x * canvasW * 0.5)}px</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Pos Y</span>
                    <input type="range" min="-1" max="1" step="0.01" bind:value={activeLayer.transform.y} />
                    <b>{Math.round(activeLayer.transform.y * canvasH * 0.5)}px</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Rotación</span>
                    <input type="range" min="-180" max="180" step="1" bind:value={activeLayer.transform.rotation} />
                    <b>{Math.round(activeLayer.transform.rotation)}°</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Transición</span>
                    <input
                      type="range"
                      min="0"
                      max="3"
                      step="0.05"
                      value={activeLayer.transitionDuration ?? 0.25}
                      oninput={(e) => { activeLayer!.transitionDuration = Number((e.currentTarget as HTMLInputElement).value); }}
                    />
                    <b>{(activeLayer.transitionDuration ?? 0.25).toFixed(2)}s</b>
                  </div>
                  <div class="arena-section-head">
                    <span>Lienzo del proyecto (px)</span>
                  </div>
                  <div class="px-grid-2">
                    <label class="px-num">
                      <span>Lienzo An</span>
                      <input type="number" min="320" max="7680" step="10" bind:value={settings.work_size[0]} />
                    </label>
                    <label class="px-num">
                      <span>Lienzo Al</span>
                      <input type="number" min="180" max="4320" step="10" bind:value={settings.work_size[1]} />
                    </label>
                  </div>
                </div>
              {:else if inspectorTab === 'fx' && activeLayer && activeCell}
                {@const li = activeCell.layer}
                {@const fx = getLayerFx(li)}
                <div class="arena-sliders fx-rack-scroll">
                  <div class="arena-section-head">
                    <span>Efectos · {activeLayer.name}</span>
                    <button class="mini-pill" onclick={() => resetLayerFx(li)}>Limpiar</button>
                  </div>
                  <div class="fx-presets-row">
                    <button class="mini-pill" onclick={() => applyFxPreset(li, 'strobe')}>Strobo</button>
                    <button class="mini-pill" onclick={() => applyFxPreset(li, 'glitch')}>Glitch</button>
                    <button class="mini-pill" onclick={() => applyFxPreset(li, 'neon')}>Neón</button>
                    <button class="mini-pill" onclick={() => applyFxPreset(li, 'bw')}>B&amp;N</button>
                  </div>

                  <div class="fx-sub-title">VJ / Ritmo y Escena</div>
                  <div class="arena-slider-row">
                    <span>Strobo</span>
                    <input type="range" min="0" max="1" step="0.02" value={fx.strobe} oninput={(e) => updateLayerFx(li, { strobe: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{Math.round(fx.strobe * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Glitch RGB</span>
                    <input type="range" min="0" max="1" step="0.02" value={fx.glitch} oninput={(e) => updateLayerFx(li, { glitch: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{Math.round(fx.glitch * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Latido BPM</span>
                    <input type="range" min="0" max="1" step="0.02" value={fx.zoomPulse} oninput={(e) => updateLayerFx(li, { zoomPulse: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{Math.round(fx.zoomPulse * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Borde Neón</span>
                    <input type="range" min="0" max="1" step="0.02" value={fx.border} oninput={(e) => updateLayerFx(li, { border: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <input
                      class="fx-color-dot"
                      type="color"
                      value={fx.borderColor}
                      oninput={(e) => updateLayerFx(li, { borderColor: (e.currentTarget as HTMLInputElement).value })}
                      title="Color del borde neón"
                    />
                  </div>
                  <div class="arena-slider-row">
                    <span>Scanlines</span>
                    <input type="range" min="0" max="1" step="0.02" value={fx.scanlines} oninput={(e) => updateLayerFx(li, { scanlines: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{Math.round(fx.scanlines * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Viñeta</span>
                    <input type="range" min="0" max="1" step="0.02" value={fx.vignette} oninput={(e) => updateLayerFx(li, { vignette: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{Math.round(fx.vignette * 100)}%</b>
                  </div>
                  <div class="fx-toggle-row">
                    <button
                      class="mini-pill"
                      class:active={fx.mirrorX}
                      onclick={() => updateLayerFx(li, { mirrorX: !fx.mirrorX })}
                    >Espejo H ⇄</button>
                    <button
                      class="mini-pill"
                      class:active={fx.mirrorY}
                      onclick={() => updateLayerFx(li, { mirrorY: !fx.mirrorY })}
                    >Espejo V ⇅</button>
                  </div>

                  <div class="fx-sub-title">Color y Óptica</div>
                  <div class="arena-slider-row">
                    <span>Brillo</span>
                    <input type="range" min="0" max="2" step="0.02" value={fx.brightness} oninput={(e) => updateLayerFx(li, { brightness: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{Math.round(fx.brightness * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Contraste</span>
                    <input type="range" min="0" max="2.5" step="0.02" value={fx.contrast} oninput={(e) => updateLayerFx(li, { contrast: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{Math.round(fx.contrast * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Saturación</span>
                    <input type="range" min="0" max="2.5" step="0.02" value={fx.saturation} oninput={(e) => updateLayerFx(li, { saturation: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{Math.round(fx.saturation * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Matiz</span>
                    <input type="range" min="-180" max="180" step="1" value={fx.hue} oninput={(e) => updateLayerFx(li, { hue: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{Math.round(fx.hue)}°</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>B&amp;N</span>
                    <input type="range" min="0" max="1" step="0.05" value={fx.grayscale} oninput={(e) => updateLayerFx(li, { grayscale: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{Math.round(fx.grayscale * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Sepia</span>
                    <input type="range" min="0" max="1" step="0.05" value={fx.sepia} oninput={(e) => updateLayerFx(li, { sepia: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{Math.round(fx.sepia * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Desenfoque</span>
                    <input type="range" min="0" max="16" step="0.2" value={fx.blur} oninput={(e) => updateLayerFx(li, { blur: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{fx.blur.toFixed(1)}px</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Invertir</span>
                    <input type="range" min="0" max="1" step="0.05" value={fx.invert} oninput={(e) => updateLayerFx(li, { invert: Number((e.currentTarget as HTMLInputElement).value) })} />
                    <b>{Math.round(fx.invert * 100)}%</b>
                  </div>
                </div>
              {:else if inspectorTab === 'comp'}
                <div class="arena-sliders fx-rack-scroll">
                  <div class="arena-section-head">
                    <span>Composición Master FX</span>
                    <button class="mini-pill" onclick={() => { masterFx = defaultMasterFx(); showToast('Master FX reiniciados'); }}>Reset</button>
                  </div>
                  <div class="arena-slider-row">
                    <span>Brillo</span>
                    <input type="range" min="0.2" max="2" step="0.02" bind:value={masterFx.brightness} />
                    <b>{Math.round(masterFx.brightness * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Contraste</span>
                    <input type="range" min="0.2" max="2.5" step="0.02" bind:value={masterFx.contrast} />
                    <b>{Math.round(masterFx.contrast * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Saturación</span>
                    <input type="range" min="0" max="2.5" step="0.02" bind:value={masterFx.saturation} />
                    <b>{Math.round(masterFx.saturation * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Matiz</span>
                    <input type="range" min="-180" max="180" step="1" bind:value={masterFx.hue} />
                    <b>{Math.round(masterFx.hue)}°</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Invertir</span>
                    <input type="range" min="0" max="1" step="0.05" bind:value={masterFx.invert} />
                    <b>{Math.round(masterFx.invert * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Strobo Master</span>
                    <input type="range" min="0" max="1" step="0.02" bind:value={masterFx.strobe} />
                    <b>{Math.round(masterFx.strobe * 100)}%</b>
                  </div>

                  <div class="fx-sub-title">Audio-Reactivo FFT</div>
                  <div class="fx-toggle-row">
                    <button class="mini-pill" class:active={fftEnabled} onclick={() => void toggleAudioFft()}>
                      {fftEnabled ? 'Micrófono FFT ON' : 'Activar Audio FFT'}
                    </button>
                    <select class="blend-select" bind:value={masterFx.fftBand} title="Banda de frecuencia FFT">
                      <option value="low">Graves (Bass)</option>
                      <option value="mid">Medios (Mid)</option>
                      <option value="high">Agudos (High)</option>
                      <option value="all">Mezcla Total</option>
                    </select>
                  </div>
                  <div class="arena-slider-row">
                    <span>Ganancia FFT</span>
                    <input type="range" min="0.4" max="3" step="0.05" bind:value={fftGain} />
                    <b>{fftGain.toFixed(2)}×</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Latido Zoom</span>
                    <input type="range" min="0" max="1" step="0.02" bind:value={masterFx.fftScale} />
                    <b>{Math.round(masterFx.fftScale * 100)}%</b>
                  </div>
                  <div class="arena-slider-row">
                    <span>Flash Brillo</span>
                    <input type="range" min="0" max="1" step="0.02" bind:value={masterFx.fftBrightness} />
                    <b>{Math.round(masterFx.fftBrightness * 100)}%</b>
                  </div>
                </div>
              {/if}
            </div>

            {#if project}
              <div class="panel compact-stats">
                <div class="meta-row"><span>Proyecto</span><b>{project.name}</b></div>
                <div class="meta-row"><span>Resolución</span><b>{settings.work_size[0]}×{settings.work_size[1]}</b></div>
                <div class="meta-row"><span>Objetivo</span><b>{settings.target_fps} fps</b></div>
                <div class="meta-row"><span>Clips</span><b>{project.layers.reduce((n, l) => n + l.clips.filter(Boolean).length, 0)}</b></div>
              </div>
            {/if}
          </aside>
        </div>

        <!-- ================= Paneles deslizantes sobre el estudio ================= -->
        {#if panel}
          <div class="drawer-backdrop" onclick={(e) => { if (e.target === e.currentTarget) panel = null; }}>
            <aside class="drawer" class:mapping-drawer={panel === 'mapping' || panel === 'led' || panel === 'fx'}>
              <div class="drawer-head">
                <div>
                  <h2>
                    {panel === 'settings'
                      ? 'Ajustes'
                      : panel === 'mapping'
                        ? 'Mapeo de salida'
                        : panel === 'led'
                          ? 'Creador de Pantallas LED'
                          : panel === 'fx'
                            ? 'Consola de Efectos (FX por capa)'
                            : 'Convertidor DXV3'}
                  </h2>
                  <p>
                    {panel === 'settings'
                      ? 'Rendimiento, temas, conversión y rutas del programa.'
                      : panel === 'mapping'
                        ? 'Salidas, cortes (slices), capa por corte, carta de ajuste y perspectiva.'
                        : panel === 'led'
                          ? 'Diseña formas de pantallas LED con Pitch real, cabinets H/V, guía de patcheo y cortes automáticos.'
                          : panel === 'fx'
                            ? 'Controla los efectos en tiempo real de todas las capas simultáneamente.'
                            : 'Convierte vídeos a DXV3 para reproducirlos en GPU sin gastar CPU.'}
                  </p>
                </div>
                <button class="pill" onclick={() => (panel = null)}>Cerrar</button>
              </div>
              <div class="drawer-body">
                {#if panel === 'settings'}
                  <div class="panel inner-panel">
                    <div class="panel-title">Apariencia y tema</div>
                    <div class="theme-grid">
                      {#each THEMES as item (item.id)}
                        <button
                          class="theme-card"
                          class:active={theme === item.id}
                          onclick={() => applyTheme(item.id)}
                        >
                          <div class="theme-swatches">
                            {#each item.swatches as color, i (i)}
                              <span style={`background:${color}`}></span>
                            {/each}
                          </div>
                          <strong>{item.name}</strong>
                          <small>{item.subtitle}</small>
                        </button>
                      {/each}
                    </div>
                  </div>

                  <div class="panel inner-panel">
                    <div class="panel-title">Rendimiento</div>
                    <div class="settings-row">
                      <span>Resolución de trabajo</span>
                      <div class="seg">
                        {#each [[1280, 720], [1600, 900], [1920, 1080]] as size}
                          <button
                            class:active={settings.work_size[0] === size[0] && settings.work_size[1] === size[1]}
                            onclick={() => (settings.work_size = [size[0], size[1]])}
                          >
                            {size[0]}×{size[1]}
                          </button>
                        {/each}
                      </div>
                    </div>
                    <div class="settings-row">
                      <span>Fotogramas objetivo</span>
                      <div class="seg">
                        {#each [30, 60, 90] as fps}
                          <button class:active={settings.target_fps === fps} onclick={() => (settings.target_fps = fps)}>
                            {fps} fps
                          </button>
                        {/each}
                      </div>
                    </div>
                  </div>

                  <div class="panel inner-panel">
                    <div class="panel-title">Convertidor DXV3</div>
                    <div class="settings-row">
                      <span>Convertir automáticamente al importar</span>
                      <button class="toggle" class:on={settings.auto_dxv} onclick={() => (settings.auto_dxv = !settings.auto_dxv)} aria-label="Convertir automáticamente"></button>
                    </div>
                    <div class="settings-row">
                      <span>Altura objetivo</span>
                      <input class="num-input" type="number" min="0" max="2160" step="10" bind:value={settings.dxv_height} />
                    </div>
                    <p class="hint">La conversión se pausa durante la reproducción o grabación. 0 conserva el tamaño original.</p>
                  </div>

                  <div class="panel inner-panel">
                    <div class="panel-title">Rutas y diagnóstico</div>
                    <div class="meta-list">
                      <div class="meta-row"><span>Carpeta de datos</span><b title={boot?.data_dir}>{boot?.data_dir}</b></div>
                      <div class="meta-row"><span>ffmpeg</span><b>{boot?.ffmpeg_available ? 'Disponible' : 'No encontrado'}</b></div>
                      <div class="meta-row"><span>Versión</span><b>{boot?.version}</b></div>
                    </div>
                  </div>

                  <div class="panel inner-panel">
                    <div class="panel-title">Actualizaciones</div>
                    <div class="meta-list">
                      <div class="meta-row"><span>Versión instalada</span><b>v{boot?.version ?? '—'}</b></div>
                      <div class="meta-row">
                        <span>Estado</span>
                        <b>
                          {updateChecking
                            ? 'Buscando en GitHub…'
                            : updateAvailable
                              ? `Nueva versión v${updateAvailable.version}`
                              : updateError
                                ? 'No se pudo comprobar'
                                : 'Al día'}
                        </b>
                      </div>
                    </div>
                    <div class="actions-row" style="margin-top:10px">
                      <button class="pill" onclick={() => checkForUpdates(true)} disabled={updateChecking}>
                        {updateChecking ? 'Buscando…' : 'Buscar actualizaciones'}
                      </button>
                      {#if updateAvailable}
                        <button class="btn-primary small" onclick={openUpdateDownload}>Descargar v{updateAvailable.version}</button>
                      {/if}
                      <button class="pill ghost" onclick={openReleasePage}>Abrir GitHub</button>
                    </div>
                    <p class="hint">Las versiones nuevas se detectan en github.com/byKarpe/OSVJ usando etiquetas vX.Y.Z y te avisan al arrancar.</p>
                  </div>

                  <div class="actions-row">
                    <button class="btn-primary" onclick={persistSettings}>Guardar ajustes</button>
                  </div>
                {:else if panel === 'mapping'}
                  {#if project && activeOutput}
                    <div class="panel inner-panel map-toolbar">
                      <div class="map-output-row">
                        <div class="map-output-tabs">
                          {#each project.outputs as output, index (index)}
                            <button
                              class="map-output-tab"
                              class:active={project.selected_output === index}
                              onclick={() => selectOutput(index)}
                              title={output.name}
                            >
                              <b>{output.name || `Salida ${index + 1}`}</b>
                              <small>{output.width}×{output.height}</small>
                            </button>
                          {/each}
                        </div>
                        <div class="actions-row">
                          <button class="pill" onclick={addOutput}>Añadir salida</button>
                          <button class="pill ghost" onclick={duplicateOutput}>Duplicar</button>
                          <button class="pill ghost" onclick={removeOutput} disabled={project.outputs.length <= 1}>Quitar</button>
                        </div>
                      </div>
                      <div class="map-output-fields">
                        <label class="map-field">
                          <span>Nombre</span>
                          <input class="map-input wide" bind:value={activeOutput.name} />
                        </label>
                        <label class="map-field">
                          <span>Destino de vídeo</span>
                          <select
                            class="map-select"
                            value={activeOutput.monitor === null ? 'virtual' : String(activeOutput.monitor)}
                            onchange={(e) => {
                              const val = (e.currentTarget as HTMLSelectElement).value;
                              if (val === 'virtual') {
                                activeOutput.monitor = null;
                                selectedOutputMonitor = null;
                                outputFullscreen = false;
                              } else {
                                const idx = Number(val);
                                activeOutput.monitor = idx;
                                selectedOutputMonitor = idx;
                                const mon = monitors[idx];
                                if (mon) {
                                  activeOutput.width = mon.width;
                                  activeOutput.height = mon.height;
                                  outputWidthPx = mon.width;
                                  outputHeightPx = mon.height;
                                }
                                outputFullscreen = true;
                              }
                            }}
                          >
                            <option value="virtual">Salida Virtual (ventana)</option>
                            {#each monitors as mon (mon.index)}
                              <option value={String(mon.index)}>
                                HDMI / Pantalla {mon.index + 1}{mon.is_primary ? ' (Principal)' : ''} · {mon.width}×{mon.height}
                              </option>
                            {/each}
                          </select>
                        </label>
                        <label class="map-field">
                          <span>Ancho px</span>
                          <input class="num-input" type="number" min="64" max="7680" step="1" bind:value={activeOutput.width} />
                        </label>
                        <label class="map-field">
                          <span>Alto px</span>
                          <input class="num-input" type="number" min="64" max="7680" step="1" bind:value={activeOutput.height} />
                        </label>
                        <button class="pill ghost" onclick={() => void refreshMonitors()} title="Detectar pantallas HDMI / externas">
                          Detectar HDMI
                        </button>
                        <button
                          class="btn-primary small"
                          onclick={() => {
                            selectedOutputMonitor = activeOutput.monitor;
                            outputWidthPx = activeOutput.width;
                            outputHeightPx = activeOutput.height;
                            outputFullscreen = activeOutput.monitor !== null;
                            void toggleLiveOutput(true);
                          }}
                        >
                          {outputWindowOpen ? 'Reconectar salida' : 'Abrir salida en vivo'}
                        </button>
                        <label class="map-check">
                          <input type="checkbox" bind:checked={activeOutput.test_pattern} />
                          Carta de ajuste completa
                        </label>
                      </div>
                    </div>

                    <div class="mapping-layout">
                      <div class="panel inner-panel map-stage-wrap">
                        <div class="map-stage-head">
                          <div>
                            <div class="panel-title">Lienzo de salida</div>
                            <p class="hint tight">Arrastra cortes para moverlos · Shift+Clic selecciona varios cortes · Activa «Ver capa» para mover/escalar la capa entera.</p>
                          </div>
                          <div class="actions-row">
                            <label class="map-check compact">
                              <input type="checkbox" bind:checked={showLayerOverlay} />
                              Ver capa sobre cortes
                            </label>
                            {#if showLayerOverlay}
                              <select class="map-select compact" bind:value={overlayLayerIndex}>
                                {#each project.layers as layer, li (li)}
                                  <option value={li}>{layer.name}</option>
                                {/each}
                              </select>
                              <button
                                class="mini-pill"
                                onclick={() => resetLayerTransform(overlayLayerIndex)}
                                title="Centrar y restablecer escala de la capa"
                              >Centrar</button>
                            {/if}
                            <span class="chip purple">{activeOutput.slices.length} corte(s)</span>
                            <span class="chip">{activeOutput.width}×{activeOutput.height}</span>
                          </div>
                        </div>
                        <div class="map-stage">
                          <!-- svelte-ignore a11y_no_static_element_interactions -->
                          <div
                            class="map-canvas"
                            bind:this={mapCanvasEl}
                            onpointerdown={startCanvasMarquee}
                            style={`aspect-ratio: ${Math.max(activeOutput.width, 1)} / ${Math.max(activeOutput.height, 1)}`}
                          >
                            <MappedOutputCanvas
                              layers={compositeLayers}
                              {layerGroups}
                              outputConfig={activeOutput}
                              masterOpacity={project.master_opacity}
                              crossfader={project.crossfader}
                              {soloLayer}
                              playing={playing && appMode === 'studio'}
                              {blackout}
                              bpm={project.bpm}
                              reframeOverlayLayer={showLayerOverlay ? overlayLayerIndex : null}
                              isOutputWindow={false}
                            />
                            {#each activeOutput.slices as slice, index (index)}
                              {#if slice.enabled}
                                <div
                                  class="map-slice"
                                  class:selected={selectedSlices.includes(index)}
                                  class:test={activeOutput.test_pattern}
                                  style={`left:${(slice.dst[0] / Math.max(activeOutput.width, 1)) * 100}%;top:${(slice.dst[1] / Math.max(activeOutput.height, 1)) * 100}%;width:${(slice.dst[2] / Math.max(activeOutput.width, 1)) * 100}%;height:${(slice.dst[3] / Math.max(activeOutput.height, 1)) * 100}%;`}
                                  onpointerdown={(event) => startMapDrag(event, index, 'move')}
                                  role="button"
                                  tabindex="0"
                                  title={`${slice.name} · ${Math.round(slice.dst[0])},${Math.round(slice.dst[1])} · ${Math.round(slice.dst[2])}×${Math.round(slice.dst[3])} · Shift+Clic para selección múltiple`}
                                >
                                  <span class="map-slice-tag">{index + 1}. {slice.name || `Corte ${index + 1}`}</span>
                                  {#if selectedSlice === index && selectedSlices.length === 1}
                                    <span
                                      class="map-resize-handle"
                                      onpointerdown={(event) => { event.stopPropagation(); startMapDrag(event, index, 'resize'); }}
                                      title="Redimensionar"
                                    ></span>
                                  {/if}
                                </div>
                              {/if}
                            {/each}
                            {#if showLayerOverlay && project.layers[overlayLayerIndex]}
                              {@const ovLayer = project.layers[overlayLayerIndex]}
                              {@const ovW = ovLayer.transform.scale * 100}
                              {@const ovH = ovLayer.transform.scale * 100}
                              {@const ovLeft = 50 + ovLayer.transform.x * 50 - ovW / 2}
                              {@const ovTop = 50 + ovLayer.transform.y * 50 - ovH / 2}
                              <!-- svelte-ignore a11y_no_static_element_interactions -->
                              <div
                                class="map-layer-overlay"
                                style={`left:${ovLeft}%;top:${ovTop}%;width:${ovW}%;height:${ovH}%;transform:rotate(${ovLayer.transform.rotation}deg);`}
                                onpointerdown={(e) => startLayerOverlayDrag(e, 'move')}
                                title={`Arrastra para mover ${ovLayer.name} sobre los cortes`}
                              >
                                <span class="map-layer-badge">
                                  {ovLayer.name} · Escala {Math.round(ovLayer.transform.scale * 100)}%
                                </span>
                                <span
                                  class="map-resize-handle layer-handle"
                                  onpointerdown={(e) => startLayerOverlayDrag(e, 'resize')}
                                  title="Arrastra para agrandar o achicar la capa"
                                ></span>
                              </div>
                            {/if}
                            {#if marquee}
                              <div
                                class="map-marquee"
                                style={`left:${Math.min(marquee.x1, marquee.x2)}%;top:${Math.min(marquee.y1, marquee.y2)}%;width:${Math.abs(marquee.x2 - marquee.x1)}%;height:${Math.abs(marquee.y2 - marquee.y1)}%;`}
                              ></div>
                            {/if}
                            {#if activeOutput.slices.filter((slice) => slice.enabled).length === 0}
                              <div class="map-empty-overlay">Activa o añade un corte</div>
                            {/if}
                          </div>
                        </div>
                        <div class="map-stage-foot">
                          <span class="hint tight">Los cortes desactivados no se dibujan en la salida.</span>
                          <div class="actions-row">
                            <button class="pill" onclick={() => addSlice(false)}>Añadir corte</button>
                            <button class="pill" onclick={() => addSlice(true)}>Corte a pantalla completa</button>
                          </div>
                        </div>
                      </div>

                      <div class="map-side">
                        <div class="panel inner-panel map-slices-panel">
                          <div class="panel-title">
                            <span>Cortes ({activeOutput.slices.length})</span>
                            <button class="mini-pill" onclick={selectAllSlices} title="Seleccionar todos los cortes">Todos</button>
                          </div>
                          <div class="map-slice-list">
                            {#each activeOutput.slices as slice, index (index)}
                              <div class="map-slice-row" class:active={selectedSlices.includes(index)}>
                                <button
                                  class="toggle small"
                                  class:on={slice.enabled}
                                  onclick={() => (slice.enabled = !slice.enabled)}
                                  aria-label="Activar corte"
                                ></button>
                                <button class="map-slice-name" onclick={(e) => selectSliceIndex(index, e)} title={`${slice.name} · Shift+Clic para seleccionar varios`}>
                                  <b>{index + 1}. {slice.name || `Corte ${index + 1}`}</b>
                                  <small>{Math.round(slice.dst[2])}×{Math.round(slice.dst[3])} px · {slice.sourceLayer && slice.sourceLayer !== 'composition' ? slice.sourceLayer : 'Comp'}{slice.rotation ? ` · ${slice.rotation}°` : ''}</small>
                                </button>
                                <button class="mini-btn" onclick={() => rotateSliceBy(index, 90)} title={`Girar corte 90° (actual: ${slice.rotation ?? 0}°)`}>↻</button>
                                <button class="mini-btn danger" onclick={() => removeSlice(index)} title="Eliminar corte">×</button>
                              </div>
                            {/each}
                            {#if activeOutput.slices.length === 0}
                              <p class="hint">No hay cortes. Añade uno para empezar a mapear.</p>
                            {/if}
                          </div>
                          <div class="actions-row">
                            <button class="pill ghost" onclick={duplicateSlice} disabled={!activeSlice}>Duplicar corte</button>
                          </div>
                        </div>

                        {#if selectedSlices.length > 1}
                          <div class="panel inner-panel bulk-slice-panel">
                            <div class="map-inspector-head">
                              <div class="panel-title">Edición masiva · {selectedSlices.length} cortes</div>
                              <button class="pill ghost" onclick={() => (selectedSlices = [selectedSlice])}>Solo 1</button>
                            </div>
                            <label class="map-field">
                              <span>Cambiar entrada de vídeo (Capa / Grupo) para los {selectedSlices.length} cortes</span>
                              <select
                                class="map-select"
                                onchange={(e) => bulkSetSliceSource((e.currentTarget as HTMLSelectElement).value)}
                              >
                                <option value="">— Elegir fuente masiva —</option>
                                <option value="composition">Composición completa</option>
                                <option value="group:A">Grupo Bus A</option>
                                <option value="group:B">Grupo Bus B</option>
                                {#each layerGroups as grp (grp.id)}
                                  <option value={`grp:${grp.id}`}>Grupo: {grp.name}</option>
                                {/each}
                                {#each project.layers as layer, li (li)}
                                  <option value={`layer:${li}`}>Solo {layer.name} (Capa {li + 1})</option>
                                {/each}
                                {#if project.layers.length >= 2}
                                  <option value="layers:0,1">Grupo: Capa 1 + Capa 2</option>
                                {/if}
                                {#if project.layers.length >= 4}
                                  <option value="layers:2,3">Grupo: Capa 3 + Capa 4</option>
                                {/if}
                              </select>
                            </label>
                            <div class="map-slider-row" style="margin-top:6px;">
                              <span>Opacidad</span>
                              <input type="range" min="0" max="1" step="0.02" value="1" oninput={(e) => bulkSetSliceOpacity(Number((e.currentTarget as HTMLInputElement).value))} />
                            </div>
                            <div class="actions-row" style="margin-top:6px;">
                              <button class="mini-pill" onclick={() => bulkRotateSlices(90)}>↻ Girar +90°</button>
                              <button class="mini-pill" onclick={() => bulkSetSliceEnabled(true)}>Activar todos</button>
                              <button class="mini-pill" onclick={() => bulkSetSliceEnabled(false)}>Ocultar todos</button>
                              <button class="mini-pill" onclick={removeSelectedSlices}>Eliminar ({selectedSlices.length})</button>
                            </div>
                          </div>
                        {/if}

                        {#if activeSlice}
                          <div class="panel inner-panel map-inspector">
                            <div class="map-inspector-head">
                              <div class="panel-title">Corte {selectedSlice + 1} de {activeOutput.slices.length}</div>
                              <button class="pill ghost" onclick={() => removeSlice(selectedSlice)}>Eliminar</button>
                            </div>

                            <div class="map-inspector-grid">
                              <label class="map-field">
                                <span>Nombre</span>
                                <input class="map-input" bind:value={activeSlice.name} />
                              </label>
                              <label class="map-check">
                                <input type="checkbox" bind:checked={activeSlice.enabled} />
                                Visible
                              </label>
                            </div>

                            <label class="map-field" style="margin-top:6px;">
                              <span>Fuente del corte (Capa / Grupo)</span>
                              <select
                                class="map-select"
                                value={activeSlice.sourceLayer ?? 'composition'}
                                onchange={(e) => {
                                  if (activeSlice) activeSlice.sourceLayer = (e.currentTarget as HTMLSelectElement).value;
                                }}
                              >
                                <option value="composition">Composición completa (todas las capas)</option>
                                <option value="group:A">Grupo Bus A (Crossfader A)</option>
                                <option value="group:B">Grupo Bus B (Crossfader B)</option>
                                {#each layerGroups as grp (grp.id)}
                                  <option value={`grp:${grp.id}`}>Grupo: {grp.name}</option>
                                {/each}
                                {#each project.layers as layer, li (li)}
                                  <option value={`layer:${li}`}>Solo {layer.name} (Capa {li + 1})</option>
                                {/each}
                                {#if project.layers.length >= 2}
                                  <option value="layers:0,1">Grupo: Capa 1 + Capa 2</option>
                                {/if}
                                {#if project.layers.length >= 4}
                                  <option value="layers:2,3">Grupo: Capa 3 + Capa 4</option>
                                {/if}
                              </select>
                            </label>

                            <div class="map-section-title">Origen (0–1)</div>
                            <div class="map-grid-4">
                              <label class="map-num"><span>X</span><input type="number" step="0.005" min="0" max="1" bind:value={activeSlice.src[0]} /></label>
                              <label class="map-num"><span>Y</span><input type="number" step="0.005" min="0" max="1" bind:value={activeSlice.src[1]} /></label>
                              <label class="map-num"><span>An</span><input type="number" step="0.005" min="0.01" max="1" bind:value={activeSlice.src[2]} /></label>
                              <label class="map-num"><span>Al</span><input type="number" step="0.005" min="0.01" max="1" bind:value={activeSlice.src[3]} /></label>
                            </div>

                            <div class="map-section-title">Destino (píxeles)</div>
                            <div class="map-grid-4">
                              <label class="map-num"><span>X</span><input type="number" step="1" min="-8192" max="8192" bind:value={activeSlice.dst[0]} /></label>
                              <label class="map-num"><span>Y</span><input type="number" step="1" min="-8192" max="8192" bind:value={activeSlice.dst[1]} /></label>
                              <label class="map-num"><span>An</span><input type="number" step="1" min="8" max="8192" bind:value={activeSlice.dst[2]} /></label>
                              <label class="map-num"><span>Al</span><input type="number" step="1" min="8" max="8192" bind:value={activeSlice.dst[3]} /></label>
                            </div>

                            <div class="map-slider-row">
                              <span>Rotar corte</span>
                              <div class="actions-row" style="gap:5px;">
                                <button class="mini-pill" onclick={() => rotateSliceBy(selectedSlice, 90)}>↻ +90°</button>
                                <button class="mini-pill" onclick={() => rotateSliceBy(selectedSlice, -90)}>↺ -90°</button>
                                <button class="mini-pill" onclick={() => { if (activeSlice) activeSlice.rotation = 0; }}>0°</button>
                              </div>
                              <b>{activeSlice.rotation ?? 0}°</b>
                            </div>

                            <div class="map-slider-row">
                              <span>Opacidad</span>
                              <input type="range" min="0" max="1" step="0.01" bind:value={activeSlice.opacity} />
                              <b>{Math.round(activeSlice.opacity * 100)}%</b>
                            </div>
                            <div class="map-slider-row">
                              <span>Suavizado</span>
                              <input type="range" min="0" max="0.5" step="0.01" bind:value={activeSlice.softness} />
                              <b>{activeSlice.softness.toFixed(2)}</b>
                            </div>

                            <div class="map-inspector-grid">
                              <label class="map-field">
                                <span>Forma</span>
                                <select class="map-select" bind:value={activeSlice.shape}>
                                  <option value="rect">Rectángulo</option>
                                  <option value="ellipse">Elipse</option>
                                </select>
                              </label>
                              {#if activeSlice.shape === 'rect'}
                                <div class="map-slider-row compact">
                                  <span>Redondeo</span>
                                  <input type="range" min="0" max="0.5" step="0.01" bind:value={activeSlice.corner} />
                                  <b>{activeSlice.corner.toFixed(2)}</b>
                                </div>
                              {/if}
                            </div>

                            <div class="map-section-title">Perspectiva (esquinas)</div>
                            <div class="map-corners">
                              {#each warpCorners as corner (corner.offset)}
                                <div class="map-corner-row">
                                  <span>{corner.label}</span>
                                  <input type="number" step="0.002" min="-0.5" max="0.5" bind:value={activeSlice.warp[corner.offset]} title="Desplazamiento X" />
                                  <input type="number" step="0.002" min="-0.5" max="0.5" bind:value={activeSlice.warp[corner.offset + 1]} title="Desplazamiento Y" />
                                </div>
                              {/each}
                            </div>
                            <div class="actions-row">
                              <button class="pill ghost" onclick={() => activeSlice && resetWarp(activeSlice)}>Reiniciar esquinas</button>
                              <button class="pill ghost" onclick={() => activeSlice && fillSlice(activeSlice)}>Llenar lienzo</button>
                              <button class="pill ghost" onclick={() => activeSlice && centerSlice(activeSlice)}>Centrar</button>
                              <button class="pill ghost" onclick={() => activeSlice && fitSlice16x9(activeSlice)}>Cuadrar 16:9</button>
                            </div>
                            <p class="hint">Consejo: añade un corte por proyector o pantalla y colócalos en el lienzo. La vista previa usa el mismo motor de mapeo que la salida.</p>
                          </div>
                        {/if}
                      </div>
                    </div>
                  {:else}
                    <div class="empty-state" style="margin: 30px;">
                      <strong>No hay proyecto cargado</strong>
                      <span>Guarda o abre un proyecto para editar sus salidas.</span>
                    </div>
                  {/if}
                {:else if panel === 'led'}
                  <LedWallBuilder onApplyToMapping={applyLedMapping} />
                {:else if panel === 'fx'}
                  {#if project}
                    <div class="fx-deck-grid">
                      {#each project.layers as layer, li (li)}
                        {@const fx = getLayerFx(li)}
                        <div class="panel inner-panel fx-deck-card">
                          <div class="arena-section-head">
                            <strong>{layer.name} {hasActiveFx(li) ? '· FX ON' : ''}</strong>
                            <button class="mini-pill" onclick={() => resetLayerFx(li)}>Limpiar</button>
                          </div>
                          <div class="fx-presets-row">
                            <button class="mini-pill" onclick={() => applyFxPreset(li, 'strobe')}>Strobo</button>
                            <button class="mini-pill" onclick={() => applyFxPreset(li, 'glitch')}>Glitch</button>
                            <button class="mini-pill" onclick={() => applyFxPreset(li, 'neon')}>Neón</button>
                            <button class="mini-pill" onclick={() => applyFxPreset(li, 'bw')}>B&amp;N</button>
                          </div>
                          <div class="arena-sliders">
                            <div class="arena-slider-row">
                              <span>Strobo</span>
                              <input type="range" min="0" max="1" step="0.02" value={fx.strobe} oninput={(e) => updateLayerFx(li, { strobe: Number((e.currentTarget as HTMLInputElement).value) })} />
                              <b>{Math.round(fx.strobe * 100)}%</b>
                            </div>
                            <div class="arena-slider-row">
                              <span>Glitch RGB</span>
                              <input type="range" min="0" max="1" step="0.02" value={fx.glitch} oninput={(e) => updateLayerFx(li, { glitch: Number((e.currentTarget as HTMLInputElement).value) })} />
                              <b>{Math.round(fx.glitch * 100)}%</b>
                            </div>
                            <div class="arena-slider-row">
                              <span>Latido BPM</span>
                              <input type="range" min="0" max="1" step="0.02" value={fx.zoomPulse} oninput={(e) => updateLayerFx(li, { zoomPulse: Number((e.currentTarget as HTMLInputElement).value) })} />
                              <b>{Math.round(fx.zoomPulse * 100)}%</b>
                            </div>
                            <div class="arena-slider-row">
                              <span>Borde Neón</span>
                              <input type="range" min="0" max="1" step="0.02" value={fx.border} oninput={(e) => updateLayerFx(li, { border: Number((e.currentTarget as HTMLInputElement).value) })} />
                              <input class="fx-color-dot" type="color" value={fx.borderColor} oninput={(e) => updateLayerFx(li, { borderColor: (e.currentTarget as HTMLInputElement).value })} />
                            </div>
                            <div class="arena-slider-row">
                              <span>Scanlines</span>
                              <input type="range" min="0" max="1" step="0.02" value={fx.scanlines} oninput={(e) => updateLayerFx(li, { scanlines: Number((e.currentTarget as HTMLInputElement).value) })} />
                              <b>{Math.round(fx.scanlines * 100)}%</b>
                            </div>
                            <div class="arena-slider-row">
                              <span>Viñeta</span>
                              <input type="range" min="0" max="1" step="0.02" value={fx.vignette} oninput={(e) => updateLayerFx(li, { vignette: Number((e.currentTarget as HTMLInputElement).value) })} />
                              <b>{Math.round(fx.vignette * 100)}%</b>
                            </div>
                            <div class="arena-slider-row">
                              <span>Brillo</span>
                              <input type="range" min="0" max="2" step="0.02" value={fx.brightness} oninput={(e) => updateLayerFx(li, { brightness: Number((e.currentTarget as HTMLInputElement).value) })} />
                              <b>{Math.round(fx.brightness * 100)}%</b>
                            </div>
                            <div class="arena-slider-row">
                              <span>Contraste</span>
                              <input type="range" min="0" max="2.5" step="0.02" value={fx.contrast} oninput={(e) => updateLayerFx(li, { contrast: Number((e.currentTarget as HTMLInputElement).value) })} />
                              <b>{Math.round(fx.contrast * 100)}%</b>
                            </div>
                            <div class="arena-slider-row">
                              <span>Saturación</span>
                              <input type="range" min="0" max="2.5" step="0.02" value={fx.saturation} oninput={(e) => updateLayerFx(li, { saturation: Number((e.currentTarget as HTMLInputElement).value) })} />
                              <b>{Math.round(fx.saturation * 100)}%</b>
                            </div>
                            <div class="arena-slider-row">
                              <span>Matiz</span>
                              <input type="range" min="-180" max="180" step="1" value={fx.hue} oninput={(e) => updateLayerFx(li, { hue: Number((e.currentTarget as HTMLInputElement).value) })} />
                              <b>{Math.round(fx.hue)}°</b>
                            </div>
                            <div class="arena-slider-row">
                              <span>Desenfoque</span>
                              <input type="range" min="0" max="16" step="0.2" value={fx.blur} oninput={(e) => updateLayerFx(li, { blur: Number((e.currentTarget as HTMLInputElement).value) })} />
                              <b>{fx.blur.toFixed(1)}px</b>
                            </div>
                            <div class="arena-slider-row">
                              <span>Invertir</span>
                              <input type="range" min="0" max="1" step="0.05" value={fx.invert} oninput={(e) => updateLayerFx(li, { invert: Number((e.currentTarget as HTMLInputElement).value) })} />
                              <b>{Math.round(fx.invert * 100)}%</b>
                            </div>
                            <div class="fx-toggle-row">
                              <button class="mini-pill" class:active={fx.mirrorX} onclick={() => updateLayerFx(li, { mirrorX: !fx.mirrorX })}>Espejo H ⇄</button>
                              <button class="mini-pill" class:active={fx.mirrorY} onclick={() => updateLayerFx(li, { mirrorY: !fx.mirrorY })}>Espejo V ⇅</button>
                            </div>
                          </div>
                        </div>
                      {/each}
                    </div>
                  {/if}
                {:else}
                  <div class="panel inner-panel">
                    <div class="drop-zone">
                      <svg viewBox="0 0 24 24" width="34" height="34" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">{@html icons.convert}</svg>
                      <strong>{convertPath ? convertPath.split(/[\\/]/).pop() : 'Elige un vídeo para convertir'}</strong>
                      {#if convertPath}
                        <span class="path-pill">{convertPath}</span>
                      {:else}
                        <span>MP4, MOV, MKV, AVI, WebM…</span>
                      {/if}
                      <div class="actions-row">
                        <button class="pill" onclick={chooseVideo}>Elegir vídeo…</button>
                        <button
                          class="btn-primary"
                          onclick={() => { convertFrames = 0; convertTotalFrames = 0; convertPercent = 0; convertFpsSpeed = 0; convertDone = false; void runConvert(); }}
                          disabled={!convertPath || convertBusy}
                        >
                          {#if convertBusy}<span class="spinner"></span> Convirtiendo…{:else}Convertir a DXV3{/if}
                        </button>
                      </div>
                      {#if convertBusy || convertDone}
                        <div class="convert-progress-wrap">
                          <div class="convert-progress-head">
                            <span>
                              {convertDone ? 'Conversión completada' : (convertBackend || 'Codificando DXV3…')}
                              {convertFpsSpeed > 1 && !convertDone ? ` · ${Math.round(convertFpsSpeed)} fps` : ''}
                            </span>
                            <b>
                              {convertTotalFrames > 0
                                ? `${convertFrames} / ${convertTotalFrames} (${Math.round(convertPercent)}%)`
                                : `${convertFrames} fotograma(s)${convertDone ? ' · 100%' : ''}`}
                            </b>
                          </div>
                          <div class="convert-progress-bar">
                            <div
                              class="convert-progress-fill"
                              class:indeterminate={convertBusy && !convertDone && convertTotalFrames === 0}
                              style={`width:${convertDone ? 100 : convertTotalFrames > 0 ? Math.max(4, Math.min(99, convertPercent)) : Math.min(95, Math.max(8, (convertFrames % 600) / 6))}%`}
                            ></div>
                          </div>
                        </div>
                      {/if}
                      {#if convertOutput}
                        <span class="chip green"><span class="dot"></span> {convertOutput}</span>
                      {/if}
                    </div>
                  </div>
                  <div class="panel inner-panel">
                    <div class="panel-title">Destino</div>
                    <div class="meta-list">
                      <div class="meta-row"><span>Altura</span><b>{settings.dxv_height || 'Original'}{settings.dxv_height ? ' px' : ''}</b></div>
                      <div class="meta-row"><span>Formato</span><b>DXV3 (.mov)</b></div>
                      <div class="meta-row"><span>ffmpeg</span><b>{boot?.ffmpeg_available ? 'Disponible' : 'No encontrado'}</b></div>
                    </div>
                  </div>
                {/if}
              </div>
            </aside>
          </div>
        {/if}
      {/if}

      <footer class="resource-bar">
        <span class="res-status" title={statusLabel}><span class="dot green"></span>{statusLabel}</span>
        {#if batchProgress?.active}
          <button class="chip purple" onclick={() => (batchModalHidden = false)} title="Ver progreso de conversión DXV3">
            DXV3 {batchProgress.done}/{batchProgress.total}
          </button>
        {/if}
        <span class="res-spacer"></span>
        <span class="res-item">
          CPU
          <b>{Math.round(resource.cpu * 100)}%</b>
          <span class="res-meter"><i style={`width:${Math.round(resource.cpu * 100)}%`}></i></span>
        </span>
        <span class="res-item">
          RAM
          <b>{Math.round(resource.ram * 100)}%</b>
          <span class="res-meter ram"><i style={`width:${Math.round(resource.ram * 100)}%`}></i></span>
        </span>
        <span class="chip green"><span class="dot"></span> GPU</span>
        {#if boot}
          <span class="chip" class:green={boot.ffmpeg_available}>{boot.ffmpeg_available ? 'ffmpeg listo' : 'sin ffmpeg'}</span>
        {/if}
        <span class="chip purple">Objetivo {settings.target_fps} fps</span>
      </footer>
    </div>
  </div>
  {:else if appMode === 'lightshow'}
    <LightShow onSwitchMode={() => (showModeChooser = true)} />
  {/if}

  {#if showModeChooser}
    <div class="modal-backdrop mode-backdrop">
      <div class="mode-chooser-card">
        <div class="mode-chooser-head">
          <img class="mode-chooser-logo" src={logoFull} alt="OpenSource VJ byKarpe" draggable="false" />
          <div>
            <h2>¿Cómo querés trabajar?</h2>
            <p>Elegí el modo de esta sesión. Podés cambiar cuando quieras.</p>
          </div>
        </div>
        <div class="mode-options">
          <button class="mode-option" onclick={() => void chooseStudioMode()}>
            <div class="mode-option-glyph">VIDEO</div>
            <strong>Modo Estudio</strong>
            <span>Video en vivo, mapeo de pantallas, carta de ajuste, lanzador de clips, DXV3 y convertidor.</span>
            <small>Interfaz Tauri + Svelte</small>
          </button>
          <button class="mode-option lightshow" onclick={chooseLightShowMode}>
            <div class="mode-option-glyph">DMX</div>
            <strong>Modo LightShow</strong>
            <span>Universos DMX, parcheo de fixtures, pads de movimiento, colores/efectos, mezcla temporal y Art-Net.</span>
            <small>Consola de luces en vivo</small>
          </button>
        </div>
        {#if appMode !== 'chooser'}
          <button class="pill ghost" onclick={() => (showModeChooser = false)}>Volver a {appMode === 'lightshow' ? 'LightShow' : 'Estudio'}</button>
        {/if}
      </div>
    </div>
  {/if}
  {/if}

  {#if convertPrompt && appMode === 'studio'}
    <div class="modal-backdrop">
      <div class="modal-card">
        <div class="modal-icon">GPU</div>
        <h2>¿Convertir vídeos a DXV3?</h2>
        <p>
          Hay {convertPrompt.paths.length} vídeo(s) que no están en formato apto para GPU. Convertirlos a DXV3 libera CPU y
          evita tirones durante el directo.
        </p>
        <div class="modal-list">
          {#each convertPrompt.paths.slice(0, 5) as path (path)}
            <span class="path-pill">{path.split(/[\\/]/).pop()}</span>
          {/each}
          {#if convertPrompt.paths.length > 5}
            <span class="hint">y {convertPrompt.paths.length - 5} más…</span>
          {/if}
        </div>
        <div class="modal-actions">
          <button class="btn-primary" onclick={convertPromptNow}>Convertir a DXV3</button>
          <button class="pill" onclick={() => dismissConvertPrompt(false)}>Usar sin convertir</button>
          <button class="pill ghost" onclick={() => dismissConvertPrompt(true)}>No volver a preguntar</button>
        </div>
      </div>
    </div>
  {/if}

  {#if batchProgress?.active && !batchModalHidden && appMode === 'studio'}
    <div class="modal-backdrop">
      <div class="modal-card">
        <div class="spinner"></div>
        <h2>Convirtiendo a DXV3…</h2>
        <p>{batchProgress.done} de {batchProgress.total} · {batchProgress.current}</p>
        <div class="splash-progress">
          <i style={`width:${Math.round((batchProgress.done / Math.max(batchProgress.total, 1)) * 100)}%`}></i>
        </div>
        <p class="splash-note">La conversión sigue en segundo plano si sigues trabajando; el progreso queda en la barra inferior.</p>
        <div class="modal-actions">
          <button class="pill" onclick={() => (batchModalHidden = true)}>Seguir trabajando</button>
        </div>
      </div>
    </div>
  {/if}

  {#if updatePrompt && !convertPrompt && !batchProgress?.active && !showModeChooser && phase === 'ready'}
    <div class="modal-backdrop">
      <div class="modal-card update-card">
        <div class="modal-icon">↑</div>
        <h2>Nueva versión disponible</h2>
        <p>
          Hay una actualización de OSVJ publicada en GitHub: pasás de la v{boot?.version ?? '—'} a la
          v{updatePrompt.version}.
        </p>
        {#if updatePrompt.notes}
          <div class="update-notes">{updatePrompt.notes}</div>
        {/if}
        <div class="meta-list" style="width:100%">
          <div class="meta-row"><span>Versión actual</span><b>v{boot?.version ?? '—'}</b></div>
          <div class="meta-row"><span>Nueva versión</span><b>v{updatePrompt.version}</b></div>
          {#if updatePrompt.publishedAt}
            <div class="meta-row"><span>Publicada</span><b>{formatDate(updatePrompt.publishedAt)}</b></div>
          {/if}
        </div>
        <div class="modal-actions">
          <button class="btn-primary" onclick={openUpdateDownload}>Descargar v{updatePrompt.version}</button>
          <button class="pill" onclick={() => dismissUpdate(false)}>Más tarde</button>
          <button class="pill ghost" onclick={() => dismissUpdate(true)}>No avisar de esta versión</button>
        </div>
        <p class="hint">Se abrirá la página de descarga de GitHub en tu navegador.</p>
      </div>
    </div>
  {/if}

  {#if pointerDrag}
    <div
      class="drag-ghost"
      style={`left:${pointerDrag.x + 14}px;top:${pointerDrag.y + 12}px;`}
    >
      <span class="dot"></span>
      <b>{pointerDrag.item.name}</b>
      <small>{dropTargetCell ? `Capa ${dropTargetCell.layer + 1} · Col ${dropTargetCell.column + 1}` : 'Suelta en una celda'}</small>
    </div>
  {/if}

  {#if outputMenuOpen}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="modal-backdrop" onclick={(e) => { if (e.target === e.currentTarget) outputMenuOpen = false; }}>
      <div class="modal-card output-modal">
        <div class="output-pop-head" style="width:100%">
          <div>
            <h2 style="margin:0;font-size:17px;">Salidas de vídeo</h2>
            <p style="margin:3px 0 0;font-size:12px;color:var(--text-dim);">Elige una pantalla HDMI / externa o abre una Salida Virtual con resolución en PX.</p>
          </div>
          <button class="pill ghost" onclick={() => void refreshMonitors()}>Detectar HDMI</button>
        </div>

        <div class="output-dest-list" style="width:100%;max-height:220px;">
          <button
            class="output-dest"
            class:active={selectedOutputMonitor === null}
            onclick={() => { selectedOutputMonitor = null; outputFullscreen = false; }}
          >
            <b>Salida Virtual (ventana independiente)</b>
            <small>Ideal si no hay pantalla externa · {outputWidthPx}×{outputHeightPx} px</small>
          </button>
          {#each monitors as mon (mon.index)}
            <button
              class="output-dest"
              class:active={selectedOutputMonitor === mon.index}
              onclick={() => {
                selectedOutputMonitor = mon.index;
                outputWidthPx = mon.width;
                outputHeightPx = mon.height;
                outputFullscreen = true;
              }}
            >
              <b>HDMI / Pantalla {mon.index + 1}{mon.is_primary ? ' (Principal)' : ''}</b>
              <small>{mon.name} · {mon.width}×{mon.height} px · pos ({mon.x}, {mon.y})</small>
            </button>
          {/each}
        </div>

        <div class="output-px-row" style="width:100%">
          <label>
            <span>Ancho salida (px)</span>
            <input class="num-input" type="number" min="320" max="7680" step="10" bind:value={outputWidthPx} />
          </label>
          <label>
            <span>Alto salida (px)</span>
            <input class="num-input" type="number" min="180" max="4320" step="10" bind:value={outputHeightPx} />
          </label>
        </div>

        <div class="fx-presets-row" style="width:100%">
          <button class="mini-pill" onclick={() => { outputWidthPx = 1280; outputHeightPx = 720; }}>1280×720</button>
          <button class="mini-pill" onclick={() => { outputWidthPx = 1920; outputHeightPx = 1080; }}>1920×1080</button>
          <button class="mini-pill" onclick={() => { outputWidthPx = 3840; outputHeightPx = 2160; }}>4K</button>
          <button class="mini-pill" onclick={() => { outputWidthPx = 1080; outputHeightPx = 1920; }}>9:16 Vertical</button>
        </div>

        <label class="map-check compact" style="align-self:flex-start">
          <input type="checkbox" bind:checked={outputFullscreen} />
          Abrir en pantalla completa
        </label>

        <div class="modal-actions" style="width:100%;justify-content:flex-end;">
          <button class="pill ghost" onclick={() => (outputMenuOpen = false)}>Cancelar</button>
          {#if outputWindowOpen}
            <button class="pill" onclick={() => void toggleLiveOutput(false)}>Cerrar salida</button>
          {/if}
          <button class="btn-primary" onclick={() => void toggleLiveOutput(true)}>
            {outputWindowOpen ? 'Reconectar salida' : 'Conectar salida'}
          </button>
        </div>
      </div>
    </div>
  {/if}

  {#if replacePrompt && project}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="modal-backdrop" onclick={(e) => { if (e.target === e.currentTarget) replacePrompt = null; }}>
      <div class="modal-card">
        <h2>¿Reemplazar clip en la celda?</h2>
        <p>
          La celda <b>{project.layers[replacePrompt.layer]?.name ?? `Capa ${replacePrompt.layer + 1}`} · Col {replacePrompt.column + 1}</b> ya contiene «<b>{replacePrompt.existingName}</b>».
          ¿Quieres reemplazarlo por «<b>{replacePrompt.item.name}</b>»?
        </p>
        <div class="modal-actions">
          <button class="pill ghost" onclick={() => (replacePrompt = null)}>Cancelar</button>
          <button class="btn-primary" onclick={confirmReplaceClip}>Reemplazar clip</button>
        </div>
      </div>
    </div>
  {/if}

  {#if contextMenu && project}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="ctx-backdrop" onclick={() => (contextMenu = null)} oncontextmenu={(e) => { e.preventDefault(); contextMenu = null; }}>
      <div class="ctx-menu" style={`left:${contextMenu.x}px;top:${contextMenu.y}px;`} onclick={(e) => e.stopPropagation()}>
        <div class="ctx-head">
          {project.layers[contextMenu.layer]?.name ?? `Capa ${contextMenu.layer + 1}`}{contextMenu.column !== null ? ` · Col ${contextMenu.column + 1}` : ''}
        </div>
        {#if contextMenu.column !== null}
          {@const ctxClip = project.layers[contextMenu.layer]?.clips?.[contextMenu.column] ?? null}
          <button onclick={() => { selectCell(contextMenu!.layer, contextMenu!.column!); contextMenu = null; }}>Previsualizar en PREVIEW</button>
          <button onclick={() => { triggerCell(contextMenu!.layer, contextMenu!.column!); contextMenu = null; }}>Lanzar en EN VIVO</button>
          {#if ctxClip && ctxClip.kind === 'video' && ctxClip.path && !isMovVideo(ctxClip)}
            <button onclick={() => { convertClipPathNow(ctxClip.path!); contextMenu = null; }}>Convertir a DXV3 (GPU)…</button>
          {/if}
          {#if ctxClip}
            <button onclick={() => { ctxClip.triggerMode = ctxClip.triggerMode === 'piano' ? 'normal' : 'piano'; showToast(`Modo disparo: ${ctxClip.triggerMode === 'piano' ? 'Piano (Hold)' : 'Normal'}`); contextMenu = null; }}>
              Disparo: {ctxClip.triggerMode === 'piano' ? 'Cambiar a Normal' : 'Cambiar a Piano (Hold)'}
            </button>
            <button class="danger" onclick={() => { clearCell(contextMenu!.layer, contextMenu!.column!); contextMenu = null; }}>Quitar clip de la celda</button>
          {:else}
            <div class="menu-sep"></div>
            <button onclick={() => { createExternalInputSlot(contextMenu!.layer, contextMenu!.column!, 'capture'); contextMenu = null; }}>+ Slot Capturadora USB/HDMI</button>
            <button onclick={() => { createExternalInputSlot(contextMenu!.layer, contextMenu!.column!, 'mobile'); contextMenu = null; }}>+ Slot Cámara Móvil (iPhone/Android)</button>
            <button onclick={() => { createExternalInputSlot(contextMenu!.layer, contextMenu!.column!, 'ndi'); contextMenu = null; }}>+ Slot Entrada NDI</button>
            <button onclick={() => { createExternalInputSlot(contextMenu!.layer, contextMenu!.column!, 'stream'); contextMenu = null; }}>+ Slot Stream RTMP / RTSP</button>
          {/if}
          <div class="menu-sep"></div>
        {/if}
        <button onclick={() => { activeCell = { layer: contextMenu!.layer, column: contextMenu!.column ?? 0 }; inspectorTab = 'fx'; contextMenu = null; }}>Abrir efectos de capa (FX)</button>
        <button onclick={() => { activeCell = { layer: contextMenu!.layer, column: contextMenu!.column ?? 0 }; inspectorTab = 'layer'; contextMenu = null; }}>Transformación en PX</button>
        <button onclick={() => { clearLayer(contextMenu!.layer); contextMenu = null; }}>Expulsar clip de capa (X)</button>
        <button onclick={() => { const l = project?.layers[contextMenu!.layer]; if (l) l.visible = !l.visible; contextMenu = null; }}>Alternar Blackout / Bypass (B)</button>
        <button onclick={() => { toggleSolo(contextMenu!.layer); contextMenu = null; }}>Alternar Solo de capa (S)</button>
        <button onclick={() => { resetLayerTransform(contextMenu!.layer); resetLayerFx(contextMenu!.layer); contextMenu = null; }}>Reiniciar transformación y FX</button>
        {#if project.layers.length > 1}
          <div class="menu-sep"></div>
          <button class="danger" onclick={() => { removeLayerAt(contextMenu!.layer); contextMenu = null; }}>Eliminar capa</button>
        {/if}
      </div>
    </div>
  {/if}

  {#if midiModalOpen}
    <MidiModal snapshot={midiSnap} onClose={() => (midiModalOpen = false)} />
  {/if}

  {#if liveInputsModalOpen}
    <LiveInputsModal
      onAssign={assignLiveInput}
      onClose={() => (liveInputsModalOpen = false)}
    />
  {/if}

  {#if libraryContextMenu}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="ctx-backdrop" onclick={() => (libraryContextMenu = null)} oncontextmenu={(e) => { e.preventDefault(); libraryContextMenu = null; }}>
      <div class="ctx-menu" style={`left:${libraryContextMenu.x}px;top:${libraryContextMenu.y}px;`} onclick={(e) => e.stopPropagation()}>
        <div class="ctx-head">{libraryContextMenu.item.name}</div>
        <button onclick={() => {
          const item = libraryContextMenu!.item;
          libraryContextMenu = null;
          activateItem(item);
        }}>Previsualizar en PREVIEW</button>
        <button onclick={() => {
          const item = libraryContextMenu!.item;
          libraryContextMenu = null;
          const target = activeCell ?? { layer: 0, column: 0 };
          assignItemToCell(item, target.layer, target.column, false);
        }}>Enviar a celda seleccionada</button>
        <button onclick={() => {
          const item = libraryContextMenu!.item;
          libraryContextMenu = null;
          const target = activeCell ?? { layer: 0, column: 0 };
          assignItemToCell(item, target.layer, target.column, false);
          triggerCell(target.layer, target.column);
        }}>Enviar y lanzar EN VIVO</button>
        {#if libraryContextMenu.item.kind === 'video' && !isMovVideo(libraryContextMenu.item)}
          <div class="menu-sep"></div>
          <button onclick={() => {
            const path = libraryContextMenu!.item.path;
            libraryContextMenu = null;
            convertClipPathNow(path);
          }}>Convertir a DXV3 (GPU)…</button>
        {/if}
      </div>
    </div>
  {/if}

  {#if toast}
    <div class="toast">{toast}</div>
  {/if}
</div>
