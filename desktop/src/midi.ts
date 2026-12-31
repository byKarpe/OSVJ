// Motor MIDI nativo para OSVJ (Web MIDI API)
// Soporta perfiles nativos Akai (APC40/mkII, APC Mini/mk2, LPD8/MPK),
// Launchpad genérico (Novation / 8×8 XY / Programmer) y MIDI Learn personalizado.

export type MidiProfileId =
  | 'auto'
  | 'akai_apc_mini'
  | 'akai_apc40'
  | 'akai_lpd8'
  | 'launchpad_generic';

export interface MidiDeviceInfo {
  id: string;
  name: string;
  manufacturer: string;
  state: string;
}

export interface MidiMessageInfo {
  type: 'noteon' | 'noteoff' | 'cc';
  channel: number; // 1..16
  number: number; // note o CC 0..127
  value: number; // velocity o valor 0..127
  deviceName: string;
  timestamp: number;
}

export type MidiAction =
  | { kind: 'triggerCell'; layer: number; column: number }
  | { kind: 'triggerColumn'; column: number }
  | { kind: 'layerOpacity'; layer: number; value: number }
  | { kind: 'master'; value: number }
  | { kind: 'crossfader'; value: number }
  | { kind: 'blackout' }
  | { kind: 'stopAll' }
  | { kind: 'playToggle' }
  | { kind: 'tapTempo' }
  | { kind: 'lightPadMovement'; index: number }
  | { kind: 'lightPadEffect'; index: number };

export interface MidiLearnBinding {
  id: string;
  label: string;
  msgType: 'noteon' | 'cc';
  channel: number;
  number: number;
  target:
    | 'master'
    | 'crossfader'
    | 'blackout'
    | 'stopAll'
    | 'playToggle'
    | 'tapTempo'
    | `layerOpacity:${number}`
    | `column:${number}`
    | `cell:${number}:${number}`;
}

export interface MidiEngineSnapshot {
  supported: boolean;
  connected: boolean;
  error: string | null;
  inputs: MidiDeviceInfo[];
  outputs: MidiDeviceInfo[];
  selectedInputId: string; // 'all' o id específico
  selectedOutputId: string; // 'auto' | 'none' | id específico
  profile: MidiProfileId;
  detectedProfile: Exclude<MidiProfileId, 'auto'>;
  ledFeedback: boolean;
  lastMessage: MidiMessageInfo | null;
  learnTarget: MidiLearnBinding['target'] | null;
  bindings: MidiLearnBinding[];
}

const STORAGE_KEY = 'osvj.midi.config.v1';

interface StoredMidiConfig {
  profile?: MidiProfileId;
  ledFeedback?: boolean;
  selectedInputId?: string;
  selectedOutputId?: string;
  bindings?: MidiLearnBinding[];
}

export const MIDI_PROFILES: { id: MidiProfileId; label: string; hint: string }[] = [
  { id: 'auto', label: 'Auto-detectar (Recomendado)', hint: 'Detecta Akai APC40/Mini/LPD8 o Launchpad por nombre USB' },
  { id: 'akai_apc_mini', label: 'Akai APC Mini / mk2 (Nativo)', hint: 'Matriz 8×8 (notas 0–63), faders CC 48–56, escenas 82–89 + LEDs' },
  { id: 'akai_apc40', label: 'Akai APC40 / mkII (Nativo)', hint: 'Matriz 8×5 (notas 0–39), faders Ch1–8 CC 7, Master CC 14, XF CC 15 + LEDs' },
  { id: 'akai_lpd8', label: 'Akai LPD8 / MPK Mini (Nativo)', hint: 'Pads 36–43 (Columnas / LightShow), Knobs CC 1–8 (Master, XF, Capas)' },
  { id: 'launchpad_generic', label: 'Launchpad Genérico (Novation / 8×8)', hint: 'Layout XY, Programmer 11–88 y pads 36–99 con LED feedback' },
];

