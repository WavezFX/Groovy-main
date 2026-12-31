// The iPhone app's link to the laptop (docs/IPHONE_WEB.md): pairing from the QR link, signed
// requests and the streamed answers. No DOM here, so the headless client in tests/ runs the very
// same code with node.
//
// SHA-256 and HMAC are written out because `crypto.subtle` only exists on HTTPS, and the home
// Wi-Fi address is plain HTTP. The device key never crosses the network: it is derived on both
// sides from the secret in the QR link's `#` part, which the browser never sends.

const K = new Uint32Array([
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
  0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
  0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
  0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
  0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
]);

export function sha256(data: Uint8Array): Uint8Array {
  const h = new Uint32Array([0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19]);
  const len = data.length;
  const total = Math.ceil((len + 9) / 64) * 64;
  const buf = new Uint8Array(total);
  buf.set(data);
  buf[len] = 0x80;
  const bits = len * 8;
  const view = new DataView(buf.buffer);
  view.setUint32(total - 8, Math.floor(bits / 0x100000000));
  view.setUint32(total - 4, bits >>> 0);
  const w = new Uint32Array(64);
  for (let off = 0; off < total; off += 64) {
    for (let i = 0; i < 16; i++) w[i] = view.getUint32(off + i * 4);
    for (let i = 16; i < 64; i++) {
      const a = w[i - 15], b = w[i - 2];
      const s0 = ((a >>> 7) | (a << 25)) ^ ((a >>> 18) | (a << 14)) ^ (a >>> 3);
      const s1 = ((b >>> 17) | (b << 15)) ^ ((b >>> 19) | (b << 13)) ^ (b >>> 10);
      w[i] = (w[i - 16] + s0 + w[i - 7] + s1) | 0;
    }
    let [a, b, c, d, e, f, g, hh] = h;
    for (let i = 0; i < 64; i++) {
      const S1 = ((e >>> 6) | (e << 26)) ^ ((e >>> 11) | (e << 21)) ^ ((e >>> 25) | (e << 7));
      const ch = (e & f) ^ (~e & g);
      const t1 = (hh + S1 + ch + K[i] + w[i]) | 0;
      const S0 = ((a >>> 2) | (a << 30)) ^ ((a >>> 13) | (a << 19)) ^ ((a >>> 22) | (a << 10));
      const maj = (a & b) ^ (a & c) ^ (b & c);
      const t2 = (S0 + maj) | 0;
      hh = g; g = f; f = e; e = (d + t1) | 0; d = c; c = b; b = a; a = (t1 + t2) | 0;
    }
    h[0] += a; h[1] += b; h[2] += c; h[3] += d; h[4] += e; h[5] += f; h[6] += g; h[7] += hh;
  }
  const out = new Uint8Array(32);
  const ov = new DataView(out.buffer);
  for (let i = 0; i < 8; i++) ov.setUint32(i * 4, h[i]);
  return out;
}

const enc = new TextEncoder();

export function hmac(key: Uint8Array, msg: Uint8Array): Uint8Array {
  const k = key.length > 64 ? sha256(key) : key;
  const pad = new Uint8Array(64);
  pad.set(k);
  const ipad = pad.map((b) => b ^ 0x36);
  const opad = pad.map((b) => b ^ 0x5c);
  const inner = new Uint8Array(64 + msg.length);
  inner.set(ipad);
  inner.set(msg, 64);
  const ih = sha256(inner);
  const outer = new Uint8Array(96);
  outer.set(opad);
  outer.set(ih, 64);
  return sha256(outer);
}

export const hex = (b: Uint8Array): string => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
export function unhex(s: string): Uint8Array | null {
  if (s.length % 2 || /[^0-9a-f]/i.test(s)) return null;
  const out = new Uint8Array(s.length / 2);
  for (let i = 0; i < out.length; i++) out[i] = parseInt(s.slice(i * 2, i * 2 + 2), 16);
  return out;
}
const sign = (key: Uint8Array, msg: string) => hex(hmac(key, enc.encode(msg)));
function randomHex(n: number): string {
  const b = new Uint8Array(n);
  crypto.getRandomValues(b);
  return hex(b);
}

export interface DeviceCreds {
  id: string;
  key: string;
  name: string;
}

