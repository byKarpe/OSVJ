export type TrussKind = 'horizontal' | 'vertical' | 'arch' | 'booth';

export type FixtureMount = 'hanging' | 'floor' | 'totem';

export interface StageTruss {
  id: string;
  name: string;
  kind: TrussKind;
  /** Longitud del tramo horizontal / arco / cabina en metros (1..20 m) */
  lengthM: number;
  /** Altura de montaje o altura de torre/tótem en metros (0.5..10 m) */
  heightM: number;
  /** Posición X del centro en metros (-10..+10) */
  x: number;
  /** Posición Y base o altura en metros (0..10) */
  y: number;
  /** Profundidad Z en metros (-8..+6) */
  z: number;
  /** Rotación sobre el eje Y en grados (-180..+180) */
  rotY: number;
}

export interface FixturePlacement {
  x: number;
  y: number;
  z: number;
  mount: FixtureMount;
  trussId: string | null;
}

export interface StageDesign {
  version: 1;
  trusses: StageTruss[];
  placements: Record<string, FixturePlacement>;
}

const STORAGE_KEY = 'osvj.lightshow.stage3d.v1';

export function presetStageDesign(preset: 'club' | 'festival' | 'totem' | 'empty'): StageDesign {
  if (preset === 'empty') {
    return { version: 1, trusses: [], placements: {} };
  }
  if (preset === 'totem') {
    return {
      version: 1,
      trusses: [
        { id: 't-totem-1', name: 'Tótem Izq Ext', kind: 'vertical', lengthM: 0.35, heightM: 2.4, x: -4.2, y: 0, z: -2.0, rotY: 0 },
        { id: 't-totem-2', name: 'Tótem Izq Int', kind: 'vertical', lengthM: 0.35, heightM: 2.0, x: -2.2, y: 0, z: -2.5, rotY: 0 },
        { id: 't-totem-3', name: 'Tótem Der Int', kind: 'vertical', lengthM: 0.35, heightM: 2.0, x: 2.2, y: 0, z: -2.5, rotY: 0 },
        { id: 't-totem-4', name: 'Tótem Der Ext', kind: 'vertical', lengthM: 0.35, heightM: 2.4, x: 4.2, y: 0, z: -2.0, rotY: 0 },
        { id: 't-booth-1', name: 'Cabina DJ', kind: 'booth', lengthM: 3.2, heightM: 1.1, x: 0, y: 0, z: -2.6, rotY: 0 },
      ],
      placements: {},
    };
  }
  if (preset === 'festival') {
    return {
      version: 1,
      trusses: [
        { id: 't-back', name: 'Puente Trasero 10m', kind: 'horizontal', lengthM: 10, heightM: 5.0, x: 0, y: 5.0, z: -3.2, rotY: 0 },
        { id: 't-front', name: 'Puente Frontal 8m', kind: 'horizontal', lengthM: 8, heightM: 4.4, x: 0, y: 4.4, z: 0.6, rotY: 0 },
        { id: 't-tower-l', name: 'Torre Izquierda', kind: 'vertical', lengthM: 0.4, heightM: 5.0, x: -5.0, y: 0, z: -3.2, rotY: 0 },
        { id: 't-tower-r', name: 'Torre Derecha', kind: 'vertical', lengthM: 0.4, heightM: 5.0, x: 5.0, y: 0, z: -3.2, rotY: 0 },
        { id: 't-booth', name: 'Cabina DJ', kind: 'booth', lengthM: 3.8, heightM: 1.15, x: 0, y: 0, z: -2.8, rotY: 0 },
      ],
      placements: {},
    };
  }
  // 'club' (predeterminado)
  return {
    version: 1,
    trusses: [
      { id: 't-main', name: 'Puente Principal 8m', kind: 'horizontal', lengthM: 8, heightM: 4.35, x: 0, y: 4.35, z: -2.2, rotY: 0 },
      { id: 't-tower-l', name: 'Torre Izquierda', kind: 'vertical', lengthM: 0.35, heightM: 4.35, x: -4.0, y: 0, z: -2.2, rotY: 0 },
      { id: 't-tower-r', name: 'Torre Derecha', kind: 'vertical', lengthM: 0.35, heightM: 4.35, x: 4.0, y: 0, z: -2.2, rotY: 0 },
      { id: 't-booth', name: 'Cabina DJ', kind: 'booth', lengthM: 3.4, heightM: 1.1, x: 0, y: 0, z: -2.6, rotY: 0 },
    ],
    placements: {},
  };
}

export function loadStageDesign(): StageDesign {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<StageDesign>;
      if (parsed && Array.isArray(parsed.trusses) && typeof parsed.placements === 'object' && parsed.placements) {
        return {
          version: 1,
          trusses: parsed.trusses,
          placements: parsed.placements,
        };
      }
    }
  } catch {
    // ignore corrupted storage
  }
  return presetStageDesign('club');
}

export function saveStageDesign(design: StageDesign): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(design));
  } catch {
    // ignore storage quota errors
  }
}

export function clampCoord(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.max(min, Math.min(max, Math.round(value * 100) / 100));
}

/**
 * Calcula los extremos 3D `[ax, ay, az]` y `[bx, by, bz]` de un truss horizontal
 * tomando en cuenta su longitud en metros y rotación Y.
 */