export function detectProfileFromName(name: string): Exclude<MidiProfileId, 'auto'> {
  const lower = name.toLowerCase();
  if (lower.includes('apc40') || lower.includes('apc 40')) return 'akai_apc40';
  if (lower.includes('apc mini') || lower.includes('apcmini') || lower.includes('apc key')) {
    return 'akai_apc_mini';
  }
  if (lower.includes('akai') || lower.includes('lpd8') || lower.includes('mpk')) {
    return 'akai_lpd8';
  }
  return 'launchpad_generic';
}

type ActionListener = (action: MidiAction, raw: MidiMessageInfo) => void;
type StateListener = (snap: MidiEngineSnapshot) => void;

class OsvjMidiEngine {
  private access: MIDIAccess | null = null;
  private actionListeners = new Set<ActionListener>();
  private stateListeners = new Set<StateListener>();

  private state: MidiEngineSnapshot = {
    supported: typeof navigator !== 'undefined' && typeof navigator.requestMIDIAccess === 'function',
    connected: false,
    error: null,
    inputs: [],
    outputs: [],
    selectedInputId: 'all',
    selectedOutputId: 'auto',
    profile: 'auto',
    detectedProfile: 'launchpad_generic',
    ledFeedback: true,
    lastMessage: null,
    learnTarget: null,
    bindings: [],
  };

  constructor() {
    this.loadStored();
  }

