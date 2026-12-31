import { invoke } from '@tauri-apps/api/core';

export interface DxvProbeInfo {
  is_dxv: boolean;
  resolved_path: string;
  width: number;
  height: number;
  frames: number;
  fps: number;
  duration_secs: number;
}

const probeCache = new Map<string, DxvProbeInfo>();
const probeInFlight = new Map<string, Promise<DxvProbeInfo | null>>();
const invalidationListeners = new Set<(path?: string) => void>();

export function subscribeDxvInvalidation(fn: (path?: string) => void): () => void {
  invalidationListeners.add(fn);
  return () => invalidationListeners.delete(fn);
}

/**
 * Consulta (con caché) si un vídeo es DXV3 o tiene versión DXV3 en caché.
 */
export async function probeDxv(path: string): Promise<DxvProbeInfo | null> {
  if (!path) return null;
  const cached = probeCache.get(path);
  if (cached) return cached;
  const pending = probeInFlight.get(path);
  if (pending) return pending;

  const req = invoke<DxvProbeInfo>('dxv_probe', { path })
    .then((info) => {
      probeCache.set(path, info);
      probeInFlight.delete(path);
      return info;
    })
    .catch(() => {
      probeInFlight.delete(path);
      return null;
    });
  probeInFlight.set(path, req);
  return req;
}

export function invalidateDxvCache(path?: string) {
  if (path) probeCache.delete(path);
  else probeCache.clear();
  for (const fn of invalidationListeners) fn(path);
}

export function getCachedDxvProbe(path: string | null): DxvProbeInfo | null {
  if (!path) return null;
  return probeCache.get(path) ?? null;
}

/**
 * Registro compartido de canvas WebGL2 DXV3 por capa para que
 * `MappedOutputCanvas` reutilice la textura GPU sin decodificar dos veces.
 */
const activeDxvCanvases = new Map<number, HTMLCanvasElement>();

export function registerDxvLayerCanvas(layerIndex: number, canvas: HTMLCanvasElement | null) {
  if (canvas) activeDxvCanvases.set(layerIndex, canvas);
  else activeDxvCanvases.delete(layerIndex);
}

export function getDxvLayerCanvas(layerIndex: number): HTMLCanvasElement | null {
  return activeDxvCanvases.get(layerIndex) ?? null;
}

export interface ParsedDxvFrame {
  format: 1 | 3 | 4; // 1 = BC1/DXT1, 3 = BC3/DXT5, 4 = RGBA fallback
  width: number;
  height: number;
  texWidth: number;
  texHeight: number;
  blocks: Uint8Array;
}

export async function fetchDxvGpuFrame(
  resolvedPath: string,
  frame: number,
  rgba = false,
): Promise<ParsedDxvFrame | null> {
  try {
    const raw = await invoke<ArrayBuffer | Uint8Array | number[]>('dxv_get_frame', {
      path: resolvedPath,
      frame,
      rgba,
    });
    let bytes: Uint8Array;
    if (raw instanceof ArrayBuffer) {
      bytes = new Uint8Array(raw);
    } else if (raw instanceof Uint8Array) {
      bytes = raw;
    } else if (Array.isArray(raw)) {
      bytes = new Uint8Array(raw);
    } else {
      return null;
    }
    if (bytes.byteLength < 24) return null;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    // Magic "DXVG" = 0x44, 0x58, 0x56, 0x47
    if (
      view.getUint8(0) !== 0x44 ||
      view.getUint8(1) !== 0x58 ||
      view.getUint8(2) !== 0x56 ||
      view.getUint8(3) !== 0x47
    ) {
      return null;
    }
    const fmt = view.getUint32(4, true);
    const width = view.getUint32(8, true);
    const height = view.getUint32(12, true);
    const texWidth = view.getUint32(16, true);
    const texHeight = view.getUint32(20, true);
    const blocks = bytes.subarray(24);
    return {
      format: fmt === 4 ? 4 : fmt === 3 ? 3 : 1,
      width,
      height,
      texWidth,
      texHeight,
      blocks,
    };
  } catch {
    return null;
  }
}

const VERT_SRC = `#version 300 es
in vec2 a_pos;
out vec2 v_uv;
void main() {
  v_uv = vec2(a_pos.x * 0.5 + 0.5, 0.5 - a_pos.y * 0.5);
  gl_Position = vec4(a_pos, 0.0, 1.0);
}`;

