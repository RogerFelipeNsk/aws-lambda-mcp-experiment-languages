#!/usr/bin/env node
// 16 /busy em voo + 4 /fail?mode=MODE no meio. Quantas em voo sobrevivem? O boot_id muda?
// Env: MODE=http500|panic|crash  N=16  BUSY_MS=1500  FAILS=4
import { APP, BASE, TOKEN, hit, meta, save, sleep } from "./lib.mjs";

const MODE = process.env.MODE || "http500";
const N = Number(process.env.N || 16);
const BUSY_MS = Number(process.env.BUSY_MS || 1500);
const FAILS = Number(process.env.FAILS || 4);
const get = (path) => ({ path, init: { method: "GET" } });

const before = await meta();
const busy = Array.from({ length: N }, () => hit(get(`/busy?ms=${BUSY_MS}`)));
await sleep(Math.min(300, BUSY_MS / 3));
const fails = Array.from({ length: FAILS }, () => hit(get(`/fail?mode=${MODE}`)));
const [b, f] = await Promise.all([Promise.all(busy), Promise.all(fails)]);
await sleep(1500);
const after = [];
for (let i = 0; i < 3; i++) { after.push(await hit(get("/healthz"))); await sleep(200); }
const afterMeta = await meta();

const summarize = (rs) => {
  const by = {};
  for (const r of rs) { const k = r.ok ? "200" : (r.error_type || `HTTP ${r.status}`); by[k] = (by[k] || 0) + 1; }
  return by;
};
const busyBoots = [...new Set(b.map((r) => r.boot_id).filter(Boolean))];
const report = {
  mode: MODE, n_busy: N, busy_ms: BUSY_MS, n_fail: FAILS,
  boot_before: before?.boot_id ?? null,
  boot_after: afterMeta?.boot_id ?? null,
  boot_changed: Boolean(before?.boot_id && afterMeta?.boot_id && before.boot_id !== afterMeta.boot_id),
  busy_ok: b.filter((r) => r.ok).length, busy_results: summarize(b), busy_boot_ids: busyBoots,
  fail_results: summarize(f), fail_statuses: f.map((r) => r.status),
  after_healthz: after.map((r) => ({ status: r.status, boot_id: r.boot_id, ms: +r.ms.toFixed(1) })),
};
console.error(JSON.stringify(report, null, 2));
await save(`fault-${MODE}`, report);
void BASE; void TOKEN; void APP;
