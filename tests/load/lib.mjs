// Utilitarios comuns da carga. Dono: orquestrador.
import { mkdir, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
export const APP = process.env.APP || "go";
export const BASE = (process.env.BASE_URL || "").replace(/\/$/, "");
export const TOKEN = process.env.MCP_API_TOKEN || "";
export const TIMEOUT_MS = Number(process.env.TIMEOUT_MS || 30000);
if (!BASE || !TOKEN) { console.error("BASE_URL e MCP_API_TOKEN obrigatorios"); process.exit(2); }

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const KNOWLEDGE_QUERIES = [
  "how long does shipping take", "I want my money back", "how to wash a yoga mat",
  "is a laptop battery covered by warranty", "turn food waste into fertilizer", "I forgot my password",
];
const SEARCHES = [
  { query: "wireless" }, { category: "outdoor", max_price_cents: 50000 }, { query: "waterproof tent", in_stock_only: true },
  { category: "kitchen", limit: 20 }, { query: "dog travel", category: "pet" },
];
let rr = 0;

/** Monta a chamada de um alvo. Retorna {path, init}. */
export function target(name, opts = {}) {
  const i = rr++;
  if (name === "busy") return { path: `/busy?ms=${opts.sleepMs ?? 400}`, init: { method: "GET" } };
  if (name === "healthz") return { path: "/healthz", init: { method: "GET" }, noAuth: true };
  let args;
  if (name === "search_products") args = SEARCHES[i % SEARCHES.length];
  else if (name === "get_product") args = { id: `p-${String(1 + ((i * 37) % 500)).padStart(4, "0")}` };
  else if (name === "search_knowledge") args = { query: KNOWLEDGE_QUERIES[i % KNOWLEDGE_QUERIES.length], top_k: 3 };
  else if (name === "price_simulation") args = { product_id: "p-0001", iterations: opts.iterations ?? 200000, seed: i };
  else if (name === "runtime_info") args = {};
  else throw new Error(`alvo desconhecido: ${name}`);
  return {
    path: "/mcp",
    init: {
      method: "POST",
      headers: { "content-type": "application/json", accept: "application/json, text/event-stream", "mcp-protocol-version": "2025-06-18" },
      body: JSON.stringify({ jsonrpc: "2.0", id: i + 1, method: "tools/call", params: { name, arguments: args } }),
    },
  };
}

/** Executa uma request. ok = HTTP 200 sem erro JSON-RPC nem isError. */
export async function hit(t) {
  const headers = { ...(t.init.headers || {}) };
  if (!t.noAuth) headers.authorization = `Bearer ${TOKEN}`;
  const t0 = performance.now();
  try {
    const res = await fetch(BASE + t.path, { ...t.init, headers, signal: AbortSignal.timeout(TIMEOUT_MS) });
    const text = await res.text();
    const ms = performance.now() - t0;
    let appError = null;
    if (res.status === 200 && t.path === "/mcp") {
      if (/"isError"\s*:\s*true/.test(text)) appError = "tool_isError";
      else if (/"error"\s*:\s*\{/.test(text)) appError = "jsonrpc_error";
    }
    return {
      ok: res.status === 200 && !appError,
      status: res.status,
      error_type: res.headers.get("lambda-web-error-type") || appError || (res.status === 200 ? null : `HTTP ${res.status}`),
      boot_id: res.headers.get("x-boot-id"),
      in_flight: Number(res.headers.get("x-in-flight") || 0),
      ms,
    };
  } catch (err) {
    return { ok: false, status: 0, error_type: err.name === "TimeoutError" ? "timeout" : `net:${err.message}`, boot_id: null, in_flight: 0, ms: performance.now() - t0 };
  }
}

export function pct(sorted, p) {
  if (!sorted.length) return null;
  const idx = Math.min(sorted.length - 1, Math.ceil((p / 100) * sorted.length) - 1);
  return +sorted[Math.max(0, idx)].toFixed(1);
}

export function latencySummary(ms) {
  const s = [...ms].sort((a, b) => a - b);
  return { n: s.length, p50: pct(s, 50), p90: pct(s, 90), p95: pct(s, 95), p99: pct(s, 99), max: s.length ? +s.at(-1).toFixed(1) : null };
}

export async function meta() {
  try { return await (await fetch(`${BASE}/meta`, { signal: AbortSignal.timeout(TIMEOUT_MS) })).json(); } catch { return null; }
}

export async function save(name, data) {
  const dir = join(ROOT, "results");
  await mkdir(dir, { recursive: true });
  const path = join(dir, `${name}-${APP}.json`);
  await writeFile(path, JSON.stringify({ app: APP, generated_at: new Date().toISOString(), ...data }, null, 2) + "\n");
  console.error(`-> ${path}`);
  return path;
}
