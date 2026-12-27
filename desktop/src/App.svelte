<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke, convertFileSrc } from '@tauri-apps/api/core';
  import { getCurrentWindow, type Window } from '@tauri-apps/api/window';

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
  }
  interface LayerDto {
    name: string;
    opacity: number;
    visible: boolean;
    clips: (ClipDto | null)[];
  }
  interface ProjectMediaDto {
    name: string;
    kind: string;
    path: string | null;
  }
  interface ProjectDto {
    name: string;
    bpm: number;
    crossfader: number;
    master_opacity: number;
    columns: number;
    layers: LayerDto[];
    media: ProjectMediaDto[];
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

  type Panel = 'convert' | 'settings';

  const icons: Record<string, string> = {
    studio:
      '<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M3 9h18M8 9v11M14 9v11"/>',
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
  let activeColumn = $state<number | null>(null);
  let playing = $state(false);
  let blackout = $state(false);
  let menuOpen = $state(false);
  let toast = $state<string | null>(null);
  let convertPath = $state<string | null>(null);
  let convertBusy = $state(false);
  let convertOutput = $state<string | null>(null);
  let previewSrc = $state<string | null>(null);
  let previewKind = $state<string>('none');
  let previewName = $state<string>('Sin selección');
  let previewSubtitle = $state<string>('Elige un medio o una celda de la matriz');
  let appWindow: Window | null = null;
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let thumbQueue: string[] = [];
  let thumbRunning = 0;
  let resource = $state<ResourceDto>({ cpu: 0, ram: 0 });
  let phase = $state<'splash' | 'ready'>('splash');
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

  let statusLabel = $derived(
    loading
      ? 'Cargando estudio…'
      : panel === 'settings'
        ? 'Ajustes abiertos'
        : panel === 'convert'
          ? 'Convertidor DXV3 abierto'
          : listing
            ? `Listo · ${listing.dir}`
            : 'Listo',
  );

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
    [...liveLayers].reverse().find((entry) => entry.live !== null) ?? null,
  );

  let liveSrc = $derived(
    liveTop?.live && canPreview(liveTop.live.clip.kind, liveTop.live.clip.path)
      ? convertFileSrc(liveTop.live.clip.path as string)
      : null,
  );

  let liveCount = $derived(liveLayers.filter((entry) => entry.live !== null).length);

  let activeLayerName = $derived(
    activeCell && project ? (project.layers[activeCell.layer]?.name ?? '') : '',
  );

  let activeCellClip = $derived(
    activeCell && project
      ? (project.layers[activeCell.layer]?.clips?.[activeCell.column] ?? null)
      : null,
  );

  function showToast(message: string) {
    toast = message;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), 2600);
  }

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
    return lower.includes('osvj\\dxv\\') || lower.includes('osvj/dxv/');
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

  function finishSplash() {
    phase = 'ready';
    maybeAskConvert();
  }

  function maybeAskConvert() {
    if (typeof localStorage !== 'undefined' && localStorage.getItem('osvj.skipDxvPrompt') === '1') {
      return;
    }
    const paths = pendingNonDxvPaths();
    if (paths.length > 0) {
      convertPrompt = { paths };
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
    finishSplash();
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
    finishSplash();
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

  function triggerColumn(column: number) {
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

  function triggerCell(layerIndex: number, columnIndex: number) {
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

  function stopAll() {
    liveClips = {};
    activeColumn = null;
    playing = false;
    showToast('Todas las capas detenidas');
  }

  function togglePlay() {
    if (!playing && liveLayers.every((entry) => entry.live === null)) {
      showToast('Lanza una columna o un clip para empezar');
      return;
    }
    playing = !playing;
    showToast(playing ? 'Reloj en marcha' : 'Reloj en pausa');
  }

  function assignSelectedToCell() {
    if (!project || !selectedItem || selectedItem.is_dir) return;
    const target = activeCell ?? { layer: 0, column: 0 };
    const layer = project.layers[target.layer];
    if (!layer) return;
    const clip: ClipDto = {
      name: selectedItem.name,
      kind: selectedItem.kind,
      path: selectedItem.path,
      subtitle: kindLabel(selectedItem.kind),
    };
    layer.clips[target.column] = clip;
    if (!project.media.some((m) => m.path === selectedItem?.path)) {
      project.media.push({ name: selectedItem.name, kind: selectedItem.kind, path: selectedItem.path });
    }
    showToast(`«${selectedItem.name}» en ${layer.name} · Columna ${target.column + 1}`);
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
            clips: layer.clips.map((clip) =>
              clip ? { name: clip.name, kind: clip.kind, path: clip.path } : null,
            ),
          })),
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
    refreshResources();
    const timer = setInterval(refreshResources, 1000);
    return () => clearInterval(timer);
  });

  onMount(async () => {
    try {
      appWindow = getCurrentWindow();
    } catch {
      appWindow = null;
    }
    try {
      const data = await invoke<BootstrapDto>('bootstrap');
      boot = data;
      project = data.project;
      settings = data.settings;
      if (data.project.layers[0]?.clips?.[0]) {
        selectCell(0, 0);
      }
      await runPreload();
    } catch (err) {
      error = String(err);
      phase = 'ready';
    } finally {
      loading = false;
    }
  });
