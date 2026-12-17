#!/usr/bin/env node
// Harness de conformidade MCP: caixa-preta, o mesmo para todas as linguagens.
// Dono: orquestrador. Agentes NAO editam.
//
// Env:
//   APP=go|rust            linguagem esperada (x-lang, serverInfo.name)
//   MODE=local|aws         local compara busca vetorial exata; aws usa expectations-aws.json
//   BASE_URL=http://...    raiz do servidor
//   MCP_API_TOKEN=...      token Bearer (nunca impresso)
//   FAULT=1                roda C22 (/fail?mode=panic); exige ALLOW_FAULT_INJECTION=1 no app
//   OUT=results/x.json     arquivo de saida (default results/conformance-<app>-<mode>.json)
//   ONLY=C08,C12           roda so alguns casos (debug)

import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import * as ref from "./lib/reference.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "../..");
const APP = process.env.APP || "go";
const MODE = process.env.MODE || "local";
const BASE = (process.env.BASE_URL || "").replace(/\/$/, "");
const TOKEN = process.env.MCP_API_TOKEN || "";
const FAULT = process.env.FAULT === "1";
const ONLY = process.env.ONLY ? new Set(process.env.ONLY.split(",")) : null;
const OUT = process.env.OUT || resolve(root, `results/conformance-${APP}-${MODE}.json`);

if (!BASE || !TOKEN) {
  console.error("BASE_URL e MCP_API_TOKEN sao obrigatorios");
  process.exit(2);
}

const PRODUCTS = JSON.parse(readFileSync(resolve(root, "data/seed/products.json"), "utf8"));
const KNOWLEDGE = JSON.parse(readFileSync(resolve(root, "data/seed/knowledge.json"), "utf8"));
const AWS_EXPECT = JSON.parse(readFileSync(resolve(here, "expectations-aws.json"), "utf8"));
const TOOLS = ["search_products", "get_product", "search_knowledge", "price_simulation", "runtime_info"];
// Na AWS o limite dinamico comeca baixo: burst grande toma 429 da plataforma (armadilha 3).
const BURST = MODE === "aws" ? 4 : 32;
const BUSY_BURST = MODE === "aws" ? 4 : 20;
const INSTR = ["x-lang", "x-boot-id", "x-in-flight", "x-peak-in-flight"];

let protocolVersion = "2025-06-18";
let rpcId = 0;

// ---------------------------------------------------------------- http/mcp
async function http(path, { method = "GET", auth = true, token = TOKEN, body, headers = {} } = {}) {
  const h = { ...headers };
  if (auth) h.authorization = `Bearer ${token}`;
  if (body !== undefined) h["content-type"] = "application/json";
  const t0 = performance.now();
  const res = await fetch(BASE + path, { method, headers: h, body: typeof body === "string" ? body : body === undefined ? undefined : JSON.stringify(body) });
  const text = await res.text();
  return { status: res.status, headers: res.headers, text, ms: performance.now() - t0 };
}

function parseRpc(res, id) {
  const ct = res.headers.get("content-type") || "";
  if (!res.text) return null;
  if (ct.includes("text/event-stream")) {
    const msgs = [];
    for (const block of res.text.split(/\r?\n\r?\n/)) {
      const data = block.split(/\r?\n/).filter((l) => l.startsWith("data:")).map((l) => l.slice(5).trimStart()).join("\n");
      if (!data) continue;
      try { msgs.push(JSON.parse(data)); } catch { /* ignora evento nao-JSON */ }
    }
    return msgs.find((m) => m.id === id) ?? msgs.at(-1) ?? null;
  }
  try {
    const j = JSON.parse(res.text);
    if (Array.isArray(j)) return j.find((m) => m.id === id) ?? null;
    return j;
  } catch { return null; }
}

async function rpc(method, params, opts = {}) {
  const id = ++rpcId;
  const res = await http("/mcp", {
    method: "POST",
    body: { jsonrpc: "2.0", id, method, ...(params === undefined ? {} : { params }) },
    headers: { accept: "application/json, text/event-stream", "mcp-protocol-version": protocolVersion, ...(opts.headers || {}) },
    ...opts,
  });
  return { res, msg: parseRpc(res, id) };
}