export function horizontalTrussEndpoints(t: StageTruss): {
  a: [number, number, number];
  b: [number, number, number];
} {
  const half = Math.max(0.5, t.lengthM) * 0.5;
  const rad = (t.rotY * Math.PI) / 180;
  const dx = Math.cos(rad) * half;
  const dz = Math.sin(rad) * half;
  const y = t.heightM;
  return {
    a: [t.x - dx, y, t.z - dz],
    b: [t.x + dx, y, t.z + dz],
  };
}

/**
 * Ajusta magnéticamente una posición 3D (x, y, z) al truss más cercano si está
 * dentro del radio `thresholdM`.
 */
export function snapToTruss(
  x: number,
  y: number,
  z: number,
  trusses: StageTruss[],
  thresholdM = 1.05,
): FixturePlacement {
  let bestDist = thresholdM;
  let best: FixturePlacement | null = null;

  for (const t of trusses) {
    if (t.kind === 'horizontal') {
      const { a, b } = horizontalTrussEndpoints(t);
      const abx = b[0] - a[0];
      const abz = b[2] - a[2];
      const lenSq = abx * abx + abz * abz || 1;
      const u = Math.max(0, Math.min(1, ((x - a[0]) * abx + (z - a[2]) * abz) / lenSq));
      const px = a[0] + abx * u;
      const pz = a[2] + abz * u;
      const py = t.heightM;
      const d = Math.hypot(x - px, z - pz);
      if (d < bestDist) {
        bestDist = d;
        best = {
          x: clampCoord(px, -10, 10),
          y: clampCoord(py - 0.15, 0.25, 10),
          z: clampCoord(pz, -8, 6),
          mount: 'hanging',
          trussId: t.id,
        };
      }
    } else if (t.kind === 'vertical') {
      const d = Math.hypot(x - t.x, z - t.z);
      if (d < Math.min(bestDist, 0.9)) {
        bestDist = d;
        best = {
          x: clampCoord(t.x, -10, 10),
          y: clampCoord(t.heightM + 0.18, 0.25, 10),
          z: clampCoord(t.z, -8, 6),
          mount: 'totem',
          trussId: t.id,
        };
      }
    } else if (t.kind === 'arch') {
      const rad = (t.rotY * Math.PI) / 180;
      const cosR = Math.cos(rad);
      const sinR = Math.sin(rad);
      const rx = (x - t.x) * cosR + (z - t.z) * sinR;
      const rz = -(x - t.x) * sinR + (z - t.z) * cosR;
      const halfSpan = Math.max(1, t.lengthM * 0.5);
      const u = Math.max(-1, Math.min(1, rx / halfSpan));
      const localX = u * halfSpan;
      const localY = Math.max(0.3, Math.sqrt(Math.max(0, 1 - u * u)) * t.heightM);
      const wx = t.x + localX * cosR;
      const wz = t.z + localX * sinR;
      const d = Math.abs(rz) + Math.max(0, Math.abs(rx) - halfSpan);
      if (d < bestDist) {
        bestDist = d;
        best = {
          x: clampCoord(wx, -10, 10),
          y: clampCoord(localY, 0.3, 10),
          z: clampCoord(wz, -8, 6),
          mount: 'hanging',
          trussId: t.id,
        };
      }
    }
  }

  if (best) return best;

  const finalY = clampCoord(y, 0.28, 10);
  return {
    x: clampCoord(x, -10, 10),
    y: finalY,
    z: clampCoord(z, -8, 6),
    mount: finalY < 0.8 ? 'floor' : 'hanging',
    trussId: null,
  };
}

/**
 * Posición automática para un fixture que todavía no fue arrastrado manualmente
 * en el Diseñador 3D.
 */
export function defaultPlacementForIndex(
  index: number,
  count: number,
  trusses: StageTruss[],
): FixturePlacement {
  const n = Math.max(1, count);
  const u = n === 1 ? 0 : (index / (n - 1)) * 2 - 1;
  const mainHorizontal = trusses.find((t) => t.kind === 'horizontal');
  if (mainHorizontal) {
    const { a, b } = horizontalTrussEndpoints(mainHorizontal);
    const frac = (u + 1) * 0.5;
    // Dejar margen de 8% en extremos del truss
    const padded = 0.08 + frac * 0.84;
    return {
      x: clampCoord(a[0] + (b[0] - a[0]) * padded, -10, 10),
      y: clampCoord(mainHorizontal.heightM - 0.15, 0.28, 10),
      z: clampCoord(a[2] + (b[2] - a[2]) * padded, -8, 6),
      mount: 'hanging',
      trussId: mainHorizontal.id,
    };
  }
  const totems = trusses.filter((t) => t.kind === 'vertical');
  if (totems.length > 0) {
    const t = totems[index % totems.length];
    return {
      x: t.x,
      y: clampCoord(t.heightM + 0.18, 0.28, 10),
      z: t.z,
      mount: 'totem',
      trussId: t.id,
    };
  }
  return {
    x: clampCoord(u * 4.2, -10, 10),
    y: 4.2,
    z: -2.2,
    mount: 'hanging',
    trussId: null,
  };
}
