(function(publish) {
  'use strict';
  const locks = navigator.locks;
  const active = new Map(), pending = new Map();
  const coordinatorCanAcquire = locks.__cruft_web_locks_can_acquire;
  const coordinatorAcquire = locks.__cruft_web_locks_acquire;
  const coordinatorRelease = locks.__cruft_web_locks_release;
  const coordinatorQueue = locks.__cruft_web_locks_queue;
  const coordinatorQuery = locks.__cruft_web_locks_query;
  const compatible = (name, mode) => {
    const held = active.get(name);
    return !held || !held.length || (mode === 'shared' && held.every((r) => r.mode === 'shared'));
  };
  const event = (r, error) => {
    const e = { name: r.name, mode: r.mode, steal: r.steal };
    if (error !== undefined) e.error = error;
    return e;
  };
  const remove = (r) => {
    const held = active.get(r.name); if (!held) return;
    const i = held.indexOf(r); if (i >= 0) held.splice(i, 1);
    if (!held.length) active.delete(r.name);
  };
  function finish(r, ok, value) {
    if (r.done) return;
    r.done = true; remove(r);
    if (r.coordinatorToken) coordinatorRelease(r.coordinatorToken);
    publish('end', event(r, ok ? undefined : value));
    if (ok) r.resolve(value); else r.reject(value); drain(r.name);
  }
  function grant(r) {
    if (r.done) return;
    const token = coordinatorAcquire(r.name, r.mode);
    if (!token) return false;
    r.coordinatorToken = token;
    let held = active.get(r.name); if (!held) active.set(r.name, held = []); held.push(r);
    publish('grant', event(r));
    let value;
    try { value = r.callback({ name: r.name, mode: r.mode }); }
    catch (error) { finish(r, false, error); return true; }
    Promise.resolve(value).then((v) => finish(r, true, v), (e) => finish(r, false, e));
    return true;
  }
  function drain(name) {
    const q = pending.get(name); if (!q) return;
    while (q.length && compatible(name, q[0].mode)) {
      const next = q.shift();
      if (!grant(next)) { q.unshift(next); break; }
    }
    if (!q.length) pending.delete(name);
  }
  locks.request = function request(name, options, callback) {
    if (typeof options === 'function') { callback = options; options = {}; }
    if (typeof callback !== 'function') return Promise.reject(new TypeError('The "callback" argument must be of type function.'));
    options = options || {};
    const r = { name: String(name), mode: options.mode === 'shared' ? 'shared' : 'exclusive', callback, steal: options.steal === true, done: false, resolve: null, reject: null };
    const out = new Promise((resolve, reject) => { r.resolve = resolve; r.reject = reject; });
    publish('start', event(r));
    if (r.steal) {
      for (const old of (active.get(r.name) || []).slice()) finish(old, false, new DOMException('The operation was aborted', 'AbortError'));
    }
    if (options.ifAvailable === true && (!compatible(r.name, r.mode) || !coordinatorCanAcquire(r.name, r.mode))) {
      publish('miss', event(r));
      let value; try { value = callback(null); } catch (error) { finish(r, false, error); return out; }
      Promise.resolve(value).then((v) => finish(r, true, v), (e) => finish(r, false, e)); return out;
    }
    if (compatible(r.name, r.mode) && grant(r)) {}
    else {
      coordinatorQueue(r.name);
      let q = pending.get(r.name); if (!q) pending.set(r.name, q = []); q.push(r);
    }
    return out;
  };
  locks.query = function query() {
    return Promise.resolve({ held: coordinatorQuery(), pending: [] });
  };
  locks.__cruft_web_locks_release_notify = function releaseNotify(name) {
    drain(name);
  };
});
