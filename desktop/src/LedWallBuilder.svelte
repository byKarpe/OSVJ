<script lang="ts">
  export interface GeneratedSlice {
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
  }

  export interface LedMappingExport {
    name: string;
    width: number;
    height: number;
    slices: GeneratedSlice[];
    enableTestCard: boolean;
  }

  interface CabinetPreset {
    id: string;
    label: string;
    widthMm: number;
    heightMm: number;
    kind: 'square' | 'rect';
  }

  interface PitchPreset {
    id: string;
    label: string;
    pitchMm: number;
  }

  interface LedCabinet {
    id: number;
    xPx: number;
    yPx: number;
    widthMm: number;
    heightMm: number;
    pitchMm: number;
    orientation: 'H' | 'V';
    pxW: number;
    pxH: number;
    snappedAt?: number;
  }

  type EntryCorner = 'tl' | 'tr' | 'bl' | 'br';
  type PatchFlow = 'h-snake' | 'v-snake' | 'h-z' | 'v-z';
  type ScaleMode = 'pixel' | 'fit' | 'fill';

  let {
    onApplyToMapping,
  }: {
    onApplyToMapping: (payload: LedMappingExport) => void;
  } = $props();

  const PITCHES: PitchPreset[] = [
    { id: 'p1.25', label: 'P1.25', pitchMm: 1.25 },
    { id: 'p1.56', label: 'P1.56', pitchMm: 1.5625 },
    { id: 'p1.86', label: 'P1.86', pitchMm: 1.86 },
    { id: 'p2.0', label: 'P2.0', pitchMm: 2.0 },
    { id: 'p2.6', label: 'P2.6', pitchMm: 2.604 },
    { id: 'p2.97', label: 'P2.97', pitchMm: 2.976 },
    { id: 'p3.91', label: 'P3.91', pitchMm: 3.90625 },
    { id: 'p4.81', label: 'P4.81', pitchMm: 4.81 },
    { id: 'p5.0', label: 'P5.0', pitchMm: 5.0 },
    { id: 'p6.0', label: 'P6.0', pitchMm: 6.0 },
    { id: 'p8.0', label: 'P8.0', pitchMm: 8.0 },
    { id: 'p10.0', label: 'P10.0', pitchMm: 10.0 },
  ];

  const CABINETS: CabinetPreset[] = [
    { id: '500x500', label: 'Cuadrado 500×500 mm', widthMm: 500, heightMm: 500, kind: 'square' },
    { id: '500x1000', label: 'Rectángulo 500×1000 mm', widthMm: 500, heightMm: 1000, kind: 'rect' },
    { id: '600x337', label: '16:9 Fine 600×337.5 mm', widthMm: 600, heightMm: 337.5, kind: 'rect' },
    { id: '960x960', label: 'Outdoor 960×960 mm', widthMm: 960, heightMm: 960, kind: 'square' },
  ];

  const PORT_COLORS = ['#2bd4ff', '#d926aa', '#febc2e', '#28c840', '#c04bff', '#ff5f57'];
  const PIXELS_PER_PORT = 650_000;

  let selectedPitchId = $state('p3.91');
  let selectedCabinetId = $state('500x500');
  let orientation = $state<'H' | 'V'>('H');
  let gridCols = $state(4);
  let gridRows = $state(3);
  let showPatchGuide = $state(true);
  let entryCorner = $state<EntryCorner>('tl');
  let customStartId = $state<number | null>(null);
  let pickingEntry = $state(false);
  let patchFlow = $state<PatchFlow>('h-snake');

  // Procesador de vídeo
  let hasProcessor = $state(true);
  let processorName = $state('Procesador LED (NovaStar / Brompton)');
  let processorWidth = $state(1920);
  let processorHeight = $state(1080);
  let scaleMode = $state<ScaleMode>('fit');
  let showProcessorPopup = $state(true);
  let sliceMode = $state<'per-cabinet' | 'unified'>('per-cabinet');

  let nextId = 1;
  let cabinets = $state<LedCabinet[]>([]);
  let selectedCabinetObjId = $state<number | null>(null);
  let stageEl = $state<HTMLDivElement | null>(null);
  let draggingId = $state<number | null>(null);
  let snapPulseId = $state<number | null>(null);

  let currentPitch = $derived(PITCHES.find((p) => p.id === selectedPitchId) ?? PITCHES[6]);
  let currentCabinetPreset = $derived(
    CABINETS.find((c) => c.id === selectedCabinetId) ?? CABINETS[0],
  );

  function computeCabinetPx(
    widthMm: number,
    heightMm: number,
    pitchMm: number,
    orient: 'H' | 'V',
  ): { wMm: number; hMm: number; pxW: number; pxH: number } {
    const wMm = orient === 'H' ? Math.max(widthMm, heightMm) : Math.min(widthMm, heightMm);
    const hMm = orient === 'H' ? Math.min(widthMm, heightMm) : Math.max(widthMm, heightMm);
    // Para cuadrados H y V son iguales; para rectángulos respeta orientación elegida.
    const pxW = Math.max(16, Math.round(wMm / pitchMm));
    const pxH = Math.max(16, Math.round(hMm / pitchMm));
    return { wMm, hMm, pxW, pxH };
  }

  function makeCabinetAt(xPx: number, yPx: number): LedCabinet {
    const dims = computeCabinetPx(
      currentCabinetPreset.widthMm,
      currentCabinetPreset.heightMm,
      currentPitch.pitchMm,
      orientation,
    );
    return {
      id: nextId++,
      xPx: Math.round(xPx),
      yPx: Math.round(yPx),
      widthMm: dims.wMm,
      heightMm: dims.hMm,
      pitchMm: currentPitch.pitchMm,
      orientation,
      pxW: dims.pxW,
      pxH: dims.pxH,
    };
  }

  function buildGrid(cols: number, rows: number) {
    const safeCols = Math.max(1, Math.min(20, Math.round(cols)));
    const safeRows = Math.max(1, Math.min(16, Math.round(rows)));
    const dims = computeCabinetPx(
      currentCabinetPreset.widthMm,
      currentCabinetPreset.heightMm,
      currentPitch.pitchMm,
      orientation,
    );
    const list: LedCabinet[] = [];
    for (let r = 0; r < safeRows; r += 1) {
      for (let c = 0; c < safeCols; c += 1) {
        list.push({
          id: nextId++,
          xPx: c * dims.pxW,
          yPx: r * dims.pxH,
          widthMm: dims.wMm,
          heightMm: dims.hMm,
          pitchMm: currentPitch.pitchMm,
          orientation,
          pxW: dims.pxW,
          pxH: dims.pxH,
        });
      }
    }
    cabinets = list;
    selectedCabinetObjId = list[0]?.id ?? null;
    customStartId = null;
  }

  // Inicializa una pared base 4x3 la primera vez.
  if (cabinets.length === 0) {
    buildGrid(4, 3);
  }

  function addCabinet() {
    if (cabinets.length === 0) {
      const cab = makeCabinetAt(0, 0);
      cabinets = [cab];
      selectedCabinetObjId = cab.id;
      return;
    }
    const ref =
      cabinets.find((c) => c.id === selectedCabinetObjId) ?? cabinets[cabinets.length - 1];
    const cab = makeCabinetAt(ref.xPx + ref.pxW, ref.yPx);
    cabinets = [...cabinets, cab];
    selectedCabinetObjId = cab.id;
    triggerSnapPulse(cab.id);
  }

  function duplicateSelected() {
    const ref = cabinets.find((c) => c.id === selectedCabinetObjId);
    if (!ref) return;
    const copy: LedCabinet = {
      ...ref,
      id: nextId++,
      xPx: ref.xPx + ref.pxW,
      yPx: ref.yPx,
    };
    cabinets = [...cabinets, copy];
    selectedCabinetObjId = copy.id;
    triggerSnapPulse(copy.id);
  }

  function rotateSelected() {
    const idx = cabinets.findIndex((c) => c.id === selectedCabinetObjId);
    if (idx < 0) return;
    const cab = cabinets[idx];
    const nextOrient: 'H' | 'V' = cab.orientation === 'H' ? 'V' : 'H';
    const next: LedCabinet = {
      ...cab,
      orientation: nextOrient,
      widthMm: cab.heightMm,
      heightMm: cab.widthMm,
      pxW: cab.pxH,
      pxH: cab.pxW,
    };
    cabinets = cabinets.map((c, i) => (i === idx ? next : c));
  }

  function removeSelected() {
    if (selectedCabinetObjId === null) return;
    cabinets = cabinets.filter((c) => c.id !== selectedCabinetObjId);
    if (customStartId === selectedCabinetObjId) customStartId = null;
    selectedCabinetObjId = cabinets[0]?.id ?? null;
  }

  function triggerSnapPulse(id: number) {
    snapPulseId = id;
    setTimeout(() => {
      if (snapPulseId === id) snapPulseId = null;
    }, 340);
  }

  // Límites y métricas reales de la pared LED
  let bounds = $derived.by(() => {
    if (cabinets.length === 0) {
      return { minX: 0, minY: 0, maxX: 512, maxY: 384, pxW: 0, pxH: 0, widthM: 0, heightM: 0, totalPixels: 0 };
    }
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    let totalPixels = 0;
    let maxMmX = 0;
    let maxMmY = 0;
    for (const c of cabinets) {
      minX = Math.min(minX, c.xPx);
      minY = Math.min(minY, c.yPx);
      maxX = Math.max(maxX, c.xPx + c.pxW);
      maxY = Math.max(maxY, c.yPx + c.pxH);
      totalPixels += c.pxW * c.pxH;
      maxMmX = Math.max(maxMmX, (c.xPx + c.pxW) * c.pitchMm);
      maxMmY = Math.max(maxMmY, (c.yPx + c.pxH) * c.pitchMm);
    }
    const pxW = Math.max(0, Math.round(maxX - minX));
    const pxH = Math.max(0, Math.round(maxY - minY));
    const minMmX = Math.min(...cabinets.map((c) => c.xPx * c.pitchMm));
    const minMmY = Math.min(...cabinets.map((c) => c.yPx * c.pitchMm));
    return {
      minX,
      minY,
      maxX,
      maxY,
      pxW,
      pxH,
      widthM: Math.max(0, (maxMmX - minMmX) / 1000),
      heightM: Math.max(0, (maxMmY - minMmY) / 1000),
      totalPixels,
    };
  });

  // Cálculo real de salida física vs procesador de vídeo
  let scalingCalc = $derived.by(() => {
    const outW = hasProcessor ? Math.max(320, processorWidth) : Math.max(320, bounds.pxW || 1280);
    const outH = hasProcessor ? Math.max(180, processorHeight) : Math.max(180, bounds.pxH || 720);
    const ledW = Math.max(1, bounds.pxW);
    const ledH = Math.max(1, bounds.pxH);
    let scaleX = 1;
    let scaleY = 1;
    if (hasProcessor && scaleMode === 'fit') {
      const s = Math.min(outW / ledW, outH / ledH);
      scaleX = s;
      scaleY = s;
    } else if (hasProcessor && scaleMode === 'fill') {
      scaleX = outW / ledW;
      scaleY = outH / ledH;
    }
    const mappedW = Math.round(ledW * scaleX);
    const mappedH = Math.round(ledH * scaleY);
    const offsetX = Math.max(0, Math.round((outW - mappedW) * 0.5));
    const offsetY = Math.max(0, Math.round((outH - mappedH) * 0.5));
    const portsNeeded = Math.max(1, Math.ceil(bounds.totalPixels / PIXELS_PER_PORT));
    const exceedsProcessor = hasProcessor && scaleMode === 'pixel' && (ledW > outW || ledH > outH);
    return {
      outW,
      outH,
      scaleX,
      scaleY,
      mappedW,
      mappedH,
      offsetX,
      offsetY,
      portsNeeded,
      exceedsProcessor,
    };
  });

  // Orden de patcheo de paneles según punto de entrada y dirección
  let patchedOrder = $derived.by(() => {
    if (cabinets.length === 0) return [] as { cab: LedCabinet; order: number; port: number }[];
    const list = [...cabinets];
    const startFromRight = entryCorner === 'tr' || entryCorner === 'br';
    const startFromBottom = entryCorner === 'bl' || entryCorner === 'br';

    const byRow = () => {
      const rows = new Map<number, LedCabinet[]>();
      for (const c of list) {
        const key = Math.round(c.yPx / Math.max(16, c.pxH * 0.5));
        const arr = rows.get(key) ?? [];
        arr.push(c);
        rows.set(key, arr);
      }
      const keys = [...rows.keys()].sort((a, b) => (startFromBottom ? b - a : a - b));
      const ordered: LedCabinet[] = [];
      keys.forEach((k, rowIdx) => {
        const row = rows.get(k) ?? [];
        const reverse =
          patchFlow === 'h-snake'
            ? (rowIdx % 2 === 1) !== startFromRight
            : startFromRight;
        row.sort((a, b) => (reverse ? b.xPx - a.xPx : a.xPx - b.xPx));
        ordered.push(...row);
      });
      return ordered;
    };

    const byCol = () => {
      const cols = new Map<number, LedCabinet[]>();
      for (const c of list) {
        const key = Math.round(c.xPx / Math.max(16, c.pxW * 0.5));
        const arr = cols.get(key) ?? [];
        arr.push(c);
        cols.set(key, arr);
      }
      const keys = [...cols.keys()].sort((a, b) => (startFromRight ? b - a : a - b));
      const ordered: LedCabinet[] = [];
      keys.forEach((k, colIdx) => {
        const col = cols.get(k) ?? [];
        const reverse =
          patchFlow === 'v-snake'
            ? (colIdx % 2 === 1) !== startFromBottom
            : startFromBottom;
        col.sort((a, b) => (reverse ? b.yPx - a.yPx : a.yPx - b.yPx));
        ordered.push(...col);
      });
      return ordered;
    };

    let ordered = patchFlow.startsWith('h-') ? byRow() : byCol();
    if (customStartId !== null) {
      const startIdx = ordered.findIndex((c) => c.id === customStartId);
      if (startIdx > 0) {
        ordered = [...ordered.slice(startIdx), ...ordered.slice(0, startIdx)];
      }
    }

    let accPx = 0;
    let port = 0;
    return ordered.map((cab, index) => {
      const cabPx = cab.pxW * cab.pxH;
      if (index > 0 && accPx + cabPx > PIXELS_PER_PORT) {
        port += 1;
        accPx = 0;
      }
      accPx += cabPx;
      return { cab, order: index + 1, port };
    });
  });

  // Viewport de dibujo para el lienzo interactivo
  let viewMetrics = $derived.by(() => {
    const pad = 80;
    const w = Math.max(520, bounds.pxW + pad * 2);
    const h = Math.max(360, bounds.pxH + pad * 2);
    return {
      originX: bounds.minX - pad,
      originY: bounds.minY - pad,
      width: w,
      height: h,
    };
  });

  function startCabinetDrag(event: PointerEvent, cab: LedCabinet) {
    if (pickingEntry) {
      customStartId = cab.id;
      pickingEntry = false;
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    selectedCabinetObjId = cab.id;
    draggingId = cab.id;
    const rect = stageEl?.getBoundingClientRect();
    if (!rect) return;
    const startClientX = event.clientX;
    const startClientY = event.clientY;
    const startX = cab.xPx;
    const startY = cab.yPx;
    const scaleX = viewMetrics.width / Math.max(1, rect.width);
    const scaleY = viewMetrics.height / Math.max(1, rect.height);
    const snapDist = Math.max(18, Math.min(cab.pxW, cab.pxH) * 0.22);

    const onMove = (e: PointerEvent) => {
      let nx = Math.round(startX + (e.clientX - startClientX) * scaleX);
      let ny = Math.round(startY + (e.clientY - startClientY) * scaleY);
      let snapped = false;

      // Imán magnético contra los bordes de otros cabinets
      for (const other of cabinets) {
        if (other.id === cab.id) continue;
        // Snap X a bordes derecho/izquierdo/alineados
        const xTargets = [
          other.xPx + other.pxW,
          other.xPx - cab.pxW,
          other.xPx,
          other.xPx + other.pxW - cab.pxW,
        ];
        for (const tx of xTargets) {
          if (Math.abs(nx - tx) <= snapDist) {
            nx = tx;
            snapped = true;
            break;
          }
        }
        // Snap Y a bordes inferior/superior/alineados
        const yTargets = [
          other.yPx + other.pxH,
          other.yPx - cab.pxH,
          other.yPx,
          other.yPx + other.pxH - cab.pxH,
        ];
        for (const ty of yTargets) {
          if (Math.abs(ny - ty) <= snapDist) {
            ny = ty;
            snapped = true;
            break;
          }
        }
      }

      cabinets = cabinets.map((c) => (c.id === cab.id ? { ...c, xPx: nx, yPx: ny } : c));
      if (snapped) triggerSnapPulse(cab.id);
    };

    const onUp = () => {
      draggingId = null;
      window.removeEventListener('pointermove', onMove);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp, { once: true });
  }

  function exportToMapping(enableTestCard: boolean) {
    if (cabinets.length === 0) return;
    const { outW, outH, scaleX, scaleY, offsetX, offsetY } = scalingCalc;
    const ledW = Math.max(1, bounds.pxW);
    const ledH = Math.max(1, bounds.pxH);

    // Detecta automáticamente el sentido/relación de aspecto de la pared LED frente
    // a la salida (16:9 horizontal o vertical) para aplicar el menor zoom posible
    // sin deformar el vídeo entre cabinets.
    const ledAspect = ledW / ledH;
    const outAspect = outW / outH;
    let u0 = 0;
    let v0 = 0;
    let uSpan = 1;
    let vSpan = 1;
    if (ledAspect > outAspect) {
      // Pared más ancha que la salida: aprovecha el 100% del ancho y recorta lo mínimo en alto.
      vSpan = Math.max(0.1, outAspect / ledAspect);
      v0 = (1 - vSpan) * 0.5;
    } else if (ledAspect < outAspect) {
      // Pared más vertical/cuadrada que la salida: aprovecha el 100% del alto y recorta lo mínimo en ancho.
      uSpan = Math.max(0.1, ledAspect / outAspect);
      u0 = (1 - uSpan) * 0.5;
    }

    let slices: GeneratedSlice[] = [];
    if (sliceMode === 'unified') {
      slices = [
        {
          name: `Pantalla LED (${bounds.pxW}×${bounds.pxH})`,
          enabled: true,
          src: [u0, v0, uSpan, vSpan],
          dst: [offsetX, offsetY, Math.round(ledW * scaleX), Math.round(ledH * scaleY)],
          opacity: 1,
          softness: 0,
          warp: [0, 0, 0, 0, 0, 0, 0, 0],
          shape: 'rect',
          corner: 0,
          sourceLayer: 'composition',
        },
      ];
    } else {
      slices = patchedOrder.map(({ cab, order, port }) => {
        const relX = cab.xPx - bounds.minX;
        const relY = cab.yPx - bounds.minY;
        const srcX = u0 + (relX / ledW) * uSpan;
        const srcY = v0 + (relY / ledH) * vSpan;
        const srcW = (cab.pxW / ledW) * uSpan;
        const srcH = (cab.pxH / ledH) * vSpan;
        const dstX = Math.round(offsetX + relX * scaleX);
        const dstY = Math.round(offsetY + relY * scaleY);
        const dstW = Math.max(8, Math.round(cab.pxW * scaleX));
        const dstH = Math.max(8, Math.round(cab.pxH * scaleY));
        return {
          name: `P${port + 1}-#${order} (${cab.pxW}×${cab.pxH})`,
          enabled: true,
          src: [srcX, srcY, srcW, srcH],
          dst: [dstX, dstY, dstW, dstH],
          opacity: 1,
          softness: 0,
          warp: [0, 0, 0, 0, 0, 0, 0, 0],
          shape: 'rect',
          corner: 0,
          sourceLayer: 'composition',
        };
      });
    }

    onApplyToMapping({
      name: `LED ${currentPitch.label} (${bounds.pxW}×${bounds.pxH})`,
      width: outW,
      height: outH,
      slices,
      enableTestCard,
    });
  }
</script>

<div class="led-builder">
  <div class="panel inner-panel led-top-bar">
    <div class="led-controls-row">
      <label class="map-field">
        <span>Pitch LED</span>
        <select class="map-select" bind:value={selectedPitchId}>
          {#each PITCHES as p (p.id)}
            <option value={p.id}>{p.label} ({p.pitchMm} mm)</option>
          {/each}
        </select>
      </label>

      <label class="map-field">
        <span>Tipo de Cabinet</span>
        <select class="map-select" bind:value={selectedCabinetId}>
          {#each CABINETS as c (c.id)}
            <option value={c.id}>{c.label}</option>
          {/each}
        </select>
      </label>

      <div class="map-field">
        <span>Orientación</span>
        <div class="seg compact">
          <button class:active={orientation === 'H'} onclick={() => (orientation = 'H')}>Horizontal</button>
          <button class:active={orientation === 'V'} onclick={() => (orientation = 'V')}>Vertical</button>
        </div>
      </div>

      <div class="led-grid-gen">
        <label class="map-num"><span>Col</span><input type="number" min="1" max="20" bind:value={gridCols} /></label>
        <label class="map-num"><span>Fil</span><input type="number" min="1" max="16" bind:value={gridRows} /></label>
        <button class="pill" onclick={() => buildGrid(gridCols, gridRows)}>Generar matriz</button>
      </div>

      <button class="pill ghost" onclick={() => (showProcessorPopup = true)}>
        Procesador: {hasProcessor ? `${processorWidth}×${processorHeight}` : 'Directo'}
      </button>
    </div>

    <div class="led-stats-strip">
      <span class="chip purple">Resolución LED real: <b>{bounds.pxW} × {bounds.pxH} px</b></span>
      <span class="chip">Físico: <b>{bounds.widthM.toFixed(2)} × {bounds.heightM.toFixed(2)} m</b></span>
      <span class="chip">Cabinets: <b>{cabinets.length}</b></span>
      <span class="chip">Puertos 1G: <b>{scalingCalc.portsNeeded}</b> ({(bounds.totalPixels / 1_000_000).toFixed(2)} Mpx)</span>
      <span class="chip" class:green={!scalingCalc.exceedsProcessor}>
        Salida Procesador: <b>{scalingCalc.outW}×{scalingCalc.outH}</b> · Escala <b>{Math.round(scalingCalc.scaleX * 100)}%</b>
      </span>
    </div>
  </div>

  <div class="led-main-grid">
    <!-- Lienzo interactivo de cabinets -->
    <div class="panel inner-panel led-stage-panel">
      <div class="led-stage-toolbar">
        <div class="actions-row">
          <button class="btn-primary small" onclick={addCabinet}>+ Añadir cabinet</button>
          <button class="pill ghost" onclick={duplicateSelected} disabled={selectedCabinetObjId === null}>Duplicar</button>
          <button class="pill ghost" onclick={rotateSelected} disabled={selectedCabinetObjId === null}>Rotar H/V</button>
          <button class="pill ghost" onclick={removeSelected} disabled={selectedCabinetObjId === null}>Quitar</button>
          <button class="pill ghost" onclick={() => { cabinets = []; selectedCabinetObjId = null; }}>Vaciar</button>
        </div>
        <span class="hint tight">Arrastra bloques: se imantan automáticamente al acercarlos.</span>
      </div>

      <div class="led-stage" bind:this={stageEl}>
        {#each patchedOrder as item (item.cab.id)}
          {@const c = item.cab}
          {@const left = ((c.xPx - viewMetrics.originX) / viewMetrics.width) * 100}
          {@const top = ((c.yPx - viewMetrics.originY) / viewMetrics.height) * 100}
          {@const width = (c.pxW / viewMetrics.width) * 100}
          {@const height = (c.pxH / viewMetrics.height) * 100}
          {@const portColor = PORT_COLORS[item.port % PORT_COLORS.length]}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="led-cab"
            class:selected={selectedCabinetObjId === c.id}
            class:dragging={draggingId === c.id}
            class:snapped={snapPulseId === c.id}
            style={`left:${left}%;top:${top}%;width:${width}%;height:${height}%;--port-color:${portColor};`}
            onpointerdown={(e) => startCabinetDrag(e, c)}
            title={`Cabinet #${item.order} · ${c.widthMm}×${c.heightMm}mm · ${c.pxW}×${c.pxH}px · Puerto ${item.port + 1}`}
          >
            {#if showPatchGuide}
              <span class="cab-order" style={`background:${portColor}`}>
                {item.order === 1 ? 'IN · 1' : `#${item.order}`}
              </span>
              <span class="cab-port">P{item.port + 1}</span>
            {/if}
            <span class="cab-res">{c.pxW}×{c.pxH}</span>
          </div>
        {/each}

        {#if showPatchGuide && patchedOrder.length > 1}
          <svg class="led-patch-svg" viewBox={`0 0 ${viewMetrics.width} ${viewMetrics.height}`} preserveAspectRatio="none">
            <defs>
              <marker id="led-arrow" markerWidth="8" markerHeight="8" refX="6" refY="4" orient="auto">
                <path d="M0,1 L7,4 L0,7 z" fill="#ffffff" />
              </marker>
            </defs>
            {#each patchedOrder.slice(0, -1) as item, idx (item.cab.id)}
              {@const nextItem = patchedOrder[idx + 1]}
              {@const x1 = item.cab.xPx - viewMetrics.originX + item.cab.pxW / 2}
              {@const y1 = item.cab.yPx - viewMetrics.originY + item.cab.pxH / 2}
              {@const x2 = nextItem.cab.xPx - viewMetrics.originX + nextItem.cab.pxW / 2}
              {@const y2 = nextItem.cab.yPx - viewMetrics.originY + nextItem.cab.pxH / 2}
              {@const samePort = item.port === nextItem.port}
              <line
                {x1}
                {y1}
                {x2}
                {y2}
                stroke={samePort ? PORT_COLORS[item.port % PORT_COLORS.length] : 'rgba(255,255,255,0.28)'}
                stroke-width={samePort ? '5' : '3'}
                stroke-dasharray={samePort ? 'none' : '10 8'}
                marker-end={samePort ? 'url(#led-arrow)' : undefined}
              />
            {/each}
          </svg>
        {/if}

        {#if cabinets.length === 0}
          <div class="map-empty-overlay">Añade cabinets o genera una matriz para empezar</div>
        {/if}
      </div>
    </div>

    <!-- Panel derecho: Patcheo, Escalado y Exportación a Mapeo -->
    <div class="led-side-panel">
      <div class="panel inner-panel">
        <div class="panel-title">Guía de Patcheo y Señal</div>
        <label class="map-check compact">
          <input type="checkbox" bind:checked={showPatchGuide} />
          Mostrar guía de patcheo de paneles
        </label>

        <label class="map-field" style="margin-top:8px;">
          <span>Punto de entrada de vídeo</span>
          <select class="map-select" bind:value={entryCorner} onchange={() => (customStartId = null)}>
            <option value="tl">Superior Izquierda</option>
            <option value="tr">Superior Derecha</option>
            <option value="bl">Inferior Izquierda</option>
            <option value="br">Inferior Derecha</option>
          </select>
        </label>

        <button
          class="pill ghost"
          style="margin-top:6px;width:100%"
          class:active={pickingEntry}
          onclick={() => (pickingEntry = !pickingEntry)}
        >
          {pickingEntry ? 'Haz clic en el cabinet de entrada…' : 'Elegir cabinet de entrada en el lienzo'}
        </button>

        <label class="map-field" style="margin-top:8px;">
          <span>Dirección del cableado (Data Flow)</span>
          <select class="map-select" bind:value={patchFlow}>
            <option value="h-snake">Horizontal Serpiente (→ ↓ ←)</option>
            <option value="v-snake">Vertical Serpiente (↓ → ↑)</option>
            <option value="h-z">Horizontal Z (→ / →)</option>
            <option value="v-z">Vertical Z (↓ / ↓)</option>
          </select>
        </label>
      </div>

      <div class="panel inner-panel">
        <div class="panel-title">Cálculo de Salida y Cortes</div>
        <div class="meta-list">
          <div class="meta-row"><span>Resolución LED</span><b>{bounds.pxW} × {bounds.pxH} px</b></div>
          <div class="meta-row"><span>Salida Procesador</span><b>{scalingCalc.outW} × {scalingCalc.outH} px</b></div>
          <div class="meta-row"><span>Área mapeada</span><b>{scalingCalc.mappedW} × {scalingCalc.mappedH} px</b></div>
          <div class="meta-row"><span>Factor escala</span><b>{(scalingCalc.scaleX * 100).toFixed(1)}% × {(scalingCalc.scaleY * 100).toFixed(1)}%</b></div>
        </div>
        {#if scalingCalc.exceedsProcessor}
          <p class="hint" style="color:#febc2e;margin-top:6px;">
            La pared LED supera la salida del procesador en modo 1:1. Cambia a «Ajustar al procesador» o usa 4K.
          </p>
        {/if}

        <label class="map-field" style="margin-top:8px;">
          <span>Modo de escalado</span>
          <select class="map-select" bind:value={scaleMode}>
            <option value="fit">Ajustar al procesador (mantener proporción)</option>
            <option value="pixel">1:1 Píxel real (sin escalar)</option>
            <option value="fill">Estirar al procesador completo</option>
          </select>
        </label>

        <label class="map-field" style="margin-top:8px;">
          <span>Generación de cortes</span>
          <select class="map-select" bind:value={sliceMode}>
            <option value="per-cabinet">1 corte por cada cabinet ({cabinets.length} cortes)</option>
            <option value="unified">1 corte unificado de pantalla</option>
          </select>
        </label>

        <div class="actions-row" style="margin-top:10px;flex-direction:column;align-items:stretch;">
          <button class="btn-primary" onclick={() => exportToMapping(true)} disabled={cabinets.length === 0}>
            Generar cortes + Carta de ajuste
          </button>
          <button class="pill" onclick={() => exportToMapping(false)} disabled={cabinets.length === 0}>
            Generar cortes en Mapeo
          </button>
        </div>
      </div>
    </div>
  </div>

  {#if showProcessorPopup}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="modal-backdrop" onclick={(e) => { if (e.target === e.currentTarget) showProcessorPopup = false; }}>
      <div class="modal-card output-modal">
        <h2 style="margin:0;font-size:17px;">¿Tienes un procesador de vídeo LED?</h2>
        <p style="margin:0;font-size:12px;color:var(--text-dim);">
          Configura la salida real del procesador (NovaStar, Brompton, Colorlight) para calcular el escalado exacto y los cortes automáticos.
        </p>

        <label class="map-check compact">
          <input type="checkbox" bind:checked={hasProcessor} />
          Sí, usar procesador de vídeo externo
        </label>

        {#if hasProcessor}
          <label class="map-field">
            <span>Modelo / Nombre</span>
            <input class="map-input" bind:value={processorName} />
          </label>

          <div class="output-px-row">
            <label>
              <span>Salida Ancho (px)</span>
              <input class="num-input" type="number" min="320" max="7680" step="10" bind:value={processorWidth} />
            </label>
            <label>
              <span>Salida Alto (px)</span>
              <input class="num-input" type="number" min="180" max="4320" step="10" bind:value={processorHeight} />
            </label>
          </div>

          <div class="fx-presets-row">
            <button class="mini-pill" onclick={() => { processorWidth = 1366; processorHeight = 768; }}>1366×768</button>
            <button class="mini-pill" onclick={() => { processorWidth = 1920; processorHeight = 1080; }}>1920×1080 (Full HD)</button>
            <button class="mini-pill" onclick={() => { processorWidth = 3840; processorHeight = 2160; }}>3840×2160 (4K)</button>
            <button class="mini-pill" onclick={() => { processorWidth = 1280; processorHeight = 720; }}>1280×720</button>
          </div>
        {/if}

        <div class="modal-actions" style="justify-content:flex-end;">
          <button class="btn-primary" onclick={() => (showProcessorPopup = false)}>Continuar al diseñador LED</button>
        </div>
      </div>
    </div>
  {/if}
</div>