/** The `#p=<offer>.<secret>` of a pairing link, or the `#d=<device>.<key>` the app keeps for the Home Screen. */
export function parseHash(hash: string): { offer?: string; secret?: Uint8Array; device?: DeviceCreds } {
  const h = hash.replace(/^#/, "");
  const m = /^p=([0-9a-f]{16})\.([0-9a-f]{64})$/i.exec(h);
  if (m) return { offer: m[1], secret: unhex(m[2]) ?? undefined };
  const d = /^d=([0-9a-f]{16})\.([0-9a-f]{64})$/i.exec(h);
  if (d) return { device: { id: d[1], key: d[2], name: "" } };
  return {};
}

export class Laptop {
  base: string;
  creds: DeviceCreds | null;
  constructor(base: string, creds: DeviceCreds | null) {
    this.base = base;
    this.creds = creds;
  }

  /** Uses the QR's one-time offer; the device key is derived here, never received. */
  async pair(offer: string, secret: Uint8Array, name: string): Promise<DeviceCreds> {
    const time = Date.now();
    const nonce = randomHex(8);
    const sig = sign(secret, `pair|${offer}|${time}|${nonce}|${name}`);
    const r = await fetch(`${this.base}/api/pair`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ offer, time, nonce, name, sig }) });
    const v = (await r.json().catch(() => ({}))) as { device?: string; name?: string; error?: string };
    if (!r.ok || !v.device) throw new Error(v.error ?? `pairing failed (${r.status})`);
    const key = hmac(secret, enc.encode(`groovy-device-key|${v.device}`));
    this.creds = { id: v.device, key: hex(key), name: v.name ?? name };
    return this.creds;
  }

  private headers(method: string, path: string, body: Uint8Array): Record<string, string> {
    const c = this.creds;
    if (!c) throw new Error("not paired");
    const key = unhex(c.key)!;
    const time = Date.now();
    const nonce = randomHex(8);
    const sig = sign(key, `${method}|${path}|${time}|${nonce}|${hex(sha256(body))}`);
    return { "x-groovy-device": c.id, "x-groovy-time": String(time), "x-groovy-nonce": nonce, "x-groovy-sig": sig };
  }

  async call(method: "GET" | "POST", path: string, body?: unknown, raw?: Uint8Array, signal?: AbortSignal): Promise<Response> {
    const bytes = raw ?? (body === undefined ? new Uint8Array(0) : enc.encode(JSON.stringify(body)));
    const pathOnly = path.split("?")[0];
    const headers = this.headers(method, pathOnly, bytes);
    if (bytes.length) headers["content-type"] = raw ? "application/octet-stream" : "application/json";
    return fetch(`${this.base}${path}`, { method, headers, body: bytes.length ? (bytes as BodyInit) : undefined, signal, cache: "no-store" });
  }

  async json<T>(method: "GET" | "POST", path: string, body?: unknown, timeoutMs = 6000): Promise<T> {
    const ctl = new AbortController();
    const t = setTimeout(() => ctl.abort(), timeoutMs);
    try {
      const r = await this.call(method, path, body, undefined, ctl.signal);
      const v = (await r.json()) as T & { error?: string };
      if (!r.ok) throw new HttpError(r.status, v.error ?? String(r.status));
      return v;
    } finally {
      clearTimeout(t);
    }
  }

  /** The signed URL of the Screen tab's WebSocket (a browser can't add headers to one). */
  wsUrl(): string {
    const c = this.creds!;
    const time = Date.now();
    const nonce = randomHex(8);
    const sig = sign(unhex(c.key)!, `GET|/api/ws|${time}|${nonce}|${hex(sha256(new Uint8Array(0)))}`);
    return `${this.base.replace(/^http/, "ws")}/api/ws?d=${c.id}&t=${time}&n=${nonce}&s=${sig}`;
  }
}

export class HttpError extends Error {
  status: number;
  constructor(status: number, code: string) {
    super(code);
    this.status = status;
  }
}

export interface Line {
  t: "delta" | "done" | "error" | "heard" | "audio" | "say";
  text?: string;
  open?: string;
  action?: { id: string; label: string };
  mime?: string;
  data?: string;
}

/** Each NDJSON line of a streamed answer, as it arrives. */
export async function readLines(r: Response, on: (l: Line) => void): Promise<void> {
  if (!r.body) return;
  const reader = r.body.getReader();
  const dec = new TextDecoder();
  let buf = "";
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    buf += dec.decode(value, { stream: true });
    let i: number;
    while ((i = buf.indexOf("\n")) >= 0) {
      const line = buf.slice(0, i).trim();
      buf = buf.slice(i + 1);
      if (line) {
        try {
          on(JSON.parse(line) as Line);
        } catch {
          /* a broken line is skipped */
        }
      }
    }
  }
}

/** A frame piece of the Screen tab: the 16-byte header, then the JPEG. */
export function parsePiece(b: ArrayBuffer): { seq: number; last: boolean; x: number; y: number; w: number; h: number; fw: number; fh: number; jpeg: Uint8Array } {
  const v = new DataView(b);
  const raw = v.getUint32(0, true);
  const u = (o: number) => v.getUint16(o, true);
  return { seq: raw & 0x7fffffff, last: (raw & 0x80000000) !== 0, x: u(4), y: u(6), w: u(8), h: u(10), fw: u(12), fh: u(14), jpeg: new Uint8Array(b, 16) };
}

/** Float samples at `rate` to 16 kHz 16-bit little-endian PCM, what the laptop transcribes. */
export function toPcm16k(chunks: Float32Array[], rate: number): Uint8Array {
  const total = chunks.reduce((n, c) => n + c.length, 0);
  const all = new Float32Array(total);
  let o = 0;
  for (const c of chunks) {
    all.set(c, o);
    o += c.length;
  }
  const ratio = rate / 16000;
  const n = Math.floor(total / ratio);
  const out = new Uint8Array(n * 2);
  const dv = new DataView(out.buffer);
  for (let i = 0; i < n; i++) {
    // Box average over the source samples this one covers.
    const a = Math.floor(i * ratio), b = Math.max(a + 1, Math.floor((i + 1) * ratio));
    let s = 0;
    for (let j = a; j < b && j < total; j++) s += all[j];
    const v = Math.max(-1, Math.min(1, s / (b - a)));
    dv.setInt16(i * 2, Math.round(v * 32767), true);
  }
  return out;
}
