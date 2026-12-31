// Gestor unificado de entradas de vídeo en vivo por MediaStream:
// - Capturadoras externas USB/HDMI (Elgato, Cam Link, Blackmagic, UVC, OBS Virtual Cam)
// - Cámaras móviles recibidas por WebRTC (iPhone Web App & App Android)

export interface CaptureDeviceInfo {
  deviceId: string;
  label: string;
}

const activeStreams = new Map<string, MediaStream>();
const pendingCapture = new Map<string, Promise<MediaStream | null>>();
const streamListeners = new Set<() => void>();

function notifyStreamChange() {
  for (const fn of streamListeners) fn();
}

export function subscribeLiveStreams(fn: () => void): () => void {
  streamListeners.add(fn);
  return () => streamListeners.delete(fn);
}

/**
 * Enumera todas las capturadoras externas y cámaras conectadas en Windows.
 */
export async function listCaptureDevices(): Promise<CaptureDeviceInfo[]> {
  if (typeof navigator === 'undefined' || !navigator.mediaDevices?.enumerateDevices) {
    return [];
  }
  try {
    let devices = await navigator.mediaDevices.enumerateDevices();
    let videos = devices.filter((d) => d.kind === 'videoinput');
    // Si las etiquetas vienen vacías porque aún no hay permiso, pedimos permiso breve y cerramos.
    if (videos.length > 0 && videos.every((d) => !d.label)) {
      try {
        const tmp = await navigator.mediaDevices.getUserMedia({ video: true, audio: false });
        tmp.getTracks().forEach((t) => t.stop());
        devices = await navigator.mediaDevices.enumerateDevices();
        videos = devices.filter((d) => d.kind === 'videoinput');
      } catch {
        // Sin permiso explícito, seguimos devolviendo IDs con nombre genérico.
      }
    }
    return videos.map((d, idx) => ({
      deviceId: d.deviceId,
      label: d.label || `Capturadora / Cámara ${idx + 1}`,
    }));
  } catch {
    return [];
  }
}

/**
 * Obtiene o abre el MediaStream compartido de una capturadora USB/HDMI.
 */
export async function acquireCaptureStream(deviceId: string): Promise<MediaStream | null> {
  const key = `capture:${deviceId}`;
  const existing = activeStreams.get(key);
  if (existing && existing.active) return existing;
  const inflight = pendingCapture.get(key);
  if (inflight) return inflight;

  const promise = (async () => {
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        video: {
          deviceId: { exact: deviceId },
          width: { ideal: 1920 },
          height: { ideal: 1080 },
          frameRate: { ideal: 60 },
        },
        audio: false,
      });
      activeStreams.set(key, stream);
      notifyStreamChange();
      return stream;
    } catch {
      try {
        // Fallback sin restricciones estrictas de 1080p60
        const stream = await navigator.mediaDevices.getUserMedia({
          video: { deviceId: { exact: deviceId } },
          audio: false,
        });
        activeStreams.set(key, stream);
        notifyStreamChange();
        return stream;
      } catch {
        return null;
      }
    } finally {
      pendingCapture.delete(key);
    }
  })();

  pendingCapture.set(key, promise);
  return promise;
}

/**
 * Registra un MediaStream externo (por ejemplo, una cámara móvil WebRTC).
 */
export function registerExternalStream(key: string, stream: MediaStream | null) {
  const prev = activeStreams.get(key);
  if (prev && prev !== stream) {
    prev.getTracks().forEach((t) => t.stop());
  }
  if (stream) {
    activeStreams.set(key, stream);
  } else {
    activeStreams.delete(key);
  }
  notifyStreamChange();
}

export function getLiveStream(key: string | null): MediaStream | null {
  if (!key) return null;
  const s = activeStreams.get(key);
  return s && s.active ? s : null;
}

export function releaseLiveStream(key: string) {
  const s = activeStreams.get(key);
  if (s) {
    s.getTracks().forEach((t) => t.stop());
    activeStreams.delete(key);
    notifyStreamChange();
  }
}

/**
 * Acción Svelte para enlazar un MediaStream (capturadora o móvil) a un <video>.
 */
export function attachMediaStream(
  node: HTMLVideoElement,
  params: { key: string | null; shouldPlay: boolean },
) {
  let currentKey = params.key;
  let currentPlay = params.shouldPlay;

  const sync = () => {
    if (!currentKey) {
      node.srcObject = null;
      return;
    }
    const existing = getLiveStream(currentKey);
    if (existing) {
      if (node.srcObject !== existing) node.srcObject = existing;
      if (currentPlay && node.paused) void node.play().catch(() => {});
      else if (!currentPlay && !node.paused) node.pause();
    } else if (currentKey.startsWith('capture:')) {
      const devId = currentKey.slice('capture:'.length);
      void acquireCaptureStream(devId).then((stream) => {
        if (stream && currentKey === `capture:${devId}`) {
          node.srcObject = stream;
          if (currentPlay) void node.play().catch(() => {});
        }
      });
    }
  };

  const unsub = subscribeLiveStreams(sync);
  sync();

  return {
    update(next: { key: string | null; shouldPlay: boolean }) {
      currentKey = next.key;
      currentPlay = next.shouldPlay;
      sync();
    },
    destroy() {
      unsub();
      node.srcObject = null;
    },
  };
}
