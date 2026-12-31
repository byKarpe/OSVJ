// Receptor WebRTC + Fallback directo WebSocket para Cámaras Móviles (iPhone Web App & App Android).
// Conecta al hub WebSocket local de Rust (ws://127.0.0.1:<port>/ws) y registra
// cada MediaStream entrante en `liveCapture.ts` bajo la clave `mobile:<peerId>`.

import { registerExternalStream } from './liveCapture';

export interface ConnectedMobileCam {
  id: string;
  name: string;
  state: 'connecting' | 'connected' | 'disconnected';
  transport?: 'webrtc' | 'ws';
}

interface PeerEntry {
  pc: RTCPeerConnection | null;
  info: ConnectedMobileCam;
  fallbackCanvas?: HTMLCanvasElement;
  fallbackCtx?: CanvasRenderingContext2D | null;
  fallbackImg?: HTMLImageElement;
}

type Listener = (cams: ConnectedMobileCam[]) => void;

class MobileCamReceiver {
  private ws: WebSocket | null = null;
  private peers = new Map<string, PeerEntry>();
  private listeners = new Set<Listener>();

  public subscribe(fn: Listener): () => void {
    this.listeners.add(fn);
    fn(this.list());
    return () => this.listeners.delete(fn);
  }

  public list(): ConnectedMobileCam[] {
    return Array.from(this.peers.values()).map((p) => ({ ...p.info }));
  }

  private emit() {
    const snapshot = this.list();
    for (const fn of this.listeners) fn(snapshot);
  }

  public connectHub(hostWsUrl: string) {
    if (this.ws && this.ws.readyState <= 1) {
      if (this.ws.readyState === 1) {
        this.ws.send(JSON.stringify({ type: 'host-ready' }));
      }
      return;
    }
    const ws = new WebSocket(hostWsUrl);
    this.ws = ws;

    ws.onopen = () => {
      ws.send(JSON.stringify({ type: 'host-ready' }));
    };

    ws.onmessage = async (ev) => {
      try {
        const msg = JSON.parse(String(ev.data)) as {
          type?: string;
          from?: string;
          name?: string;
          sdp?: string;
          data?: string;
          candidate?: RTCIceCandidateInit;
        };
        if (!msg.from || !msg.type) return;

        if (msg.type === 'phone-hello') {
          this.ensurePeer(msg.from, msg.name || 'Cámara Móvil');
        } else if (msg.type === 'offer' && msg.sdp) {
          await this.handleOffer(msg.from, msg.name || 'Cámara Móvil', msg.sdp);
        } else if (msg.type === 'ice' && msg.candidate) {
          const entry = this.peers.get(msg.from);
          if (entry?.pc) {
            await entry.pc.addIceCandidate(msg.candidate).catch(() => {});
          }
        } else if (msg.type === 'frame' && msg.data) {
          this.handleFallbackFrame(msg.from, msg.name || 'Cámara Móvil', msg.data);
        } else if (msg.type === 'bye') {
          this.removePeer(msg.from);
        }
      } catch {
        // ignore malformed signaling
      }
    };

    ws.onclose = () => {
      if (this.ws === ws) this.ws = null;
    };
  }

  public disconnectHub() {
    if (this.ws) {
      this.ws.close();
      this.ws = null;
    }
    for (const id of Array.from(this.peers.keys())) {
      this.removePeer(id);
    }
  }

  private ensurePeer(peerId: string, name: string): PeerEntry {
    let entry = this.peers.get(peerId);
    if (!entry) {
      entry = {
        pc: null,
        info: { id: peerId, name, state: 'connecting' },
      };
      this.peers.set(peerId, entry);
      this.emit();
    } else if (name && entry.info.name !== name) {
      entry.info.name = name;
      this.emit();
    }
    return entry;
  }

  private handleFallbackFrame(peerId: string, name: string, dataUrl: string) {
    const entry = this.ensurePeer(peerId, name);
    if (!entry.fallbackCanvas) {
      const canvas = document.createElement('canvas');
      canvas.width = 640;
      canvas.height = 360;
      entry.fallbackCanvas = canvas;
      entry.fallbackCtx = canvas.getContext('2d');
      const img = new Image();
      img.onload = () => {
        if (!entry.fallbackCanvas || !entry.fallbackCtx) return;
        if (entry.fallbackCanvas.width !== img.naturalWidth || entry.fallbackCanvas.height !== img.naturalHeight) {
          entry.fallbackCanvas.width = img.naturalWidth || 640;
          entry.fallbackCanvas.height = img.naturalHeight || 360;
        }
        entry.fallbackCtx.drawImage(img, 0, 0);
      };
      entry.fallbackImg = img;
      const stream = canvas.captureStream(30);
      registerExternalStream(`mobile:${peerId}`, stream);
      entry.info.state = 'connected';
      entry.info.transport = 'ws';
      this.emit();
    }
    if (entry.fallbackImg) {
      entry.fallbackImg.src = dataUrl;
    }
  }

  private async handleOffer(peerId: string, name: string, sdp: string) {
    const entry = this.ensurePeer(peerId, name);
    if (entry.pc) {
      try { entry.pc.close(); } catch {}
    }
    const pc = new RTCPeerConnection({ iceServers: [] });
    entry.pc = pc;
    this.emit();

    pc.ontrack = (ev) => {
      const stream = ev.streams[0] ?? new MediaStream([ev.track]);
      registerExternalStream(`mobile:${peerId}`, stream);
      entry.info.state = 'connected';
      entry.info.transport = 'webrtc';
      this.emit();
    };

    pc.onicecandidate = (ev) => {
      if (ev.candidate && this.ws && this.ws.readyState === 1) {
        this.ws.send(JSON.stringify({ type: 'ice', to: peerId, candidate: ev.candidate }));
      }
    };

    pc.onconnectionstatechange = () => {
      if (pc.connectionState === 'connected') {
        entry.info.state = 'connected';
        entry.info.transport = 'webrtc';
        this.emit();
      } else if (pc.connectionState === 'failed' || pc.connectionState === 'closed') {
        // Si ya tenemos fallback WS activo, no eliminamos el teléfono.
        if (entry.info.transport !== 'ws') {
          entry.info.state = 'connecting';
          this.emit();
        }
      }
    };

    await pc.setRemoteDescription({ type: 'offer', sdp });
    const answer = await pc.createAnswer();
    await pc.setLocalDescription(answer);
    if (this.ws && this.ws.readyState === 1) {
      this.ws.send(JSON.stringify({ type: 'answer', to: peerId, sdp: answer.sdp }));
    }
  }

  private removePeer(peerId: string) {
    const entry = this.peers.get(peerId);
    if (!entry) return;
    entry.pc?.close();
    this.peers.delete(peerId);
    registerExternalStream(`mobile:${peerId}`, null);
    this.emit();
  }
}

export const mobileCamReceiver = new MobileCamReceiver();