const FRAG_SRC = `#version 300 es
precision mediump float;
uniform sampler2D u_tex;
uniform vec2 u_uvScale;
in vec2 v_uv;
out vec4 outColor;
void main() {
  outColor = texture(u_tex, v_uv * u_uvScale);
}`;

export class WebGlDxvRenderer {
  private gl: WebGL2RenderingContext;
  private ext: WEBGL_compressed_texture_s3tc | null;
  private program: WebGLProgram;
  private texture: WebGLTexture;
  private uUvScale: WebGLUniformLocation | null;
  private vao: WebGLVertexArrayObject | null;

  constructor(canvas: HTMLCanvasElement) {
    const gl = canvas.getContext('webgl2', {
      alpha: true,
      premultipliedAlpha: true,
      antialias: false,
      powerPreference: 'high-performance',
      preserveDrawingBuffer: true,
    });
    if (!gl) throw new Error('WebGL2 no disponible');
    this.gl = gl;
    this.ext = gl.getExtension('WEBGL_compressed_texture_s3tc');

    const vs = this.compile(gl.VERTEX_SHADER, VERT_SRC);
    const fs = this.compile(gl.FRAGMENT_SHADER, FRAG_SRC);
    const prog = gl.createProgram();
    if (!prog) throw new Error('No se pudo crear programa WebGL2');
    gl.attachShader(prog, vs);
    gl.attachShader(prog, fs);
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
      throw new Error(gl.getProgramInfoLog(prog) || 'Error enlazando shader DXV3');
    }
    this.program = prog;
    this.uUvScale = gl.getUniformLocation(prog, 'u_uvScale');

    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(
      gl.ARRAY_BUFFER,
      new Float32Array([-1, -1, 1, -1, -1, 1, -1, 1, 1, -1, 1, 1]),
      gl.STATIC_DRAW,
    );
    const loc = gl.getAttribLocation(prog, 'a_pos');
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
    this.vao = vao;

    const tex = gl.createTexture();
    if (!tex) throw new Error('No se pudo crear textura GPU');
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    this.texture = tex;
  }

  public get supportsS3tc(): boolean {
    return this.ext !== null;
  }

  private compile(type: number, src: string): WebGLShader {
    const shader = this.gl.createShader(type);
    if (!shader) throw new Error('No se pudo crear shader');
    this.gl.shaderSource(shader, src);
    this.gl.compileShader(shader);
    if (!this.gl.getShaderParameter(shader, this.gl.COMPILE_STATUS)) {
      throw new Error(this.gl.getShaderInfoLog(shader) || 'Error compilando shader');
    }
    return shader;
  }

  public drawFrame(frame: ParsedDxvFrame): boolean {
    const gl = this.gl;
    const canvas = gl.canvas as HTMLCanvasElement;
    if (canvas.width !== frame.width || canvas.height !== frame.height) {
      canvas.width = frame.width;
      canvas.height = frame.height;
    }
    gl.viewport(0, 0, frame.width, frame.height);
    gl.bindTexture(gl.TEXTURE_2D, this.texture);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);

    if (frame.format === 4) {
      gl.texImage2D(
        gl.TEXTURE_2D,
        0,
        gl.RGBA,
        frame.width,
        frame.height,
        0,
        gl.RGBA,
        gl.UNSIGNED_BYTE,
        frame.blocks,
      );
    } else if (this.ext) {
      const internalFormat =
        frame.format === 3
          ? this.ext.COMPRESSED_RGBA_S3TC_DXT5_EXT
          : this.ext.COMPRESSED_RGB_S3TC_DXT1_EXT;
      gl.compressedTexImage2D(
        gl.TEXTURE_2D,
        0,
        internalFormat,
        frame.texWidth,
        frame.texHeight,
        0,
        frame.blocks,
      );
      if (gl.getError() !== gl.NO_ERROR) {
        return false;
      }
    } else {
      return false;
    }

    gl.useProgram(this.program);
    gl.bindVertexArray(this.vao);
    if (this.uUvScale) {
      gl.uniform2f(
        this.uUvScale,
        frame.width / Math.max(1, frame.texWidth),
        frame.height / Math.max(1, frame.texHeight),
      );
    }
    gl.drawArrays(gl.TRIANGLES, 0, 6);
    return true;
  }

  public destroy() {
    this.gl.deleteTexture(this.texture);
    this.gl.deleteProgram(this.program);
    if (this.vao) this.gl.deleteVertexArray(this.vao);
  }
}
