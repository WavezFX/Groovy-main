// UI audit harness: builds the island for a plain browser with a pretend
// backend. It changes no app file: at build time it swaps the "not in Tauri"
// early returns for calls into window.__mock / window.__on, which the capture
// script (capture.mjs) fills with sample data.
//   npx vite build --config ../docs/ui/audit/harness.vite.mjs --outDir /tmp/x
import { resolve } from "node:path";

const root = resolve(import.meta.dirname, "../../../windows");
const MOCK_CALL = "if (!IS_TAURI) return (await window.__mock?.(cmd, args)) ?? null;";
const MOCK_THROW = "if (!IS_TAURI) { const r = await window.__mock?.(cmd, args); if (r === undefined) throw new Error('not running inside Groovy'); if (r instanceof Error) throw r; return r; }";
const swaps = {
  "src/core/bridge.ts": [
    ["if (!IS_TAURI) return null;", MOCK_CALL],
    ['if (!IS_TAURI) throw new Error("not running inside Groovy");', MOCK_THROW],
    ["export async function onEvent<T>(name: string, handler: (payload: T) => void) {\n  if (!IS_TAURI) return () => {};",
     "export async function onEvent<T>(name: string, handler: (payload: T) => void) {\n  if (!IS_TAURI) { ((window.__on ??= {})[name] ??= []).push(handler); return () => {}; }"],
  ],
  "src/core/flow.ts": [
    ["if (!IS_TAURI) return null;", MOCK_CALL],
    ['if (!IS_TAURI) throw new Error("not running inside Groovy");', MOCK_THROW],
  ],
  "src/island/live.ts": [["if (!IS_TAURI) return;", ""]],
};

export default ({
  root,
  logLevel: "warn",
  build: { target: "chrome110", emptyOutDir: true, rollupOptions: { input: { island: resolve(root, "index.html") } } },
  plugins: [{
    name: "audit-mock",
    enforce: "pre",
    transform(code, id) {
      const key = Object.keys(swaps).find((k) => id.replaceAll("\\", "/").endsWith(k));
      if (!key) return null;
      for (const [a, b] of swaps[key]) {
        if (!code.includes(a)) throw new Error(`audit harness: ${key} no longer has: ${a}`);
        code = code.replace(a, b);
      }
      return code;
    },
  }],
});