  private loadStored() {
    if (typeof localStorage === 'undefined') return;
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (!raw) return;
      const parsed = JSON.parse(raw) as StoredMidiConfig;
      if (parsed.profile) this.state.profile = parsed.profile;
      if (typeof parsed.ledFeedback === 'boolean') this.state.ledFeedback = parsed.ledFeedback;
      if (parsed.selectedInputId) this.state.selectedInputId = parsed.selectedInputId;
      if (parsed.selectedOutputId) this.state.selectedOutputId = parsed.selectedOutputId;
      if (Array.isArray(parsed.bindings)) this.state.bindings = parsed.bindings;
    } catch {
      // ignore corrupted storage
    }
  }

  private persist() {
    if (typeof localStorage === 'undefined') return;
    try {
      const payload: StoredMidiConfig = {
        profile: this.state.profile,
        ledFeedback: this.state.ledFeedback,
        selectedInputId: this.state.selectedInputId,
        selectedOutputId: this.state.selectedOutputId,
        bindings: this.state.bindings,
      };
      localStorage.setItem(STORAGE_KEY, JSON.stringify(payload));
    } catch {
      // ignore
    }
  }

  public getSnapshot(): MidiEngineSnapshot {
    return {
      ...this.state,
      inputs: [...this.state.inputs],
      outputs: [...this.state.outputs],
      bindings: [...this.state.bindings],
    };
  }

  public subscribeState(fn: StateListener): () => void {
    this.stateListeners.add(fn);
    fn(this.getSnapshot());
    return () => this.stateListeners.delete(fn);
  }

  public subscribeActions(fn: ActionListener): () => void {
    this.actionListeners.add(fn);
    return () => this.actionListeners.delete(fn);
  }

  private emitState() {
    const snap = this.getSnapshot();
    for (const fn of this.stateListeners) fn(snap);
  }

  public async init(): Promise<boolean> {
    if (!this.state.supported) {
      this.state.error = 'Web MIDI no disponible en este entorno';
      this.emitState();
      return false;
    }
    if (this.access) {
      this.refreshPorts();
      return true;
    }
    try {
      const access = await navigator.requestMIDIAccess({ sysex: false });
      this.access = access;
      access.onstatechange = () => this.refreshPorts();
      this.state.error = null;
      this.refreshPorts();
      return true;
    } catch (err) {
      this.state.error = `No se pudo abrir MIDI: ${String(err)}`;
      this.state.connected = false;
      this.emitState();
      return false;
    }
  }

  public refreshPorts() {
    if (!this.access) return;
    const inputs: MidiDeviceInfo[] = [];
    const outputs: MidiDeviceInfo[] = [];

    for (const input of this.access.inputs.values()) {
      inputs.push({
        id: input.id,
        name: input.name || 'Dispositivo MIDI',
        manufacturer: input.manufacturer || '',
        state: input.state,
      });
      input.onmidimessage = (ev) => this.handleMidiMessage(input, ev);
    }

    for (const output of this.access.outputs.values()) {
      outputs.push({
        id: output.id,
        name: output.name || 'Salida MIDI',
        manufacturer: output.manufacturer || '',
        state: output.state,
      });
    }

    this.state.inputs = inputs;
    this.state.outputs = outputs;
    this.state.connected = inputs.some((i) => i.state === 'connected');

    const activeInput =
      this.state.selectedInputId !== 'all'
        ? inputs.find((i) => i.id === this.state.selectedInputId)
        : inputs[0];
    if (activeInput) {
      this.state.detectedProfile = detectProfileFromName(
        `${activeInput.manufacturer} ${activeInput.name}`,
      );
    }
    this.emitState();
  }

  public setProfile(profile: MidiProfileId) {
    this.state.profile = profile;
    this.persist();
    this.emitState();
  }

  public setSelectedInput(id: string) {
    this.state.selectedInputId = id;
    const found = this.state.inputs.find((i) => i.id === id);
    if (found) {
      this.state.detectedProfile = detectProfileFromName(`${found.manufacturer} ${found.name}`);
    }
    this.persist();
    this.emitState();
  }

  public setSelectedOutput(id: string) {
    this.state.selectedOutputId = id;
    this.persist();
    this.emitState();
  }

  public setLedFeedback(enabled: boolean) {
    this.state.ledFeedback = enabled;
    this.persist();
    this.emitState();
  }

  public startLearn(target: MidiLearnBinding['target'] | null) {
    this.state.learnTarget = target;
    this.emitState();
  }

  public removeBinding(id: string) {
    this.state.bindings = this.state.bindings.filter((b) => b.id !== id);
    this.persist();
    this.emitState();
  }

  public clearBindings() {
    this.state.bindings = [];
    this.persist();
    this.emitState();
  }

  private effectiveProfile(deviceName: string): Exclude<MidiProfileId, 'auto'> {
    if (this.state.profile !== 'auto') return this.state.profile;
    return detectProfileFromName(deviceName);
  }

  private handleMidiMessage(input: MIDIInput, ev: MIDIMessageEvent) {
    if (this.state.selectedInputId !== 'all' && input.id !== this.state.selectedInputId) {
      return;
    }
    const data = ev.data;
    if (!data || data.length < 2) return;
    const status = data[0];
    const cmd = status & 0xf0;
    const channel = (status & 0x0f) + 1;
    const num = data[1] ?? 0;
    const val = data[2] ?? 0;

    let type: MidiMessageInfo['type'] | null = null;
    if (cmd === 0x90 && val > 0) type = 'noteon';
    else if (cmd === 0x80 || (cmd === 0x90 && val === 0)) type = 'noteoff';
    else if (cmd === 0xb0) type = 'cc';
    if (!type) return;

    const msg: MidiMessageInfo = {
      type,
      channel,
      number: num,
      value: val,
      deviceName: input.name || 'MIDI',
      timestamp: performance.now(),
    };
    this.state.lastMessage = msg;

    // 1. Modo MIDI Learn activo
    if (this.state.learnTarget && (type === 'noteon' || type === 'cc')) {
      const target = this.state.learnTarget;
      const binding: MidiLearnBinding = {
        id: `${type}-${channel}-${num}`,
        label: describeTarget(target),
        msgType: type,
        channel,
        number: num,
        target,
      };
      this.state.bindings = [
        ...this.state.bindings.filter((b) => b.target !== target && b.id !== binding.id),
        binding,
      ];
      this.state.learnTarget = null;
      this.persist();
      this.emitState();
      return;
    }

    this.emitState();

    // 2. Primero verificar mapeos personalizados de MIDI Learn
    if (type === 'noteon' || type === 'cc') {
      const custom = this.state.bindings.find(
        (b) => b.msgType === type && b.channel === channel && b.number === num,
      );
      if (custom) {
        const action = bindingToAction(custom.target, val);
        if (action) this.dispatchAction(action, msg);
        return;
      }
    }

    // 3. Traducción nativa según perfil (Akai / Launchpad genérico)
    const profile = this.effectiveProfile(`${input.manufacturer || ''} ${input.name || ''}`);
    const actions = translateProfileMessage(profile, msg);
    for (const action of actions) {
      this.dispatchAction(action, msg);
    }
  }

  private dispatchAction(action: MidiAction, raw: MidiMessageInfo) {
    for (const fn of this.actionListeners) fn(action, raw);
  }

  /**
   * Envía LED Feedback a la matriz del controlador (Akai APC Mini / APC40 / Launchpad).
   * `grid[layer][column]` => `'off' | 'filled' | 'playing' | 'selected'`
   */
  public syncMatrixLeds(grid: ('off' | 'filled' | 'playing' | 'selected')[][]) {
    if (!this.access || !this.state.ledFeedback) return;
    const outputs = Array.from(this.access.outputs.values()).filter((o) => o.state === 'connected');
    const targets =
      this.state.selectedOutputId === 'none'
        ? []
        : this.state.selectedOutputId === 'auto'
          ? outputs
          : outputs.filter((o) => o.id === this.state.selectedOutputId);

    for (const out of targets) {
      const profile = this.effectiveProfile(`${out.manufacturer || ''} ${out.name || ''}`);
      if (profile === 'akai_lpd8') continue;

      const maxRows = profile === 'akai_apc40' ? 5 : 8;
      const rows = Math.min(maxRows, grid.length);
      for (let layer = 0; layer < rows; layer += 1) {
        const cols = Math.min(8, grid[layer]?.length ?? 0);
        for (let col = 0; col < cols; col += 1) {
          const cellState = grid[layer][col];
          const note = matrixToLedNote(profile, layer, col, maxRows);
          if (note === null) continue;
          const vel = ledColorVelocity(profile, cellState);
          try {
            out.send([0x90, note, vel]);
          } catch {
            // ignore port disconnect
          }
        }
      }
    }
  }
}

