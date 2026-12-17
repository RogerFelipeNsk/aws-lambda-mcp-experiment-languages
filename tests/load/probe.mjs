#!/usr/bin/env node
// Sanidade: N /busy simultaneos uma vez. Mostra boot_ids e in_flight. Nao mede empilhamento (e burst).
// Env: N=8 SLEEP_MS=500
import { hit, meta, save } from "./lib.mjs";

const N = Number(process.env.N || 8);
const SLEEP = Number(process.env.SLEEP_MS || 500);
const t0 = performance.now();
const rs = await Promise.all(Array.from({ length: N }, () => hit({ path: `/busy?ms=${SLEEP}`, init: { method: "GET" } })));
const wall = performance.now() - t0;
const boots = {};
for (const r of rs) if (r.boot_id) boots[r.boot_id] = Math.max(boots[r.boot_id] || 0, r.in_flight);
const errors = {};
for (const r of rs) if (!r.ok) errors[r.error_type] = (errors[r.error_type] || 0) + 1;
const report = { n: N, sleep_ms: SLEEP, wall_ms: +wall.toFixed(1), ok: rs.filter((r) => r.ok).length, boots, errors, meta: await meta() };
console.error(JSON.stringify(report, null, 2));
await save("probe", report);