</script>

<div class="shell">
  <div class="aurora aurora-1"></div>
  <div class="aurora aurora-2"></div>

  <header class="titlebar" data-tauri-drag-region ondblclick={() => appWindow?.toggleMaximize()}>
    <div class="traffic">
      <button class="close" title="Cerrar" onclick={() => appWindow?.close()} aria-label="Cerrar"></button>
      <button class="min" title="Minimizar" onclick={() => appWindow?.minimize()} aria-label="Minimizar"></button>
      <button class="max" title="Maximizar" onclick={() => appWindow?.toggleMaximize()} aria-label="Maximizar"></button>
    </div>

    <div class="brand" data-tauri-drag-region>
      <span class="brand-mark">OS</span>
      <span>OpenSource VJ <small>{boot ? `v${boot.version}` : ''}</small></span>
    </div>

    {#if phase === 'ready'}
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
          <button onclick={() => { menuOpen = false; panel = 'convert'; }}>Convertir a DXV3…</button>
          <div class="menu-sep"></div>
          <button onclick={() => { menuOpen = false; panel = 'settings'; }}>Ajustes del programa</button>
        </div>
      {/if}
    </div>

    <div class="titlebar-center" data-tauri-drag-region>
      <label class="omnibox" data-tauri-drag-region>
        <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
          {@html icons.search}
        </svg>
        <input
          bind:value={query}
          placeholder="Buscar medios o escribir una carpeta…"
          onkeydown={onSearchKeydown}
          onfocus={() => { menuOpen = false; }}
        />
        <span class="kbd">Ctrl K</span>
      </label>
    </div>

    <div class="title-actions">
      {#if project}
        <span class="chip purple"><span class="dot"></span> {project.name}</span>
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
  </header>

  {#if phase === 'splash'}
    <main class="splash">
      <div class="splash-glow"></div>
      <div class="splash-card">
        <div class="splash-logo">OS</div>
        <h1>OpenSource VJ</h1>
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
  <div class="workspace">
    <nav class="sidebar">
      <button class="nav-item" class:active={panel === null} onclick={() => (panel = null)} title="Estudio">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{@html icons.studio}</svg>
        <span>Estudio</span>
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
        <div class="studio">
          <!-- ================= Biblioteca ================= -->
          <aside class="studio-left panel">
            <div class="studio-panel-head">
              <div>
                <strong>Medios</strong>
                <small>{listing?.items.length ?? 0} elementos</small>
              </div>
              <div class="actions-row">
                <button class="mini-btn" onclick={() => openDir(listing?.dir ?? null)} title="Actualizar">
                  <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{@html icons.refresh}</svg>
                </button>
                <button class="mini-btn" onclick={pickFolder} title="Abrir carpeta">
                  <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{@html icons.folder}</svg>
                </button>
              </div>
            </div>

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
                <div class="library-grid">
                  {#each filteredItems as item, index (item.path)}
                    <button
                      class="lib-card"
                      class:selected={selectedItem?.path === item.path}
                      style={`animation-delay: ${Math.min(index, 16) * 18}ms`}
                      onclick={() => activateItem(item)}
                      ondblclick={() => { if (item.is_dir) activateItem(item); else { activateItem(item); assignSelectedToCell(); } }}
                      title={item.name}
                    >
                      <div class="lib-thumb">
                        {#if item.is_dir}
                          <span class="folder-glyph small"></span>
                        {:else if thumbs[item.path]}
                          <img src={thumbs[item.path]} alt="" />
                        {:else}
                          <span class="lib-kind">{kindLabel(item.kind)}</span>
                        {/if}
                        {#if !item.is_dir && thumbs[item.path]}
                          <span class="kind-badge">{kindLabel(item.kind)}</span>
                        {/if}
                      </div>
                      <div class="lib-name">{item.name}</div>
                      <div class="lib-sub">{item.is_dir ? 'Carpeta' : formatSize(item.size) || kindLabel(item.kind)}</div>
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
          </aside>

          <!-- ================= Centro: transporte + monitores + matriz ================= -->
          <section class="studio-center">
            {#if project}
              <div class="panel transport-bar">
                <button class="btn-primary play-btn" onclick={togglePlay}>
                  <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8">
                    {@html playing ? icons.pause : icons.play}
                  </svg>
                  {playing ? 'Pausa' : 'Reproducir'}
                </button>
                <button class="pill ghost" onclick={stopAll} title="Detener todas las capas">
                  <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.8">{@html icons.stop}</svg>
                  Parar todo
                </button>
                <div class="field">
                  <span>BPM</span>
                  <input class="num-input" type="number" min="40" max="240" step="0.5" bind:value={project.bpm} />
                </div>
                <div class="field grow">
                  <span>Maestro</span>
                  <input type="range" min="0" max="1" step="0.01" bind:value={project.master_opacity} style="flex:1" />
                  <b>{Math.round(project.master_opacity * 100)}%</b>
                </div>
                <div class="field grow">
                  <span>XF</span>
                  <input type="range" min="0" max="1" step="0.01" bind:value={project.crossfader} style="flex:1" />
                  <b>{project.crossfader < 0.5 ? 'A' : 'B'}</b>
                </div>
                <button class="pill" class:blackout={blackout} onclick={() => (blackout = !blackout)} title="Apagón de salida">
                  Negro
                </button>
              </div>

              <div class="monitors-row">
                <div class="panel monitor-panel">
                  <div class="monitor">
                    {#if blackout}
                      <div class="monitor-placeholder"><span>NEGRO</span></div>
                    {:else if liveSrc && liveTop?.live}
                      {#if liveTop.live.clip.kind === 'video'}
                        {#key liveSrc}
                          <video src={liveSrc} autoplay muted loop playsinline></video>
                        {/key}
                      {:else}
                        <img src={liveSrc} alt={liveTop.live.clip.name} />
                      {/if}
                    {:else if liveTop?.live}
                      <div class="monitor-live">
                        <span class="live-clip-name">{liveTop.live.clip.name}</span>
                        <small>{kindLabel(liveTop.live.clip.kind)} · Capa {liveTop.index + 1}</small>
                      </div>
                    {:else}
                      <div class="monitor-placeholder">
                        <span>EN VIVO</span>
                        <small>Nada lanzado todavía</small>
                      </div>
                    {/if}
                    <span class="monitor-label">
                      EN VIVO{activeColumn != null ? ` · COL ${activeColumn + 1}` : ''}
                    </span>
                    {#if liveCount > 0}
                      <span class="live-pill"><span class="dot"></span>{liveCount} clip(s)</span>
                    {/if}
                  </div>
                  <div class="monitor-caption">
                    <span>{liveTop?.live ? liveTop.live.clip.name : 'Sin señal en directo'}</span>
                    <span class="chip purple">{playing ? 'En marcha' : 'Detenido'}</span>
                  </div>
                </div>

                <div class="panel monitor-panel preview-side">
                  <div class="monitor">
                    {#if previewSrc && previewKind === 'video'}
                      {#key previewSrc}
                        <video src={previewSrc} autoplay muted loop playsinline></video>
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
                  <div class="monitor-caption">
                    <span title={previewName}>{previewName}</span>
                    <span class="chip">{kindLabel(previewKind)}</span>
                  </div>
                </div>
              </div>

              <div class="panel matrix-panel">
                <div class="matrix-toolbar">
                  <div class="matrix-title">
                    <strong>Lanzador de clips</strong>
                    <small>Haz clic en una columna para lanzar; doble clic en una celda para lanzar ese clip</small>
                  </div>
                  <div class="actions-row">
                    <button class="pill ghost" onclick={() => (panel = 'convert')}>Convertir clip</button>
                    <button class="pill" onclick={persistProject}>Guardar</button>
                  </div>
                </div>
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
                        <div class="layer-head">
                          <div class="layer-head-top">
                            <span>{layer.name}</span>
                            <button
                              class="eye"
                              class:off={!layer.visible}
                              onclick={() => (layer.visible = !layer.visible)}
                              title="Mostrar u ocultar capa"
                            >
                              {layer.visible ? '●' : '○'}
                            </button>
                          </div>
                          <input type="range" min="0" max="1" step="0.01" bind:value={layer.opacity} title={`Opacidad ${Math.round(layer.opacity * 100)}%`} />
                        </div>
                        {#each layer.clips as clip, columnIndex (columnIndex)}
                          <button
                            class="cell"
                            class:empty={!clip}
                            class:filled={!!clip}
                            class:selected={activeCell?.layer === layerIndex && activeCell?.column === columnIndex}
                            class:playing={liveClips[layerIndex]?.column === columnIndex && !!clip}
                            onclick={() => selectCell(layerIndex, columnIndex)}
                            ondblclick={() => triggerCell(layerIndex, columnIndex)}
                            title={clip ? clip.name : 'Celda vacía'}
                          >
                            {#if clip}
                              {#if clip.path && thumbs[clip.path]}
                                <img src={thumbs[clip.path]} alt="" />
                              {/if}
                              <span class="cell-kind">{kindLabel(clip.kind)}</span>
                              <span class="cell-label">{clip.name}</span>
                            {:else}
                              <span>+</span>
                            {/if}
                          </button>
                        {/each}
                      </div>
                    {/each}
                  </div>
                </div>
              </div>
            {/if}
          </section>

          <!-- ================= Derecha: ahora sonando + selección ================= -->
          <aside class="studio-right">
            <div class="panel">
              <div class="panel-title">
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

            <div class="panel">
              <div class="panel-title">
                <span>Selección</span>
                <span class="chip">{kindLabel(previewKind)}</span>
              </div>
              <div class="meta-list">
                <div class="meta-row"><span>Nombre</span><b title={previewName}>{previewName}</b></div>
                <div class="meta-row"><span>Celda activa</span><b>{activeLayerName || '—'} · Col {(activeCell?.column ?? 0) + 1}</b></div>
                <div class="meta-row"><span>Ruta</span><b title={previewSubtitle}>{previewSubtitle || '—'}</b></div>
              </div>
              <div class="selection-actions">
                {#if selectedItem && !selectedItem.is_dir}
                  <button class="btn-primary small" onclick={assignSelectedToCell}>Asignar a celda activa</button>
                  {#if selectedItem.kind === 'video'}
                    <button class="pill" onclick={() => { convertPath = selectedItem?.path ?? null; convertOutput = null; panel = 'convert'; }}>
                      Convertir a DXV3
                    </button>
                  {/if}
                {:else if activeCellClip}
                  <button class="btn-primary small" onclick={() => triggerCell(activeCell?.layer ?? 0, activeCell?.column ?? 0)}>
                    Lanzar clip en esta capa
                  </button>
                {:else if selectedItem?.is_dir}
                  <button class="pill" onclick={() => openDir(selectedItem?.path ?? null)}>Abrir carpeta seleccionada</button>
                {:else}
                  <p class="hint">Selecciona un medio en la biblioteca para asignarlo, o una celda de la matriz para lanzar su clip.</p>
                {/if}
              </div>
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
            <aside class="drawer">
              <div class="drawer-head">
                <div>
                  <h2>{panel === 'settings' ? 'Ajustes' : 'Convertidor DXV3'}</h2>
                  <p>{panel === 'settings' ? 'Rendimiento, conversión y rutas del programa.' : 'Convierte vídeos a DXV3 para reproducirlos en GPU sin gastar CPU.'}</p>
                </div>
                <button class="pill" onclick={() => (panel = null)}>Cerrar</button>
              </div>
              <div class="drawer-body">
                {#if panel === 'settings'}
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

                  <div class="actions-row">
                    <button class="btn-primary" onclick={persistSettings}>Guardar ajustes</button>
                  </div>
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
                        <button class="btn-primary" onclick={runConvert} disabled={!convertPath || convertBusy}>
                          {#if convertBusy}<span class="spinner"></span> Convirtiendo…{:else}Convertir a DXV3{/if}
                        </button>
                      </div>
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
  {/if}

  {#if convertPrompt}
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

  {#if batchProgress?.active}
    <div class="modal-backdrop">
      <div class="modal-card">
        <div class="spinner"></div>
        <h2>Convirtiendo a DXV3…</h2>
        <p>{batchProgress.done} de {batchProgress.total} · {batchProgress.current}</p>
        <div class="splash-progress">
          <i style={`width:${Math.round((batchProgress.done / Math.max(batchProgress.total, 1)) * 100)}%`}></i>
        </div>
        <p class="splash-note">Puedes dejar la app trabajando; no cierres la ventana durante la conversión.</p>
      </div>
    </div>
  {/if}

  {#if toast}
    <div class="toast">{toast}</div>
  {/if}
</div>