function describeTarget(target: MidiLearnBinding['target']): string {
  if (target === 'master') return 'Maestro (Opacidad)';
  if (target === 'crossfader') return 'Crossfader A/B';
  if (target === 'blackout') return 'Blackout (B)';
  if (target === 'stopAll') return 'Quitar todo (X)';
  if (target === 'playToggle') return 'Play / Pausa';
  if (target === 'tapTempo') return 'Tap Tempo';
  if (target.startsWith('layerOpacity:')) return `Opacidad Capa ${Number(target.split(':')[1]) + 1}`;
  if (target.startsWith('column:')) return `Lanzar Columna ${Number(target.split(':')[1]) + 1}`;
  if (target.startsWith('cell:')) {
    const [, l, c] = target.split(':');
    return `Celda C${Number(l) + 1} · Col ${Number(c) + 1}`;
  }
  return target;
}

function bindingToAction(target: MidiLearnBinding['target'], val: number): MidiAction | null {
  const norm = Math.max(0, Math.min(1, val / 127));
  if (target === 'master') return { kind: 'master', value: norm };
  if (target === 'crossfader') return { kind: 'crossfader', value: norm };
  if (target === 'blackout') return { kind: 'blackout' };
  if (target === 'stopAll') return { kind: 'stopAll' };
  if (target === 'playToggle') return { kind: 'playToggle' };
  if (target === 'tapTempo') return { kind: 'tapTempo' };
  if (target.startsWith('layerOpacity:')) {
    return { kind: 'layerOpacity', layer: Number(target.split(':')[1]) || 0, value: norm };
  }
  if (target.startsWith('column:')) {
    return { kind: 'triggerColumn', column: Number(target.split(':')[1]) || 0 };
  }
  if (target.startsWith('cell:')) {
    const [, l, c] = target.split(':');
    return { kind: 'triggerCell', layer: Number(l) || 0, column: Number(c) || 0 };
  }
  return null;
}