async function callTool(name, args) {
  const { res, msg } = await rpc("tools/call", { name, arguments: args });
  return { res, msg, result: msg?.result, error: msg?.error, data: structured(msg?.result) };
}

function structured(result) {
  if (!result) return undefined;
  if (result.structuredContent !== undefined) return result.structuredContent;
  const t = result.content?.find((c) => c.type === "text")?.text;
  try { return t ? JSON.parse(t) : undefined; } catch { return undefined; }
}

function isArgError(r) {
  return r.error?.code === -32602 || r.result?.isError === true;
}

function resultText(r) {
  return (r.result?.content || []).map((c) => c.text || "").join(" ") + " " + (r.error?.message || "");
}

// ---------------------------------------------------------------- asserts
class Fail extends Error {}
const assert = (cond, msg) => { if (!cond) throw new Fail(msg); };
// Ordem de chave nao e semantica em JSON: canonicaliza objetos (arrays mantem a ordem).
function canon(v) {
  if (Array.isArray(v)) return v.map(canon);
  if (v && typeof v === "object") return Object.fromEntries(Object.keys(v).sort().map((k) => [k, canon(v[k])]));
  return v;
}
function eqJSON(a, b, msg) {
  const sa = String(JSON.stringify(canon(a))), sb = String(JSON.stringify(canon(b)));
  assert(sa === sb, `${msg}\n  esperado: ${sb.slice(0, 600)}\n  recebido: ${sa.slice(0, 600)}`);
}
function pick(o, keys) { return Object.fromEntries(keys.map((k) => [k, o?.[k]])); }

let bootId = null;
async function alive(sameBoot = MODE === "local") {
  const r = await http("/healthz", { auth: false });
  assert(r.status === 200, `processo nao respondeu /healthz depois do caso (status ${r.status})`);
  if (sameBoot && bootId) assert(r.headers.get("x-boot-id") === bootId, `boot_id mudou: ${bootId} -> ${r.headers.get("x-boot-id")} (processo reiniciou?)`);
}

// ---------------------------------------------------------------- casos
const SEARCH_CASES = [
  {},
  { query: "wireless" },
  { query: "zzzz" },
  { category: "outdoor", max_price_cents: 50000, limit: 3 },
  { query: "waterproof tent", in_stock_only: true },
  { category: "kitchen", min_price_cents: 20000, max_price_cents: 60000, limit: 50 },
  { query: "Noise-Cancelling HEADPHONES" },
  { query: "the and of" },
  { in_stock_only: true, limit: 50 },
  { category: "books", query: "illustrated", limit: 5 },
  { min_price_cents: 899000 },
  { query: "dog travel", category: "pet", in_stock_only: true, limit: 20 },
];
const KNOWLEDGE_QUERIES = [
  ["how long does shipping take", 3],
  ["refund for a returned item", 3],
  ["clean my yoga mat", 5],
  ["warranty for laptop battery", 3],
  ["compost kitchen scraps", 3],
  ["xyzzy", 2],
];
const SIM_CASES = [
  { price: 10000, iterations: 1, seed: 0, pid: null },
  { price: 10000, iterations: 10, seed: 42, pid: null },
  { pid: "p-0001", iterations: 100000, seed: 42 },
  { pid: "p-0137", iterations: 54321, seed: 123456789 },
  { pid: "p-0420", iterations: 1000, seed: 9007199254740991 },
];
const byId = new Map(PRODUCTS.map((p) => [p.id, p]));
// os dois primeiros golden usam price_cents=10000: procura um produto com esse preco; se nao houver, pula
for (const c of SIM_CASES) if (!c.pid) c.pid = PRODUCTS.find((p) => p.price_cents === c.price)?.id ?? null;

