// Launcher para rodar um binario nativo (Go, Rust, ...) dentro de uma
// Lambda Web Function com runtime nodejs24.x.
//
// Dono: orquestrador. Cada app copia este arquivo para a raiz do zip SEM editar.
//
// O Node nao faz proxy: o binario escuta direto em AWS_LAMBDA_HTTP_ENDPOINT
// (herdado no env). Este processo so cria o filho, repassa sinais e morre junto
// com ele, para a plataforma substituir o environment em vez de ficar com um
// Node vivo e nenhum servidor escutando.
"use strict";

const { spawn } = require("node:child_process");
const path = require("node:path");

const started = process.hrtime.bigint();
const bin = process.env.LAUNCHER_BIN || path.join(__dirname, "bin", "server");

const child = spawn(bin, [], { stdio: "inherit", env: process.env });

const log = (fields) =>
  process.stdout.write(JSON.stringify({ msg: "launcher", ts: new Date().toISOString(), ...fields }) + "\n");

child.once("spawn", () => {
  const ms = Number(process.hrtime.bigint() - started) / 1e6;
  log({ event: "spawned", child_pid: child.pid, spawn_ms: Math.round(ms * 100) / 100, bin });
});

child.once("error", (err) => {
  log({ event: "spawn_error", error: String(err && err.message ? err.message : err) });
  process.exit(127);
});

child.once("exit", (code, signal) => {
  log({ event: "child_exit", code, signal });
  if (signal) {
    // reproduz a morte por sinal no proprio launcher
    process.kill(process.pid, signal);
    setTimeout(() => process.exit(1), 50).unref();
    return;
  }
  process.exit(code ?? 1);
});

for (const sig of ["SIGTERM", "SIGINT"]) {
  process.on(sig, () => {
    log({ event: "forward_signal", signal: sig });
    if (child.exitCode === null && child.signalCode === null) child.kill(sig);
  });
}