function translateProfileMessage(
  profile: Exclude<MidiProfileId, 'auto'>,
  msg: MidiMessageInfo,
): MidiAction[] {
  const actions: MidiAction[] = [];

  if (profile === 'akai_apc_mini') {
    if (msg.type === 'cc') {
      if (msg.number >= 48 && msg.number <= 55) {
        actions.push({ kind: 'layerOpacity', layer: msg.number - 48, value: msg.value / 127 });
      } else if (msg.number === 56) {
        actions.push({ kind: 'master', value: msg.value / 127 });
      }
      return actions;
    }
    if (msg.type === 'noteon') {
      // Matriz 8x8: nota 0..63 (fila superior 56..63 => capa 0)
      if (msg.number >= 0 && msg.number <= 63) {
        const bottomRow = Math.floor(msg.number / 8);
        const col = msg.number % 8;
        const layer = 7 - bottomRow;
        actions.push({ kind: 'triggerCell', layer, column: col });
        if (layer === 0) actions.push({ kind: 'lightPadMovement', index: col });
        else if (layer === 1) actions.push({ kind: 'lightPadEffect', index: col });
      } else if (msg.number >= 82 && msg.number <= 89) {
        actions.push({ kind: 'triggerColumn', column: msg.number - 82 });
      } else if (msg.number === 98) {
        actions.push({ kind: 'stopAll' });
      } else if (msg.number === 64) {
        actions.push({ kind: 'blackout' });
      }
    }
    return actions;
  }

  if (profile === 'akai_apc40') {
    if (msg.type === 'cc') {
      if (msg.number === 7 && msg.channel >= 1 && msg.channel <= 8) {
        actions.push({ kind: 'layerOpacity', layer: msg.channel - 1, value: msg.value / 127 });
      } else if (msg.number === 14) {
        actions.push({ kind: 'master', value: msg.value / 127 });
      } else if (msg.number === 15) {
        actions.push({ kind: 'crossfader', value: msg.value / 127 });
      }
      return actions;
    }
    if (msg.type === 'noteon') {
      // APC40 mkII matriz 8x5: notas 0..39 (fila superior 32..39 => capa 0)
      if (msg.number >= 0 && msg.number <= 39) {
        const bottomRow = Math.floor(msg.number / 8);
        const col = msg.number % 8;
        const layer = 4 - bottomRow;
        actions.push({ kind: 'triggerCell', layer, column: col });
        if (layer === 0) actions.push({ kind: 'lightPadMovement', index: col });
        else if (layer === 1) actions.push({ kind: 'lightPadEffect', index: col });
      } else if (msg.number >= 82 && msg.number <= 86) {
        actions.push({ kind: 'triggerColumn', column: msg.number - 82 });
      } else if (msg.number === 81) {
        actions.push({ kind: 'stopAll' });
      } else if (msg.number === 91) {
        actions.push({ kind: 'playToggle' });
      } else if (msg.number === 99) {
        actions.push({ kind: 'tapTempo' });
      }
    }
    return actions;
  }

  if (profile === 'akai_lpd8') {
    if (msg.type === 'cc') {
      if (msg.number === 1) actions.push({ kind: 'master', value: msg.value / 127 });
      else if (msg.number === 2) actions.push({ kind: 'crossfader', value: msg.value / 127 });
      else if (msg.number >= 3 && msg.number <= 8) {
        actions.push({ kind: 'layerOpacity', layer: msg.number - 3, value: msg.value / 127 });
      }
      return actions;
    }
    if (msg.type === 'noteon' && msg.number >= 36 && msg.number <= 43) {
      const idx = msg.number - 36;
      actions.push({ kind: 'triggerColumn', column: idx });
      actions.push({ kind: 'lightPadEffect', index: idx });
    }
    return actions;
  }

  // Launchpad Genérico (Novation Launchpad Mini/S/MK2/X/Pro + controladores 8×8 genéricos)
  if (msg.type === 'cc') {
    if (msg.number === 104 && msg.value > 0) actions.push({ kind: 'playToggle' });
    else if (msg.number === 105 && msg.value > 0) actions.push({ kind: 'stopAll' });
    else if (msg.number === 106 && msg.value > 0) actions.push({ kind: 'blackout' });
    else if (msg.number === 107 && msg.value > 0) actions.push({ kind: 'tapTempo' });
    else if (msg.number === 7) actions.push({ kind: 'master', value: msg.value / 127 });
    else if (msg.number === 15) actions.push({ kind: 'crossfader', value: msg.value / 127 });
    return actions;
  }

  if (msg.type === 'noteon') {
    // 1) Launchpad Programmer / MK2 / X (11..88, decenas=fila 1..8, unidades=col 1..8, col 9 = scene launch)
    const tens = Math.floor(msg.number / 10);
    const ones = msg.number % 10;
    if (tens >= 1 && tens <= 8 && ones >= 1 && ones <= 8) {
      const layer = 8 - tens;
      const col = ones - 1;
      actions.push({ kind: 'triggerCell', layer, column: col });
      if (layer === 0) actions.push({ kind: 'lightPadMovement', index: col });
      else if (layer === 1) actions.push({ kind: 'lightPadEffect', index: col });
      return actions;
    }
    if (tens >= 1 && tens <= 8 && ones === 9) {
      actions.push({ kind: 'triggerColumn', column: 8 - tens });
      return actions;
    }
    // 2) Launchpad S / Mini clásico XY (row * 16 + col)
    const row16 = Math.floor(msg.number / 16);
    const col16 = msg.number % 16;
    if (row16 >= 0 && row16 <= 7 && col16 >= 0 && col16 <= 7) {
      actions.push({ kind: 'triggerCell', layer: row16, column: col16 });
      if (row16 === 0) actions.push({ kind: 'lightPadMovement', index: col16 });
      else if (row16 === 1) actions.push({ kind: 'lightPadEffect', index: col16 });
      return actions;
    }
    if (row16 >= 0 && row16 <= 7 && col16 === 8) {
      actions.push({ kind: 'triggerColumn', column: row16 });
      return actions;
    }
  }

  return actions;
}