const cases = [
  ["C01", "GET /healthz + headers de instrumentacao", async () => {
    const r = await http("/healthz", { auth: false });
    assert(r.status === 200, `status ${r.status}`);
    assert(JSON.parse(r.text).ok === true, "corpo sem ok:true");
    for (const h of INSTR) assert(r.headers.get(h) !== null, `header ${h} ausente`);
    assert(r.headers.get("x-lang") === APP, `x-lang=${r.headers.get("x-lang")}`);
    bootId = r.headers.get("x-boot-id");
  }],
  ["C02", "GET /meta", async () => {
    const r = await http("/meta", { auth: false });
    assert(r.status === 200, `status ${r.status}`);
    const m = JSON.parse(r.text);
    for (const k of ["lang", "lang_version", "mcp_sdk", "boot_id", "pid", "uptime_ms", "init_ms", "in_flight", "peak_in_flight", "rss_bytes", "app_mode", "adapters"]) assert(k in m, `campo ${k} ausente`);
    assert(m.lang === APP, `lang=${m.lang}`);
    assert(m.app_mode === MODE, `app_mode=${m.app_mode}`);
  }],
  ["C03", "POST /mcp sem token -> 401", async () => {
    const r = await http("/mcp", { method: "POST", auth: false, body: { jsonrpc: "2.0", id: 1, method: "tools/list" }, headers: { accept: "application/json, text/event-stream" } });
    assert(r.status === 401, `status ${r.status}`);
    assert(/bearer/i.test(r.headers.get("www-authenticate") || ""), "WWW-Authenticate: Bearer ausente");
    for (const h of INSTR) assert(r.headers.get(h) !== null, `header ${h} ausente no 401`);
  }],
  ["C04", "token errado -> 401", async () => {
    const r = await http("/mcp", { method: "POST", token: TOKEN + "x", body: { jsonrpc: "2.0", id: 1, method: "tools/list" }, headers: { accept: "application/json, text/event-stream" } });
    assert(r.status === 401, `status ${r.status}`);
  }],
  ["C05", "initialize stateless", async () => {
    const { res, msg } = await rpc("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "conformance", version: "1" } });
    assert(res.status === 200, `status ${res.status}: ${res.text.slice(0, 200)}`);
    const r = msg?.result;
    assert(r, `sem result: ${res.text.slice(0, 300)}`);
    assert(r.serverInfo?.name === `mcp-products-${APP}`, `serverInfo.name=${r.serverInfo?.name}`);
    assert(r.capabilities?.tools, "capability tools ausente");
    if (r.protocolVersion) protocolVersion = r.protocolVersion;
  }],
  ["C06", "notifications/initialized -> 202", async () => {
    const r = await http("/mcp", { method: "POST", body: { jsonrpc: "2.0", method: "notifications/initialized" }, headers: { accept: "application/json, text/event-stream", "mcp-protocol-version": protocolVersion } });
    assert(r.status === 202 || (r.status === 200 && !r.text.trim()), `status ${r.status} corpo ${r.text.slice(0, 120)}`);
  }],
  ["C07", "tools/list sem initialize", async () => {
    const { res, msg } = await rpc("tools/list", {});
    assert(res.status === 200, `status ${res.status}: ${res.text.slice(0, 200)}`);
    const names = (msg?.result?.tools || []).map((t) => t.name).sort();
    eqJSON(names, [...TOOLS].sort(), "tools");
    for (const t of msg.result.tools) assert(t.inputSchema?.type === "object", `${t.name} sem inputSchema object`);
  }],
  ["C08", `search_products x${SEARCH_CASES.length} == referencia`, async () => {
    for (const args of SEARCH_CASES) {
      const r = await callTool("search_products", args);
      assert(!r.error && !r.result?.isError, `erro em ${JSON.stringify(args)}: ${resultText(r)}`);
      eqJSON(r.data, ref.searchProducts(PRODUCTS, args), `search_products ${JSON.stringify(args)}`);
    }
  }],
  ["C09", "search_products argumentos invalidos", async () => {
    for (const args of [{ limit: 0 }, { limit: 51 }, { limit: "x" }, { min_price_cents: -1 }]) {
      const r = await callTool("search_products", args);
      assert(isArgError(r), `${JSON.stringify(args)} deveria ser erro de argumento: ${JSON.stringify(r.msg).slice(0, 200)}`);
    }
    await alive();
  }],
  ["C10", "get_product existente", async () => {
    for (const id of ["p-0001", "p-0250", "p-0500"]) {
      const r = await callTool("get_product", { id });
      assert(!r.result?.isError && !r.error, `erro: ${resultText(r)}`);
      eqJSON(r.data, byId.get(id), `get_product ${id}`);
    }
  }],
  ["C11", "get_product inexistente -> not found", async () => {
    const r = await callTool("get_product", { id: "p-9999" });
    assert(r.result?.isError === true, "isError deveria ser true");
    assert(/not found/i.test(resultText(r)), `texto sem 'not found': ${resultText(r)}`);
  }],
  MODE === "local"
    ? ["C12", `search_knowledge hashing x${KNOWLEDGE_QUERIES.length} == referencia`, async () => {
      for (const [query, top_k] of KNOWLEDGE_QUERIES) {
        const r = await callTool("search_knowledge", { query, top_k });
        assert(!r.result?.isError && !r.error, `erro: ${resultText(r)}`);
        assert(r.data?.embedder === "hashing", `embedder=${r.data?.embedder}`);
        const exp = ref.searchKnowledgeLocal(KNOWLEDGE, query, top_k);
        eqJSON(r.data.items.map((i) => i.id), exp.map((i) => i.id), `ids "${query}"`);
        r.data.items.forEach((it, i) => {
          assert(Math.abs(it.score - exp[i].score) <= 1e-6, `score ${it.id} ${it.score} != ${exp[i].score}`);
          eqJSON(pick(it, ["title", "category", "snippet"]), pick(exp[i], ["title", "category", "snippet"]), `campos ${it.id}`);
        });
      }
    }]
    : ["C12a", `search_knowledge bedrock x${AWS_EXPECT.length} (top-3)`, async () => {
      for (const e of AWS_EXPECT) {
        const r = await callTool("search_knowledge", { query: e.query, top_k: 3 });
        assert(!r.result?.isError && !r.error, `erro: ${resultText(r)}`);
        assert(r.data?.embedder === "bedrock", `embedder=${r.data?.embedder}`);
        const ids = r.data.items.map((i) => i.id);
        assert(e.expected_any.some((x) => ids.includes(x)), `"${e.query}" top3=${ids} sem ${e.expected_any}`);
      }
    }],
  ["C13", "search_knowledge argumentos invalidos", async () => {
    for (const args of [{}, { query: "x", top_k: 11 }, { query: "x", top_k: 0 }]) {
      const r = await callTool("search_knowledge", args);
      assert(isArgError(r), `${JSON.stringify(args)} deveria ser erro de argumento`);
    }
    await alive();
  }],
  ["C14", "price_simulation golden + aleatorias", async () => {
    for (const c of SIM_CASES) {
      if (!c.pid) continue;
      const p = byId.get(c.pid);
      const r = await callTool("price_simulation", { product_id: c.pid, iterations: c.iterations, seed: c.seed });
      assert(!r.result?.isError && !r.error, `erro: ${resultText(r)}`);
      eqJSON(r.data, { product_id: c.pid, ...ref.priceSimulation(p.price_cents, c.iterations, c.seed) }, `simulation ${c.pid}/${c.iterations}/${c.seed}`);
    }
    const r = await callTool("price_simulation", { product_id: "p-9999" });
    assert(r.result?.isError === true && /not found/i.test(resultText(r)), "produto inexistente deveria ser isError not found");
  }],
  ["C15", "price_simulation iterations fora da faixa", async () => {
    for (const iterations of [0, 5000001]) {
      const r = await callTool("price_simulation", { product_id: "p-0001", iterations });
      assert(isArgError(r), `iterations=${iterations} deveria ser erro`);
    }
    await alive();
  }],
  ["C16", "runtime_info", async () => {
    const r = await callTool("runtime_info", {});
    assert(!r.result?.isError && !r.error, `erro: ${resultText(r)}`);
    const d = r.data;
    assert(d.lang === APP && d.app_mode === MODE, `lang/app_mode ${d.lang}/${d.app_mode}`);
    const exp = MODE === "local"
      ? { products: "memory", vectors: "memory", embedder: "hashing" }
      : { products: "dynamodb", vectors: "s3vectors", embedder: "bedrock" };
    eqJSON(pick(d.adapters, ["products", "vectors", "embedder"]), exp, "adapters");
  }],
  ["C17", "tool inexistente", async () => {
    const r = await callTool("does_not_exist", {});
    assert(r.error || r.result?.isError, "deveria ser erro");
    await alive();
  }],
  ["C18", "JSON invalido", async () => {
    const r = await http("/mcp", { method: "POST", body: "{not json", headers: { accept: "application/json, text/event-stream", "mcp-protocol-version": protocolVersion } });
    const msg = parseRpc(r, null);
    assert(r.status === 400 || msg?.error?.code === -32700, `status ${r.status} corpo ${r.text.slice(0, 160)}`);
    await alive();
  }],
  ["C19", "32 tools/call concorrentes corretas", async () => {
    const jobs = [];
    for (let i = 0; i < BURST; i++) {
      const k = i % 4;
      if (k === 0) { const a = SEARCH_CASES[i % SEARCH_CASES.length]; jobs.push(callTool("search_products", a).then((r) => eqJSON(r.data, ref.searchProducts(PRODUCTS, a), "concorrente search"))); }
      if (k === 1) { const id = `p-${String(1 + (i * 13) % 500).padStart(4, "0")}`; jobs.push(callTool("get_product", { id }).then((r) => eqJSON(r.data, byId.get(id), "concorrente get"))); }
      if (k === 2) { const p = byId.get("p-0001"); jobs.push(callTool("price_simulation", { product_id: "p-0001", iterations: 50000, seed: i }).then((r) => eqJSON(r.data, { product_id: "p-0001", ...ref.priceSimulation(p.price_cents, 50000, i) }, "concorrente sim"))); }
      if (k === 3) jobs.push(callTool("runtime_info", {}).then((r) => assert(r.data?.lang === APP, "concorrente runtime_info")));
    }
    await Promise.all(jobs);
    await alive();
  }],
  ["C20", "/busy?ms=300 x20 empilham + x-in-flight/x-peak", async () => {
    const t0 = performance.now();
    const rs = await Promise.all(Array.from({ length: BUSY_BURST }, () => http("/busy?ms=300")));
    const wall = performance.now() - t0;
    for (const r of rs) assert(r.status === 200, `status ${r.status}`);
    const body = JSON.parse(rs[0].text);
    for (const k of ["boot_id", "in_flight", "slept_ms"]) assert(k in body, `campo ${k} ausente`);
    assert(wall < 1500, `parede ${wall.toFixed(0)} ms >= 1500 (serializou?)`);
    const peak = Math.max(...rs.map((r) => Number(r.headers.get("x-peak-in-flight"))));
    const seen = Math.max(...rs.map((r) => Number(r.headers.get("x-in-flight"))));
    assert(seen > 1 && peak >= seen, `x-in-flight max=${seen}, x-peak-in-flight=${peak} (contador nao sobe com concorrencia?)`);
    const bad = await http("/busy?ms=10001");
    assert(bad.status === 400, `/busy?ms=10001 status ${bad.status}`);
  }],
  ["C21", "/fail?mode=http500 nao derruba", async () => {
    const r = await http("/fail?mode=http500");
    assert(r.status === 500, `status ${r.status}`);
    await alive();
  }],
  ...(FAULT ? [["C22", "/fail?mode=panic recuperado, mesmo boot_id", async () => {
    const r = await http("/fail?mode=panic");
    assert(r.status === 500, `status ${r.status}`);
    await alive(true);
  }]] : []),
];

// ---------------------------------------------------------------- run
const results = [];
const started = new Date().toISOString();
for (const [id, name, fn] of cases) {
  if (ONLY && !ONLY.has(id)) continue;
  const t0 = performance.now();
  try {
    await fn();
    results.push({ id, name, pass: true, ms: +(performance.now() - t0).toFixed(1) });
    console.log(`  ok    ${id}  ${name}`);
  } catch (e) {
    const detail = e instanceof Fail ? e.message : `${e?.name}: ${e?.message}`;
    results.push({ id, name, pass: false, ms: +(performance.now() - t0).toFixed(1), detail });
    console.log(`  FAIL  ${id}  ${name}\n        ${detail.replace(/\n/g, "\n        ")}`);
  }
}

let server = null;
try { server = JSON.parse((await http("/meta", { auth: false })).text); } catch { /* ignora */ }
const passed = results.filter((r) => r.pass).length;
const report = { app: APP, mode: MODE, base_url: MODE === "local" ? BASE : "(aws endpoint)", started_at: started, finished_at: new Date().toISOString(), passed, failed: results.length - passed, total: results.length, server, results };
mkdirSync(dirname(OUT), { recursive: true });
writeFileSync(OUT, JSON.stringify(report, null, 2) + "\n");
console.log(`\n${APP}/${MODE}: ${passed}/${results.length} ok  -> ${OUT}`);
process.exit(passed === results.length ? 0 : 1);
