
'use strict';
const { spawn } = require('child_process');
const fs = require('fs');
const path = require('path');
const config = JSON.parse(process.env.__CRUFT_WATCH_CONFIG);
delete process.env.__CRUFT_WATCH_CONFIG;
const { args, paths, signal, preserveOutput } = config;
const commandStr = `'${args.join(' ')}'`;
const waiting = 'Waiting for file changes before restarting...';
let child = null;
let exited = true;
let restarting = false;

function start() {
  exited = false;
  const stdio = ['inherit', 'inherit', 'inherit'];
  if (typeof process.send === 'function') stdio.push('ipc');
  child = spawn(process.execPath, args, { stdio });
  if (typeof process.send === 'function') {
    child.on('message', (message) => { try { process.send(message); } catch (_) {} });
  }
  child.once('exit', (code) => {
    exited = true;
    if (restarting) return;
    if (code === 0) process.stdout.write(`Completed running ${commandStr}. ${waiting}\n`);
    else process.stdout.write(`Failed running ${commandStr}. ${waiting}\n`);
  });
}

function stop() {
  return new Promise((resolve) => {
    if (!child || exited) { resolve(); return; }
    child.once('exit', () => resolve());
    child.kill(signal);
  });
}

let pending = false;
async function restart() {
  if (pending) return;
  pending = true;
  restarting = true;

  if (!preserveOutput && process.stdout.isTTY) process.stdout.write('\u001bc');
  process.stdout.write(`Restarting ${commandStr}\n`);
  await stop();
  restarting = false;
  pending = false;
  start();
}

const watched = new Set();
function watch(target) {
  const resolved = path.resolve(target);
  if (watched.has(resolved)) return;
  watched.add(resolved);
  let isDir = false;
  try { isDir = fs.statSync(resolved).isDirectory(); } catch (_) {}
  try {
    fs.watch(resolved, { recursive: isDir, persistent: true }, () => { restart(); });
  } catch (_) {}
}
for (const target of paths) watch(target);

for (const sig of ['SIGINT', 'SIGTERM']) {
  process.on(sig, async () => {
    restarting = true;
    await stop();
    process.exit();
  });
}
start();
