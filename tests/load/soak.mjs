#!/usr/bin/env node
// Mantem N requests em voo por degrau (nao e burst: ver docs/plans/00-plano-geral.md, armadilha 3).
//
// Env:
//   TARGET=busy|search_products|get_product|search_knowledge|price_simulation|runtime_info
//   STEPS="8,16,32,64"            degraus (usa HOLD_MS)  ou  "8:20000,64:25000" (hold por degrau)
//   HOLD_MS=35000  SLEEP_MS=400 (busy)  ITER=200000 (price_simulation)  PAUSE_MS=2000
//   NAME=soak-cpu                 prefixo do arquivo em results/ (default soak-<TARGET>)
import { APP, target, hit, latencySummary, meta, save, sleep } from "./lib.mjs";

const TARGET = process.env.TARGET || "busy";
const HOLD = Number(process.env.HOLD_MS || 35000);
const PAUSE = Number(process.env.PAUSE_MS || 2000);
const opts = { sleepMs: Number(process.env.SLEEP_MS || 400), iterations: Number(process.env.ITER || 200000) };
const STEPS = (process.env.STEPS || "8,16,32,64,96,128").split(",").map((s) => {
  const [n, h] = s.trim().split(":").map(Number);
  return { n, hold: h || HOLD };
}).filter((s) => s.n > 0);
const NAME = process.env.NAME || `soak-${TARGET}`;

async function hold(n, holdMs) {
  const deadline = Date.now() + holdMs;
  const started = Date.now();
  const okMs = [];
  const boots = new Map();
  const errors = {};
  const statuses = {};
  let ok = 0, fail = 0;

  async function worker() {
    while (Date.now() < deadline) {
      const r = await hit(target(TARGET, opts));
      statuses[r.status] = (statuses[r.status] || 0) + 1;
      if (r.ok) {
        ok++; okMs.push(r.ms);
        const b = boots.get(r.boot_id) || { ok: 0, max_in_flight: 0 };
        b.ok++; b.max_in_flight = Math.max(b.max_in_flight, r.in_flight);
        boots.set(r.boot_id, b);
      } else {
        fail++;
        errors[r.error_type] = (errors[r.error_type] || 0) + 1;
        await sleep(150 + Math.random() * 200); // recuo como cliente real; nao martela 429
      }
    }
  }
  await Promise.all(Array.from({ length: n }, worker));
  const wall = Date.now() - started;
  const per_environment = [...boots].map(([boot_id, v]) => ({ boot_id, ...v })).sort((a, b) => b.max_in_flight - a.max_in_flight);
  return {
    target_in_flight: n, hold_ms: holdMs, wall_ms: wall, ok, failed: fail,
    error_rate: ok + fail ? +(fail / (ok + fail)).toFixed(4) : 0,
    rps_ok: +(ok / (wall / 1000)).toFixed(1),
    latency_ok_ms: latencySummary(okMs),
    environments: per_environment.length,
    per_environment, statuses, error_types: errors,
  };
}

const m = await meta();
const steps = [];
for (const s of STEPS) {
  process.stderr.write(`[${APP}/${TARGET}] n=${s.n} hold=${s.hold}ms\n`);
  const r = await hold(s.n, s.hold);
  steps.push(r);
  const packed = r.per_environment.map((e) => e.max_in_flight).join("+") || "0";
  const errs = Object.entries(r.error_types).map(([k, v]) => `${k}=${v}`).join(" ") || "none";
  process.stderr.write(`  ok=${r.ok} fail=${r.failed} rps=${r.rps_ok} p50=${r.latency_ok_ms.p50} p95=${r.latency_ok_ms.p95} p99=${r.latency_ok_ms.p99} envs=${r.environments} packed=${packed} errors: ${errs}\n`);
  await sleep(PAUSE);
}

await save(NAME, {
  target: TARGET, options: opts, meta: m, steps,
  reading: {
    max_envs_seen: Math.max(0, ...steps.map((s) => s.environments)),
    max_in_flight_one_env: Math.max(0, ...steps.flatMap((s) => s.per_environment.map((e) => e.max_in_flight))),
    first_errors_at: steps.find((s) => s.failed > 0)?.target_in_flight ?? null,
  },
});
