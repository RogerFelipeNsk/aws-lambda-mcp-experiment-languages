#!/usr/bin/env node
// Cold start visto pelo cliente: 1a request depois de ocioso vs requests quentes em seguida.
// Rodar depois de >= 15 min sem trafego (scale to zero leva ~5-6 min) ou logo apos um deploy.
// Env: LABEL=idle|deploy  WARM=5
// init_ms vem do /meta; spawn do launcher e o 'boot' do binario estao no CloudWatch (make -C apps/<lang> logs).
import { hit, meta, save, sleep } from "./lib.mjs";

const LABEL = process.env.LABEL || "idle";
const WARM = Number(process.env.WARM || 5);
const get = (path, noAuth = true) => ({ path, init: { method: "GET" }, noAuth });

const t0 = Date.now();
const first = await hit(get("/healthz"));
const warm = [];
for (let i = 0; i < WARM; i++) { await sleep(300); warm.push(await hit(get("/healthz"))); }
const m = await meta();

const warmMs = warm.filter((r) => r.ok).map((r) => r.ms).sort((a, b) => a - b);
const report = {
  label: LABEL, started_at: new Date(t0).toISOString(),
  first: { status: first.status, ms: +first.ms.toFixed(1), boot_id: first.boot_id, error_type: first.error_type },
  warm_median_ms: warmMs.length ? +warmMs[Math.floor(warmMs.length / 2)].toFixed(1) : null,
  cold_penalty_ms: warmMs.length ? +(first.ms - warmMs[Math.floor(warmMs.length / 2)]).toFixed(1) : null,
  same_boot_after: warm.every((r) => r.boot_id === first.boot_id),
  init_ms: m?.init_ms ?? null, uptime_ms_at_meta: m?.uptime_ms ?? null, rss_bytes: m?.rss_bytes ?? null,
};
console.error(JSON.stringify(report, null, 2));
await save(`coldstart-${LABEL}-${Date.now()}`, report);