function matrixToLedNote(
  profile: Exclude<MidiProfileId, 'auto'>,
  layer: number,
  col: number,
  maxRows: number,
): number | null {
  if (profile === 'akai_apc_mini' || profile === 'akai_apc40') {
    const bottomRow = maxRows - 1 - layer;
    if (bottomRow < 0) return null;
    return bottomRow * 8 + col;
  }
  if (profile === 'launchpad_generic') {
    // Programmer / MK2 / X layout 11..88
    const tens = 8 - layer;
    if (tens < 1 || tens > 8) return null;
    return tens * 10 + (col + 1);
  }
  return null;
}

function ledColorVelocity(
  profile: Exclude<MidiProfileId, 'auto'>,
  cell: 'off' | 'filled' | 'playing' | 'selected',
): number {
  if (cell === 'off') return 0;
  if (profile === 'akai_apc_mini') {
    if (cell === 'playing') return 1; // Verde
    if (cell === 'selected') return 5; // Amarillo
    return 3; // Rojo (clip cargado)
  }
  if (profile === 'akai_apc40') {
    if (cell === 'playing') return 21; // Verde brillante
    if (cell === 'selected') return 45; // Azul
    return 5; // Rojo
  }
  // Launchpad genérico (MK2/X/Pro paleta estándar)
  if (cell === 'playing') return 21; // Verde
  if (cell === 'selected') return 45; // Azul/Cian
  return 5; // Rojo/Magenta
}

export const midiEngine = new OsvjMidiEngine();
