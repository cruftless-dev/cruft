
(function () {
  'use strict';

  var builtinCache = Object.create(null);
  var require = function (id) {
    if (builtinCache[id] !== undefined) return builtinCache[id];
    var getBuiltin = globalThis.process && globalThis.process.getBuiltinModule;
    var builtin = getBuiltin ? getBuiltin.call(globalThis.process, id) : undefined;
    if (builtin !== undefined) {
      builtinCache[id] = builtin;
      return builtin;
    }
    var moduleBuiltin = builtinCache.module || (getBuiltin && getBuiltin.call(globalThis.process, 'module'));
    if (moduleBuiltin) builtinCache.module = moduleBuiltin;
    return moduleBuiltin.createRequire(id)(id);
  };

  (function adoptRunChildArgv() {
    var proc = globalThis.process;
    var env = proc && proc.env;
    if (!env || env.NODE_TEST_CONTEXT !== 'child-v8' || !env.CRUFT_NODE_TEST_CHILD_ARGV) return;
    try {
      var extra = JSON.parse(env.CRUFT_NODE_TEST_CHILD_ARGV);
      if (Array.isArray(extra)) proc.argv.push.apply(proc.argv, extra.map(String));
    } catch (_) {}
    delete env.CRUFT_NODE_TEST_CHILD_ARGV;
  })();

  var performance = globalThis.performance;
  function now() {
    return performance && performance.now ? performance.now() : 0;
  }

  function createSeededGenerator(seed) {
    var state = Number(seed) >>> 0;
    return function () {
      state = (state + 0x6D2B79F5) | 0;
      var value = Math.imul(state ^ (state >>> 15), 1 | state);
      value ^= value + Math.imul(value ^ (value >>> 7), 61 | value);
      return ((value ^ (value >>> 14)) >>> 0) / 4294967296;
    };
  }

  var rerunState = null;
  function rerunInit() {
    if (rerunState !== null) return rerunState;
    var file = globalThis.__cruft_test_rerun_file ||
      (globalThis.process && process.env && process.env.CRUFT_NODE_TEST_RERUN_FILE) || undefined;
    if (!file) return (rerunState = false);
    var path = require('node:path');
    var abs = path.resolve(String(file));
    var prev = [];
    try {
      var parsed = JSON.parse(require('node:fs').readFileSync(abs, 'utf8'));
      if (Array.isArray(parsed)) prev = parsed;
    } catch (_) {}
    rerunState = { file: abs, prev: prev, attempt: prev.length, last: prev[prev.length - 1] || {}, counters: Object.create(null) };
    return rerunState;
  }
  function rerunBase(site) {
    var m = /^(.*):(\d+):(\d+)$/.exec(String(site));
    if (!m) return undefined;
    var rel = m[1];
    try {
      rel = require('node:path').relative(globalThis.process.cwd(), m[1]);
    } catch (_) {}
    return rel.split('\\').join('/') + ':' + m[2] + ':' + m[3];
  }
  function rerunAssign(node) {
    var st = rerunInit();
    if (!st || !node.parent) return;
    var base = node.options.__rerunBase || rerunBase(node.options.__site);
    if (!base) return;
    var n = st.counters[base] || 0;
    st.counters[base] = n + 1;
    node._rerunKey = n ? base + ':(' + n + ')' : base;
    var record = st.last[node._rerunKey];
    if (!record) return;
    node._replay = record;
    if (node.fn) {

      var children = Array.isArray(record.children) ? record.children : [];
      node.fn = async function (t) {
        for (var i = 0; i < children.length; i++) {
          var childRecord = st.last[children[i]];
          if (!childRecord) continue;
          await t.test(childRecord.name, { __rerunBase: String(children[i]).replace(/:\(\d+\)$/, '') }, function () {});
        }
      };
    }
  }
  function rerunPassed(node) {
    var r = node.result;
    if (!r || r.error || r.cancelled) return false;
    if (!(r.passed || r.skipped || r.todo)) return false;
    return node.children.every(function (c) { return c._omitted || rerunPassed(c); });
  }
  function rerunWrite() {
    var st = rerunInit();
    if (!st) return;
    var attempt = {};
    (function walk(node) {
      node.children.forEach(function (c) {
        if (c._omitted) return;
        if (c._rerunKey && rerunPassed(c)) {
          attempt[c._rerunKey] = {
            passed_on_attempt: c._replay ? c._replay.passed_on_attempt : st.attempt,
            name: c.name,
            duration_ms: c._replay && c._replay.duration_ms !== undefined ? c._replay.duration_ms : c.result.duration_ms,
            children: c.children.map(function (k) { return k._rerunKey; }).filter(Boolean),
          };
        }
        walk(c);
      });
    })(root);
    try {
      require('node:fs').writeFileSync(st.file, JSON.stringify(st.prev.concat([attempt]), null, 2));
    } catch (_) {}
  }

  function TestNode(name, options, fn, parent) {
    this.name = name == null ? '<anonymous>' : String(name);

    this.options = Object.getPrototypeOf(options || {}) === null ? options : Object.assign(Object.create(null), options);
    this.fn = fn || null;
    this.parent = parent || null;
    this.testId = ++nextTestId;
    this.depth = parent ? parent.depth + 1 : 0;
    this.children = [];

    this._childRandom = globalThis.__cruft_test_randomize
      ? createSeededGenerator(Number(globalThis.__cruft_test_random_seed) >>> 0)
      : null;

    this.hooks = { before: [], after: [], beforeEach: [], afterEach: [] };
    this.result = {
      name: this.name,
      passed: false,
      skipped: false,
      todo: false,
      expectFailure: false,
      expectFailureLabel: '',
      cancelled: false,
      error: null,
      duration_ms: 0,
      isSuite: false,
      depth: this.depth,
      location: this.options.__loc || null,
    };

    this.isDescribe = false;

    this._donePromise = null;
    this._resolveDone = null;
  }

  TestNode.prototype.donePromise = function () {
    var self = this;
    if (this._done) return Promise.resolve();
    if (!this._donePromise) {
      this._donePromise = new Promise(function (res) {
        self._resolveDone = res;
      });
    }
    return this._donePromise;
  };

  TestNode.prototype.markDone = function () {
    this._done = true;
    if (this._resolveDone) this._resolveDone();
  };

  function collectEachHooks(node, kind) {
    var chain = [];
    var s = node.parent;
    var stack = [];
    while (s) {
      stack.push(s);
      s = s.parent;
    }

    if (kind === 'beforeEach') {
      for (var i = stack.length - 1; i >= 0; i--) chain = chain.concat(stack[i].hooks.beforeEach);
    } else {
      for (var j = 0; j < stack.length; j++) chain = chain.concat(stack[j].hooks.afterEach);
    }
    return chain;
  }

  var testContextStore;

  function getTestContext() {
    return testContextStore && testContextStore.getStore();
  }

  function withTestContext(ctx, fn) {
    if (!testContextStore) {
      testContextStore = new (require('node:async_hooks').AsyncLocalStorage)();
    }
    return testContextStore.run(ctx, fn);
  }
  function sourceFileFromLocation(loc) {
    if (!loc) return null;
    loc = String(loc);
    var m = loc.match(/^(.*):\d+:\d+$/);
    var file = m ? m[1] : loc;
    if (file.indexOf('file://') === 0) file = file.slice('file://'.length);
    return file;
  }
  function withNodeFileGlobals(node, fn) {
    var file = sourceFileFromLocation(node && node.result && node.result.location);
    if (!file) return fn();
    var hadFilename = Object.prototype.hasOwnProperty.call(globalThis, '__filename');
    var hadDirname = Object.prototype.hasOwnProperty.call(globalThis, '__dirname');
    var prevFilename = globalThis.__filename;
    var prevDirname = globalThis.__dirname;
    globalThis.__filename = file;
    globalThis.__dirname = file.slice(0, file.lastIndexOf('/'));
    try {
      return fn();
    } finally {
      if (hadFilename) globalThis.__filename = prevFilename;
      else delete globalThis.__filename;
      if (hadDirname) globalThis.__dirname = prevDirname;
      else delete globalThis.__dirname;
    }
  }

  function runMaybeAsync(fn, args, thisArg, ctx) {

    return new Promise(function (resolve, reject) {
      var settled = false;
      function done(err) {
        if (settled) return;
        settled = true;
        if (err) reject(err);
        else resolve();
      }
      var usesCallback = fn.length >= args.length + 1;
      var ret;
      try {
        ret = withTestContext(ctx === undefined ? getTestContext() : ctx, function () {
          return usesCallback ? fn.apply(thisArg || null, args.concat([done])) : fn.apply(thisArg || null, args);
        });
      } catch (e) {
        if (!settled) {
          settled = true;
          reject(e);
        }
        return;
      }
      if (ret && typeof ret.then === 'function') {
        ret.then(
          function () {
            if (!settled) {
              settled = true;
              resolve();
            }
          },
          function (e) {
            if (!settled) {
              settled = true;
              reject(e);
            }
          }
        );
      } else if (!usesCallback) {
        if (!settled) {
          settled = true;
          resolve();
        }
      }
    });
  }

  function hookFn(entry) {
    return entry && typeof entry === 'object' && entry.fn ? entry.fn : entry;
  }

  function hookNode(entry, fallback) {
    return entry && typeof entry === 'object' && entry.node ? entry.node : fallback;
  }

  function makeHookEntry(fn, node) {
    return { fn: fn, node: node };
  }

  function runNode(node, ctxFactory, onResult, onStart) {
    var opts = node.options;
    inheritExpectedFailure(node);
    var skip = !!opts.skip;
    var todo = isTodoOption(opts.todo);
    if (node._building && node._buildPromise) {
      return node._buildPromise.then(function () {
        if (!shouldRunChild(node)) {
          node._omitted = true;
          node.markDone();
          return undefined;
        }
        return runNode(node, ctxFactory, onResult, onStart);
      });
    }
    var start = now();

    if (onStart) onStart(node);

    if (skip) {
      node.result.skipped = true;
      node.result.passed = true;

      node.result.isSuite = !!node.isDescribe;
      node.result.duration_ms = now() - start;
      onResult(node);
      node.markDone();
      return Promise.resolve();
    }

    inheritTodo(node);
    var isSuite = node.isDescribe || node.children.length > 0;
    node.result.isSuite = isSuite && node.isDescribe;
    if (node.options.__todo) todo = true;

    if (node.isDescribe) {

      return runHooks(node.hooks.before, node, ctxFactory)
        .then(
          function () {
            return runChildrenSequential(node, ctxFactory, onResult, onStart);
          },
          function (e) {

            node.result.error = e;
            cancelChildrenByParent(node, onResult, onStart);
          }
        )
        .then(function () {
          return runHooks(node.hooks.after, node, ctxFactory);
        })
        .then(
          function () {
            finishSuite(node, start, onResult);
          },
          function (e) {
            node.result.error = e;
            finishSuite(node, start, onResult);
          }
        );
    }

    var beforeEach = collectEachHooks(node, 'beforeEach');
    var afterEach = collectEachHooks(node, 'afterEach');
    var ctx = ctxFactory(node);
    var hasSubtestsMarker = { any: false };

    return runHooks(beforeEach, node, ctxFactory, true)
      .then(function () {
        if (!node.fn) return undefined;
        return withNodeFileGlobals(node, function () {
          var result = withDiagnosticsContext(node._diagnosticContext, function () {
            return runMaybeAsync(node.fn, [ctx], ctx, ctx);
          });
          var timeout = node.options && node.options.timeout;
          if (
            typeof timeout === 'number' &&
            isFinite(timeout) &&
            timeout > 0 &&
            result &&
            typeof result.then === 'function' &&
            globalThis.setTimeout
          ) {
            var timer = setTimeout(function () {
              node.result.cancelled = true;
              var signal = ctx.signal;
              if (signal && typeof signal.__cruftAbort === 'function') signal.__cruftAbort();
            }, Math.floor(timeout));
            return result.then(
              function (value) {
                if (globalThis.clearTimeout) clearTimeout(timer);
                return value;
              },
              function (err) {
                if (globalThis.clearTimeout) clearTimeout(timer);
                throw err;
              }
            );
          }
          return result;
        });
      })
      .then(
        function () {
          node.result.passed = true;
        },
        function (e) {
          node.result.passed = false;
          node.result.error = e;
        }
      )
      .then(function () {

        if (node.children.length) {
          hasSubtestsMarker.any = true;
          if (node._childRandom) {
            return runChildrenSequential(node, ctxFactory, onResult, onStart);
          }
          return Promise.all(
            node.children.map(function (c) {
              return c.donePromise();
            })
          );
        }
        return undefined;
      })
      .then(function () {
        return runHooks(afterEach, node, ctxFactory, true);
      })
      .then(function () {
        return runHooks(node.hooks.after, node, ctxFactory);
      })
      .then(function () {

        if (ctx && ctx._mock) ctx._mock.restoreAll();

        if (ctx && ctx._planExpected != null && !node.result.error) {
          var actual = ctx._planCount || 0;
          if (actual !== ctx._planExpected) {
            node.result.passed = false;
            node.result.error = new Error(
              'plan expected ' + ctx._planExpected + ' assertions but ' + actual + ' ran'
            );
          }
        }
      })
      .then(
        function () {
          finishLeaf(node, todo, start, onResult, hasSubtestsMarker.any);
        },
        function (e) {
          if (!node.result.error) node.result.error = e;
          node.result.passed = false;
          finishLeaf(node, todo, start, onResult, hasSubtestsMarker.any);
        }
      );
  }

  function cancelChildrenByParent(node, onResult, onStart) {
    var parentOnly = node._inOnly || (node.options && node.options.only) || false;
    var parentMatch = node._inMatch || nameMatches(node);
    for (var i = 0; i < node.children.length; i++) {
      var child = node.children[i];
      if (child._omitted) continue;
      child._inOnly = parentOnly;
      child._inMatch = parentMatch;
      if (!shouldRunChild(child)) {
        child._omitted = true;
        continue;
      }
      inheritTodo(child);
      var err = new Error('test did not finish before its parent and was cancelled');
      err.code = 'ERR_TEST_FAILURE';
      err.failureType = 'cancelledByParent';
      child._cancelledByParent = true;
      child.result.passed = false;
      child.result.cancelled = true;
      child.result.todo = !!child.options.__todo;
      child.result.error = err;
      child.result.duration_ms = 0;
      if (onStart) onStart(child);
      if (child.isDescribe || child.children.length) cancelChildrenByParent(child, onResult, onStart);
      child.result.isSuite = !!child.isDescribe;
      onResult(child);
      child.markDone();
    }
  }

  function finishLeaf(node, todo, start, onResult, hadSubtests) {
    node.result.todo = todo;
    if (todo) node.result.passed = true;

    if (hadSubtests) {
      for (var i = 0; i < node.children.length; i++) {
        if (node.children[i]._omitted) continue;
        var cr = node.children[i].result;
        if (!cr.passed && !cr.skipped && !cr.todo) {
          node.result.passed = false;
          break;
        }
      }
      node.result.isSuite = false;
    }
    applyExpectedFailureResult(node, hadSubtests);
    node.result.duration_ms = now() - start;
    onResult(node);
    node.markDone();
  }

  function finishSuite(node, start, onResult) {
    var allPass = true;
    for (var i = 0; i < node.children.length; i++) {
      if (node.children[i]._omitted) continue;
      var cr = node.children[i].result;
      if (!cr.passed && !cr.skipped && !cr.todo) allPass = false;
    }
    if (node.result.error) allPass = false;
    node.result.passed = allPass;
    applyExpectedFailureResult(node, node.children.length > 0);
    node.result.duration_ms = now() - start;
    onResult(node);
    node.markDone();
  }

  function runHooks(hooks, fallbackNode, ctxFactory, eachTest) {
    var p = Promise.resolve();
    hooks.forEach(function (h) {
      p = p.then(function () {
        var owner = hookNode(h, fallbackNode);
        var ctx = owner && ctxFactory ? ctxFactory(owner) : undefined;
        if (!ctx) return runMaybeAsync(hookFn(h), []);

        var argCtx = eachTest && fallbackNode !== owner ? ctxFactory(fallbackNode) : ctx;
        return runMaybeAsync(hookFn(h), [argCtx], argCtx, ctx);
      });
    });
    return p;
  }

  function runChildrenSequential(node, ctxFactory, onResult, onStart) {
    var p = Promise.resolve();
    var parentOnly = node._inOnly || (node.options && node.options.only) || false;
    var parentMatch = node._inMatch || nameMatches(node);
    var pending = node.children.slice();
    var scheduled = [];
    while (pending.length) {
      var child;
      if (node._childRandom && pending.length > 1) {
        child = pending.splice(Math.floor(node._childRandom() * pending.length), 1)[0];
      } else {
        child = pending.shift();
      }

      if (child._omitted) continue;
      child._inOnly = parentOnly;
      child._inMatch = parentMatch;
      if (!shouldRunChild(child)) {
        child._omitted = true;
        continue;
      }
      scheduled.push(child);
    }
    var limit = effectiveConcurrency(node);
    if (limit <= 1) {
      scheduled.forEach(function (scheduledChild) {
        p = p.then(function () {
          return runNode(scheduledChild, ctxFactory, onResult, onStart);
        });
      });
      return p;
    }

    return new Promise(function (resolve, reject) {
      var next = 0;
      var running = 0;
      var failed = false;
      function pump() {
        if (failed) return;
        if (next >= scheduled.length && running === 0) {
          resolve();
          return;
        }
        while (running < limit && next < scheduled.length) {
          var c = scheduled[next++];
          running++;
          Promise.resolve()
            .then(function (cc) { return function () { return runNode(cc, ctxFactory, onResult, onStart); }; }(c))
            .then(
              function () { running--; pump(); },
              function (e) { failed = true; reject(e); }
            );
        }
      }
      pump();
    });
  }

  function effectiveConcurrency(node) {
    for (var n = node; n; n = n.parent) {
      var c = n.options && n.options.concurrency;
      if (c === true) return Infinity;
      if (c === false) return 1;
      if (typeof c === 'number' && isFinite(c) && c >= 1) return Math.floor(c);
      if (typeof c === 'number' && c === Infinity) return Infinity;
    }
    return 1;
  }

  var kernel = {
    TestNode: TestNode,
    runNode: runNode,
  };

  var activeRegistrationFile = null;

  function captureCallSite() {
    var stack = String(new Error().stack || '').split('\n');
    for (var i = 2; i < stack.length; i++) {
      var line = stack[i];
      if (!line || line.indexOf('test_runner') !== -1 || line.indexOf('cruft-test-driver-') !== -1) continue;
      var m = line.match(/\(?([^()\s]+:\d+:\d+)\)?\s*$/);
      if (m) return m[1].indexOf('file://') === 0 ? m[1].slice('file://'.length) : m[1];
    }
    return undefined;
  }
  function captureLocation() {

    if (globalThis.__cruft_current_test_file) {
      activeRegistrationFile = String(globalThis.__cruft_current_test_file);
      return activeRegistrationFile;
    }
    var err = new Error();
    var stack = err.stack ? String(err.stack).split('\n') : [];
    for (var i = 2; i < stack.length; i++) {
      var line = stack[i];
      if (line && line.indexOf('test_runner') === -1 && line.indexOf('cruft-test-driver-') === -1) {
        var m = line.match(/\(?([^()\s]+:\d+:\d+)\)?\s*$/);
        if (m) {
          var loc = m[1];
          var fm = loc.match(/^(.*):\d+:\d+$/);
          var file = fm ? fm[1] : loc;
          if (file.indexOf('file://') === 0) file = file.slice('file://'.length);
          if (!activeRegistrationFile) activeRegistrationFile = file;
          return activeRegistrationFile || loc;
        }
      }
    }
    if (activeRegistrationFile) return activeRegistrationFile;
    return null;
  }

  function normalizeArgs(name, options, fn) {

    if (typeof name === 'function') {
      fn = name;
      name = undefined;
      options = undefined;
    } else if (typeof name === 'object' && name !== null) {
      fn = options;
      options = name;
      name = undefined;
    }
    if (typeof options === 'function') {
      fn = options;
      options = undefined;
    }

    options = Object.assign(Object.create(null), options || {});

    if (Object.prototype.hasOwnProperty.call(options, 'name')) name = options.name;
    if (Object.prototype.hasOwnProperty.call(options, 'fn')) fn = options.fn;
    return { name: name, options: options, fn: fn };
  }

  function outOfRange(name, value, range) {
    if (range === undefined) {
      var e = new RangeError('The value of "' + name + '" is out of range. Received ' + String(value));
      e.code = 'ERR_OUT_OF_RANGE';
      return e;
    }
    return globalThis.__cruft_node_out_of_range(name, range, value);
  }

  function invalidArgValue(name, value) {
    var e = new TypeError('The argument "' + name + '" is invalid. Received ' + String(value));
    e.code = 'ERR_INVALID_ARG_VALUE';
    return e;
  }

  function invalidState(message) {
    var e = new Error(message || 'Invalid state');
    e.code = 'ERR_INVALID_STATE';
    return e;
  }

  function defineFunctionShape(fn, source) {
    if (typeof source !== 'function') return;
    try {
      Object.defineProperty(fn, 'name', Object.getOwnPropertyDescriptor(source, 'name'));
    } catch (_) {}
    try {
      Object.defineProperty(fn, 'length', Object.getOwnPropertyDescriptor(source, 'length'));
    } catch (_) {}
  }

  function ownKeys(object) {
    return Object.keys(Object(object));
  }

  function normalizeExpectedFailure(value) {
    if (value === undefined || value === false || value === null) return null;
    if (value === true) return { active: true, label: '', matcher: null };
    if (typeof value === 'string') return { active: true, label: value, matcher: null };
    if (typeof value === 'function') return { active: true, label: '', matcher: value };
    if (value instanceof RegExp) return { active: true, label: '', matcher: value };
    if (typeof value === 'object') {
      var keys = ownKeys(value);
      if (keys.length === 0) throw invalidArgValue('options.expectFailure', value);
      var hasLabel = Object.prototype.hasOwnProperty.call(value, 'label');
      var hasMatch = Object.prototype.hasOwnProperty.call(value, 'match');
      if ((hasLabel || hasMatch) && keys.every(function (k) { return k === 'label' || k === 'match'; })) {
        return {
          active: true,
          label: hasLabel ? String(value.label) : '',
          matcher: hasMatch ? value.match : null,
        };
      }
      return { active: true, label: '', matcher: value };
    }
    return { active: true, label: '', matcher: null };
  }

  function isTodoOption(v) {
    return v !== undefined && v !== false && v !== null;
  }
  function inheritTodo(node) {
    if (!node || !node.options) return;
    if (node.options.__todoNormalized) return;
    var t = isTodoOption(node.options.todo);
    if (!t && node.parent && node.parent.options && node.parent.options.__todo) t = true;
    node.options.__todo = t;
    node.options.__todoNormalized = true;
  }

  function inheritExpectedFailure(node) {
    if (!node || !node.options) return;
    if (node.options.__expectFailureNormalized) return;
    if (Object.prototype.hasOwnProperty.call(node.options, 'expectFailure')) {
      node.options.__expectFailure = normalizeExpectedFailure(node.options.expectFailure);
    } else if (node.parent && node.parent.options && node.parent.options.__expectFailure) {
      node.options.__expectFailure = node.parent.options.__expectFailure;
    } else {
      node.options.__expectFailure = null;
    }
    node.options.__expectFailureNormalized = true;
  }

  function errorString(error) {
    if (!error) return '';
    var msg = error && error.message !== undefined ? String(error.message) : String(error);
    var name = error && error.name ? String(error.name) : '';
    return name ? name + ': ' + msg : msg;
  }

  function objectMatcherMatches(pattern, error) {
    if (!pattern || typeof pattern !== 'object') return false;
    var keys = ownKeys(pattern);
    for (var i = 0; i < keys.length; i++) {
      var key = keys[i];
      if (!error || error[key] !== pattern[key]) return false;
    }
    return true;
  }

  function expectedFailureMatches(meta, error) {
    if (!meta || !meta.active) return false;
    var matcher = meta.matcher;
    if (!matcher) return true;
    if (matcher instanceof RegExp) return matcher.test(errorString(error));
    if (typeof matcher === 'function') {
      if (matcher.prototype) return error instanceof matcher;
      try {
        return !!matcher(error);
      } catch (e) {
        return false;
      }
    }
    if (typeof matcher === 'object') return objectMatcherMatches(matcher, error);
    return true;
  }

  function applyExpectedFailureResult(node, hadSubtests) {
    var meta = node.options && node.options.__expectFailure;
    if (!meta || !meta.active || node.result.skipped || node.result.todo) return;
    node.result.expectFailure = true;
    node.result.expectFailureLabel = meta.label || '';
    if (hadSubtests) {
      node.result.passed = true;
      return;
    }
    if (node.result.passed) {
      node.result.passed = false;
      node.result.error = new Error('test was expected to fail but passed');
      return;
    }
    if (expectedFailureMatches(meta, node.result.error)) {
      node.result.passed = true;
    }
  }

  function validateTestOptions(options) {
    if (!options || typeof options !== 'object') return;
    if (Object.prototype.hasOwnProperty.call(options, 'expectFailure')) {
      options.__expectFailure = normalizeExpectedFailure(options.expectFailure);
      options.__expectFailureNormalized = true;
    }
    if (Object.prototype.hasOwnProperty.call(options, 'timeout')) {
      var timeout = options.timeout;
      if (timeout !== null && timeout !== undefined && timeout !== Infinity) {
        if (typeof timeout !== 'number') throw invalidArgType('options.timeout', 'number', timeout);

        if (Number.isNaN(timeout) || timeout < 0 || timeout > 2147483647) {
          throw outOfRange('options.timeout', timeout, '>= 0 && <= 2147483647');
        }
      }
    }
    if (Object.prototype.hasOwnProperty.call(options, 'concurrency')) {
      var concurrency = options.concurrency;
      if (concurrency !== null && concurrency !== undefined && concurrency !== true && concurrency !== false) {
        if (typeof concurrency !== 'number') throw invalidArgType('options.concurrency', ['boolean', 'number'], concurrency);

        if (!Number.isInteger(concurrency)) {
          throw outOfRange('options.concurrency', concurrency, 'an integer');
        }
        if (concurrency < 1 || concurrency > 4294967295) {
          throw outOfRange('options.concurrency', concurrency, '>= 1 && <= 4294967295');
        }
      }
    }
    if (Object.prototype.hasOwnProperty.call(options, 'signal')) {
      var signal = options.signal;
      if (
        signal !== undefined &&
        signal !== null &&
        (!signal ||
          (typeof signal !== 'object' && typeof signal !== 'function') ||
          typeof signal.aborted !== 'boolean' ||
          typeof signal.addEventListener !== 'function')
      ) {
        throw invalidArgType('signal', 'AbortSignal', signal);
      }
    }
    if (Object.prototype.hasOwnProperty.call(options, 'tags')) {
      options.__tags = normalizeTags(options.tags);
      if (options.__tags.length) emitTagsExperimentalWarning();
    }
  }

  var emittedTagsExperimentalWarning = false;
  function emitTagsExperimentalWarning() {
    if (emittedTagsExperimentalWarning || globalThis.__cruft_test_tags_warning_emitted) return;
    emittedTagsExperimentalWarning = true;
    globalThis.__cruft_test_tags_warning_emitted = true;
    if (typeof process !== 'undefined' && process && typeof process.emitWarning === 'function') {
      process.emitWarning('Test tags is an experimental feature and might change at any time', {
        type: 'ExperimentalWarning',
      });
    }
  }

  function normalizeTags(tags) {
    if (tags === undefined) return [];
    if (!Array.isArray(tags)) throw invalidArgType('options.tags', 'Array', tags);
    var out = [];
    var seen = Object.create(null);
    for (var i = 0; i < tags.length; i++) {
      var tag = tags[i];
      if (typeof tag !== 'string') throw invalidArgType('options.tags', 'string', tag);
      if (tag === '') throw invalidArgValue('options.tags', tag);

      if (/[\s&|!()*]/.test(tag)) throw invalidArgValue('options.tags', tag);
      var canonical = tag.toLowerCase();
      if (canonical === 'and' || canonical === 'or' || canonical === 'not') {
        var reserved = new TypeError("The property 'options.tags[" + i + "]' must not be the reserved word '" + canonical + "'");
        reserved.code = 'ERR_INVALID_ARG_VALUE';
        throw withCodeInStack(reserved);
      }
      if (!seen[canonical]) {
        seen[canonical] = true;
        out.push(canonical);
      }
    }
    return out;
  }

  function normalizeTestTagFilters(filters) {
    if (filters == null) return null;
    if (!Array.isArray(filters)) filters = [filters];
    if (filters.length === 0) return null;
    var out = [];
    for (var i = 0; i < filters.length; i++) {
      var filter = filters[i];
      if (typeof filter !== 'string') {
        throw invalidArgType('options.testTagFilters[' + i + ']', 'string', filter);
      }
      if (filter === '') {
        throw invalidArgValue('options.testTagFilters[' + i + ']', filter);
      }
      out.push(filter.toLowerCase());
    }
    return out;
  }

  function withCodeInStack(error) {
    if (typeof error.stack === 'string') {
      error.stack = error.stack.replace(/^([A-Za-z]*Error): /, '$1 [' + error.code + ']: ');
    }
    return error;
  }

  function tagFilterSyntaxError(name, detail) {
    var error = new TypeError("The argument '" + String(name) + "' " + detail);
    error.code = 'ERR_INVALID_ARG_VALUE';
    return withCodeInStack(error);
  }

  function tagFilterInvalidValue(name, value) {
    var error = new TypeError(
      "The argument '" + String(name) + "' is invalid. Received '" + String(value) + "'"
    );
    error.code = 'ERR_INVALID_ARG_VALUE';
    return error;
  }

  function tokenizeTagFilterExpression(expression, name) {
    var tokens = [];
    var index = 0;
    while (index < expression.length) {
      var ch = expression[index];
      if (/\s/.test(ch)) {
        index++;
        continue;
      }
      if (ch === '(' || ch === ')' || ch === '!') {
        tokens.push({ type: ch, text: ch, pos: index });
        index++;
        continue;
      }
      if (ch === '&' || ch === '|') {
        if (expression[index + 1] !== ch) throw tagFilterSyntaxError(name, "unexpected token '" + ch + "' at position " + index);
        tokens.push({ type: ch === '&' ? 'and' : 'or', text: ch + ch, pos: index });
        index += 2;
        continue;
      }
      var start = index;
      while (index < expression.length && !/\s/.test(expression[index]) &&
             expression[index] !== '(' && expression[index] !== ')' &&
             expression[index] !== '!' && expression[index] !== '&' && expression[index] !== '|') {
        index++;
      }
      var value = expression.slice(start, index);
      var word = value.toLowerCase();
      tokens.push({ type: word === 'and' || word === 'or' || word === 'not' ? word : 'tag', value: word, text: value, pos: start });
    }
    return tokens;
  }

  function parseTagFilterExpression(expression, name) {
    if (typeof expression !== 'string') {
      throw invalidArgType(name || 'expression', 'string', expression);
    }
    var tokens = tokenizeTagFilterExpression(expression, name || 'expression');
    var position = 0;
    var argName = name || 'expression';

    var invalid = function () {
      var token = tokens[position];
      throw tagFilterSyntaxError(argName, token
        ? "unexpected token '" + token.text + "' at position " + token.pos
        : "unexpected token 'EOF' at position " + expression.length);
    };
    var peek = function () { return tokens[position]; };
    var consume = function () { return tokens[position++]; };
    var parsePrimary = function () {
      var token = peek();
      if (!token) return invalid();
      if (token.type === 'tag') {
        consume();
        return { type: 'tag', value: token.value };
      }
      if (token.type === '(') {
        consume();
        var nested = parseOr();
        var close = peek();
        if (!close || close.type !== ')') {
          throw tagFilterSyntaxError(argName, "expected ')' at position " + (close ? close.pos : expression.length));
        }
        consume();
        return nested;
      }
      return invalid();
    };
    var parseNot = function () {
      if (peek() && (peek().type === 'not' || peek().type === '!')) {
        consume();
        return { type: 'not', value: parseNot() };
      }
      return parsePrimary();
    };
    var parseAnd = function () {
      var left = parseNot();
      while (peek() && peek().type === 'and') {
        consume();
        left = { type: 'and', left: left, right: parseNot() };
      }
      return left;
    };
    var parseOr = function () {
      var left = parseAnd();
      while (peek() && peek().type === 'or') {
        consume();
        left = { type: 'or', left: left, right: parseAnd() };
      }
      return left;
    };
    if (tokens.length === 0) return invalid();
    var parsed = parseOr();
    if (position !== tokens.length) return invalid();
    return parsed;
  }

  function tagFilterPatternMatches(pattern, tag) {
    var patternIndex = 0;
    var tagIndex = 0;
    var star = -1;
    var restart = 0;
    while (tagIndex < tag.length) {
      if (patternIndex < pattern.length && pattern[patternIndex] !== '*' && pattern[patternIndex] === tag[tagIndex]) {
        patternIndex++;
        tagIndex++;
      } else if (patternIndex < pattern.length && pattern[patternIndex] === '*') {
        star = patternIndex++;
        restart = tagIndex;
      } else if (star !== -1) {
        patternIndex = star + 1;
        tagIndex = ++restart;
      } else {
        return false;
      }
    }
    while (patternIndex < pattern.length && pattern[patternIndex] === '*') patternIndex++;
    return patternIndex === pattern.length;
  }

  function evaluateTagFilterExpression(expression, tags) {
    if (expression.type === 'tag') {
      var iterator = tags.values();
      for (var next = iterator.next(); !next.done; next = iterator.next()) {
        if (tagFilterPatternMatches(expression.value, next.value)) return true;
      }
      return false;
    }
    if (expression.type === 'not') return !evaluateTagFilterExpression(expression.value, tags);
    if (expression.type === 'and') {
      return evaluateTagFilterExpression(expression.left, tags) && evaluateTagFilterExpression(expression.right, tags);
    }
    return evaluateTagFilterExpression(expression.left, tags) || evaluateTagFilterExpression(expression.right, tags);
  }

  function evaluateTagFilters(filters, tags) {
    for (var i = 0; i < filters.length; i++) {
      if (!evaluateTagFilterExpression(filters[i], tags)) return false;
    }
    return true;
  }

  function ownTags(node) {
    if (!node || !node.options) return [];
    if (node.options.__tags) return node.options.__tags;
    if (Object.prototype.hasOwnProperty.call(node.options, 'tags')) {
      node.options.__tags = normalizeTags(node.options.tags);
      return node.options.__tags;
    }
    return [];
  }

  function flattenedTags(node) {
    var chain = [];
    var n = node;
    while (n && n.parent) {
      chain.push(n);
      n = n.parent;
    }
    var out = [];
    var seen = Object.create(null);
    for (var i = chain.length - 1; i >= 0; i--) {
      var tags = ownTags(chain[i]);
      for (var j = 0; j < tags.length; j++) {
        var tag = tags[j];
        if (!seen[tag]) {
          seen[tag] = true;
          out.push(tag);
        }
      }
    }
    return Object.freeze(out);
  }

  var nextTestId = 0;
  var root = new TestNode('<root>', {}, null, null);
  root.isDescribe = true;
  var currentSuite = root;
  var scheduled = false;
  var hasOnly = false;
  var namePattern = null;

  function nameMatches(node) {
    if (!namePattern) return false;
    try {
      return namePattern.test(node.name);
    } catch (e) {
      return false;
    }
  }
  function nodeContainsOnly(node) {
    if (node.options && node.options.only) return true;
    return node.children.some(nodeContainsOnly);
  }
  function nodeMatchesTree(node) {
    if (nameMatches(node)) return true;
    return node.children.some(nodeMatchesTree);
  }

  function parseTestPattern(pattern) {
    var m = /^\/([\s\S]*)\/([a-z]*)$/.exec(pattern);
    return m ? new RegExp(m[1], m[2]) : new RegExp(pattern);
  }

  var cliTagFilters = null;
  var cliSkipPatterns = null;
  var cliFiltersPrepared = false;
  function prepareCliFilters() {
    if (cliFiltersPrepared) return;
    cliFiltersPrepared = true;
    var tags = globalThis.__cruft_test_tag_filters;
    if (Array.isArray(tags) && tags.length) {
      cliTagFilters = tags.map(function (f, i) {
        return parseTagFilterExpression(String(f).toLowerCase(), '--experimental-test-tag-filter[' + i + ']');
      });
    }
    var skips = globalThis.__cruft_test_skip_patterns;
    if (Array.isArray(skips) && skips.length) cliSkipPatterns = skips.map(function (p) { return parseTestPattern(String(p)); });
  }

  function inheritedTagSet(node) {
    var set = new Set();
    for (var n = node; n; n = n.parent) {
      var own = ownTags(n);
      for (var i = 0; i < own.length; i++) set.add(own[i]);
    }
    return set;
  }

  function nodeMatchesTagTree(node) {
    if (node.isDescribe || node.children.length) return node.children.some(nodeMatchesTagTree);
    return evaluateTagFilters(cliTagFilters, inheritedTagSet(node));
  }
  function nodeSkippedByPattern(node) {
    if (!cliSkipPatterns) return false;
    for (var i = 0; i < cliSkipPatterns.length; i++) if (cliSkipPatterns[i].test(node.name)) return true;
    return false;
  }

  function shouldRunChild(child) {

    if (child._buildPromise && child._building) return true;
    if (nodeSkippedByPattern(child)) return false;
    if (cliTagFilters && !nodeMatchesTagTree(child)) return false;
    var onlyOk = !hasOnly || child._inOnly || nodeContainsOnly(child);
    var matchOk = !namePattern || child._inMatch || nodeMatchesTree(child);
    return onlyOk && matchOk;
  }

  var counts = { tests: 0, suites: 0, pass: 0, fail: 0, cancelled: 0, skipped: 0, todo: 0 };
  var failures = [];
  var runStart = 0;
  var outputBuffer = '';
  function reporterDestination() {
    var d = globalThis.__cruft_test_reporter_destination;
    return d && d !== 'stdout' && d !== 'stderr' ? String(d) : '';
  }

  function out(s) {
    if (reporterDestination()) {
      outputBuffer += s;
      return;
    }
    if (globalThis.__cruft_test_reporter_destination === 'stderr' && globalThis.process && process.stderr && process.stderr.write) {
      process.stderr.write(s);
      return;
    }
    if (globalThis.process && process.stdout && process.stdout.write) {
      process.stdout.write(s);
    } else {

      globalThis.console && console.log(s.replace(/\n$/, ''));
    }
  }

  function indent(depth) {
    var s = '';
    for (var i = 0; i < depth; i++) s += '  ';
    return s;
  }

  function tapIndent(depth) {
    return indent(depth * 2);
  }

  function directiveReason(r, options) {
    var reason;
    if (r.skipped) reason = r.skipMessage !== undefined ? r.skipMessage : options && options.skip;
    else reason = r.todoMessage !== undefined ? r.todoMessage : options && options.todo;
    return typeof reason === 'string' && reason !== '' ? ' ' + reason : '';
  }

  function fmtDuration(ms) {
    return '(' + ms.toFixed(6).replace(/0+$/, '').replace(/\.$/, '') + 'ms)';
  }

  var diagnosticsChannel = null;
  var diagnosticsAsyncContext = null;
  var diagnosticsStartCaptureInstalled = false;
  function dc() {
    if (diagnosticsChannel !== null) return diagnosticsChannel;
    try {
      diagnosticsChannel = require('node:diagnostics_channel');
    } catch (_) {
      diagnosticsChannel = false;
    }
    return diagnosticsChannel;
  }

  function installDiagnosticsStartCapture() {
    if (diagnosticsStartCaptureInstalled) return;
    var mod = dc();
    if (!mod || typeof mod.channel !== 'function') return;
    try {
      diagnosticsAsyncContext = require('node:async_hooks');
      if (!diagnosticsAsyncContext || typeof diagnosticsAsyncContext.AsyncLocalStorage !== 'function') return;
      var start = mod.channel('tracing:node.test:start');
      if (!start || typeof start.subscribe !== 'function') return;
      start.subscribe(function (data) {
        if (!data || typeof data !== 'object') return;
        try {
          data.__cruftTestDiagnosticSnapshot = diagnosticsAsyncContext.AsyncLocalStorage.snapshot();
        } catch (_) {}
      });
      diagnosticsStartCaptureInstalled = true;
    } catch (_) {}
  }

  function withDiagnosticsContext(snapshot, fn) {
    if (typeof snapshot !== 'function') return fn();
    return snapshot(fn);
  }

  function testEventType(node) {
    return node.isDescribe || node.name === '<root>' ? 'suite' : 'test';
  }

  function publishTestDiagnostic(kind, node) {
    var mod = dc();
    if (!mod || typeof mod.channel !== 'function') return;
    try {
      var data = {
        name: node.name,
        type: testEventType(node),
      };
      mod.channel('tracing:node.test:' + kind).publish(data);
      return data.__cruftTestDiagnosticSnapshot;
    } catch (_) {}
  }

  var reporterName = null;
  function reporter() {
    if (reporterName === null) {
      var r = globalThis.__cruft_test_reporter;
      reporterName = r === 'tap' || r === 'junit' || r === 'dot' ? r
        : typeof r === 'string' && r !== '' && r !== 'spec' && r !== 'lcov' ? 'custom' : 'spec';
    }
    return reporterName;
  }
  var tapHeaderEmitted = false;
  function ensureTapHeader() {
    if (!tapHeaderEmitted) {
      tapHeaderEmitted = true;
      out('TAP version 13\n');
    }
  }
  function finishRunTap(total) {
    tapDrain(root);
    out('1..' + reportedChildren(root).length + '\n');
    out('# tests ' + counts.tests + '\n');
    out('# suites ' + counts.suites + '\n');
    out('# pass ' + counts.pass + '\n');
    out('# fail ' + counts.fail + '\n');
    out('# cancelled ' + counts.cancelled + '\n');
    out('# skipped ' + counts.skipped + '\n');
    out('# todo ' + counts.todo + '\n');
    out('# duration_ms ' + total.toFixed(6) + '\n');
  }
  function finishRunJunit(total) {
    out('<testsuites>\n');
    out('<!-- tests ' + counts.tests + ' -->\n');
    out('<!-- pass ' + counts.pass + ' -->\n');
    out('<!-- fail ' + counts.fail + ' -->\n');
    out('<!-- duration_ms ' + total.toFixed(6) + ' -->\n');
    out('</testsuites>\n');
  }
  function flushReporterDestination() {
    var dest = reporterDestination();
    if (!dest) return;
    try {
      require('node:fs').writeFileSync(dest, outputBuffer);
    } catch (_) {}
  }

  function onStart(node) {
    installDiagnosticsStartCapture();
    var snapshot = publishTestDiagnostic('start', node);
    if (snapshot) node._diagnosticContext = snapshot;
    if (node === root) return;
    if (reporter() === 'custom') {
      customEvent('test:enqueue', customData(node));
      customEvent('test:dequeue', customData(node));
      return snapshot;
    }
    if (reporter() === 'junit') return snapshot;
    if (reporter() === 'tap') {
      ensureTapHeader();
      if (!node._announced) {
        node._announced = true;
        if (node.parent && node._tapStartSeq === undefined) {
          node._tapStartSeq = node.parent._tapStarted = (node.parent._tapStarted || 0) + 1;
        }
        tapOut(node, tapIndent(node.depth - 1) + '# Subtest: ' + node.name + '\n');
      }
      return snapshot;
    }
    if (node.isDescribe && reporter() === 'spec') announceSpec(node);
    return snapshot;
  }

  function isStreamOwned(node) {
    for (var n = node; n; n = n.parent) if (n._streamOwned) return true;
    return false;
  }
  function announceSpec(node) {
    if (node === root || node._announced || isStreamOwned(node)) return;
    node._announced = true;
    out(indent(node.depth - 1) + '▶ ' + node.name + '\n');
  }

  function announceSubtestParent(node) {
    if (reporter() === 'spec') announceSpec(node);
  }

  function onResult(node) {
    if (node._replay && node.result) {

      if (node._replay.duration_ms !== undefined) node.result.duration_ms = node._replay.duration_ms;
      node.result.passed_on_attempt = node._replay.passed_on_attempt;
    }
    withDiagnosticsContext(node._diagnosticContext, function () {
      if (node === root) publishTestDiagnostic('start', node);
      if (
        node !== root &&
        !node.isDescribe &&
        !node.result.passed &&
        !node.result.skipped &&
        !node.result.todo &&
        !node.result.cancelled
      ) {
        publishTestDiagnostic('error', node);
      }
      publishTestDiagnostic('end', node);
    });

    if (node !== root) {
      var rc = node.result;
      if (rc.isSuite && node.isDescribe) {

        counts.suites++;

        if (rc.cancelled) counts.cancelled++;
      } else {
        counts.tests++;

        if (rc.cancelled && !(node._cancelledByParent && rc.todo)) counts.cancelled++;
        if (rc.skipped) counts.skipped++;
        else if (rc.todo) counts.todo++;
        else if (node._cancelledByParent) {}
        else if (rc.passed) counts.pass++;
        else counts.fail++;
      }
    }
    if (node === root) return;
    if (
      !node.result.passed &&
      !node.result.skipped &&
      !node.result.todo &&
      !node.result.cancelled &&
      node.result.error
    ) {
      failures.push(node);
    }
    if (reporter() === 'custom') emitCustomResult(node);
    else if (reporter() === 'tap') emitTapResult(node);
    else if (reporter() === 'spec') emitSpecResult(node);
    else if (reporter() === 'dot') emitDotResult(node);
  }

  var custom = null;
  var BUILTIN_STREAM_REPORTERS = {
    get tap() { return tapReporter; },
    get spec() { return specReporter; },
    get dot() { return dotReporter; },
    get junit() { return junitReporter; },
    get lcov() { return lcovReporter; },
  };
  function customEvent(type, data) {
    if (!custom || custom.ended) return;
    custom.sinks.forEach(function (sink) {
      sink.queue.push({ type: type, data: data });
      var w = sink.waiters.shift();
      if (w) w();
    });
  }
  function customFile(node) {
    for (var n = node; n; n = n.parent) {
      if (n.result && n.result.location) return sourceFileFromLocation(n.result.location) || n.result.location;
    }
    return undefined;
  }
  function customData(node) {
    var site = /^(.*):(\d+):(\d+)$/.exec(String(node.options && node.options.__site || ''));
    return {
      name: node.name,
      nesting: Math.max(0, node.depth - 1),
      testNumber: node.parent ? reportedChildren(node.parent).indexOf(node) + 1 : 1,
      file: customFile(node),
      line: site ? Number(site[2]) : undefined,
      column: site ? Number(site[3]) : undefined,
    };
  }
  function emitCustomResult(node) {
    if (node === root || isStreamOwned(node)) return;
    var r = node.result;
    var data = customData(node);
    var kids = reportedChildren(node).length;
    var failed = r.todo && !r.skipped ? false : !(r.passed || r.skipped);
    data.details = { duration_ms: r.duration_ms, type: node.isDescribe ? 'suite' : 'test' };
    if (r.error) data.details.error = r.error;
    else if (failed && kids) {

      var failedKids = reportedChildren(node).filter(function (c) {
        var cr = c.result;
        return cr && !cr.passed && !cr.skipped && !(cr.todo && !cr.error);
      }).length;
      var cause = failedKids + (failedKids === 1 ? ' subtest failed' : ' subtests failed');
      var wrapped = new Error(cause);
      wrapped.code = 'ERR_TEST_FAILURE';
      wrapped.failureType = 'subtestsFailed';
      wrapped.cause = cause;
      data.details.error = wrapped;
    }
    if (r.skipped) data.skip = true;
    if (r.todo) data.todo = true;

    customEvent('test:complete', Object.assign({ passed: !failed }, data));
    node._customReport = { data: data, failed: failed, kids: kids };
    if (node.depth === 1) customReportTree(node);
  }
  function customReportTree(node) {
    var rep = node._customReport;
    if (!rep) return;
    customEvent('test:start', customData(node));
    tapReportOrder(node).forEach(customReportTree);
    if (rep.kids) customEvent('test:plan', { nesting: rep.data.nesting + 1, count: rep.kids, file: rep.data.file });
    customEvent(rep.failed ? 'test:fail' : 'test:pass', rep.data);
  }
  function customFail(error, aborted) {
    var stderr = globalThis.process && process.stderr;
    var text;
    if (aborted) {
      text = 'AbortError: The operation was aborted\nEmitted \'error\' event on Duplex instance at:\n' +
        '{\n  code: \'ABORT_ERR\'\n}\n';
    } else {
      try {
        text = require('node:util').inspect(error) + '\n';
      } catch (_) {
        text = String(error && error.stack || error) + '\n';
      }
    }
    if (stderr && stderr.write) stderr.write(text);
    if (globalThis.process) process.exit(7);
  }
  function sinkWrite(sink, chunk) {
    var text = typeof chunk === 'string' ? chunk : String(chunk);
    var dest = sink.destination;
    if (dest && dest !== 'stdout' && dest !== 'stderr') {
      sink.fileOut += text;
      return;
    }
    (dest === 'stderr' ? process.stderr : process.stdout).write(text);
  }
  function resolveReporterSpecifier(spec) {
    var path = require('node:path');
    var url = require('node:url');
    if (spec.indexOf('file:') === 0) return spec;
    if (spec.charAt(0) === '.' || spec.charAt(0) === '/') return url.pathToFileURL(path.resolve(spec)).href;

    try {
      var cwdRequire = require('node:module').createRequire(path.join(process.cwd(), 'noop.js'));
      return url.pathToFileURL(cwdRequire.resolve(spec)).href;
    } catch (_) {}
    try {
      var pkgDir = path.join(process.cwd(), 'node_modules', spec);
      var pkg = JSON.parse(require('node:fs').readFileSync(path.join(pkgDir, 'package.json'), 'utf8'));
      var entry = typeof pkg.exports === 'string' ? pkg.exports : (pkg.exports && (pkg.exports.import || pkg.exports.default)) || pkg.main || 'index.js';
      return url.pathToFileURL(path.join(pkgDir, entry)).href;
    } catch (_) {}
    return spec;
  }
  function sinkSource(sink) {
    var source = {};
    source[Symbol.asyncIterator] = function () {
      return {
        next: function () {
          if (sink.queue.length) return Promise.resolve({ value: sink.queue.shift(), done: false });
          if (custom.ended) return Promise.resolve({ value: undefined, done: true });
          return new Promise(function (resolve) {
            sink.waiters.push(function () {
              if (sink.queue.length) resolve({ value: sink.queue.shift(), done: false });
              else resolve({ value: undefined, done: true });
            });
          });
        },
        return: function () { return Promise.resolve({ value: undefined, done: true }); },
      };
    };
    return source;
  }
  async function loadReporter(spec) {
    var builtin = BUILTIN_STREAM_REPORTERS[spec];
    if (builtin) return { fn: builtin };
    var mod;
    try {
      mod = await import(resolveReporterSpecifier(spec));
    } catch (e) {
      return customFail(e);
    }
    var fn = mod && (typeof mod.default === 'function' ? mod.default : typeof mod === 'function' ? mod : null);
    if (!fn && mod && mod.default && typeof mod.default.default === 'function') fn = mod.default.default;
    var transform = !fn && mod && mod.default && typeof mod.default.write === 'function' && typeof mod.default.on === 'function' ? mod.default : null;
    if (!fn && !transform) {
      var bad = new TypeError('The "reporter" argument must be of type function or an instance of Transform. Received an instance of Object');
      bad.code = 'ERR_INVALID_ARG_TYPE';
      return customFail(bad);
    }
    return { fn: fn, transform: transform };
  }
  function startSink(sink, loaded) {
    var source = sinkSource(sink);
    if (loaded.transform) {

      var transform = loaded.transform;
      transform.on('data', function (chunk) { sinkWrite(sink, chunk); });
      sink.done = new Promise(function (resolve) {
        transform.on('end', resolve);
        transform.on('error', function (e) { customFail(e); });
      });
      (async function () {
        for await (var event of source) transform.write(event);
        transform.end();
      })();
      return;
    }
    sink.done = (async function () {
      var output = loaded.fn(source);
      for await (var chunk of output) sinkWrite(sink, chunk);
    })().then(function () {

      if (!custom.ended) customFail(null, true);
    }, function (e) {
      customFail(e);
    });
  }
  Object.defineProperty(globalThis, '__cruft_test_prepare_reporter', {
    value: async function () {
      var list = globalThis.__cruft_test_cli_reporters;
      var dests = globalThis.__cruft_test_cli_reporter_destinations || [];
      var specs;
      if (Array.isArray(list) && list.length > 1) {
        specs = list.map(function (r, i) { return { spec: String(r), destination: dests[i] }; });
        reporterName = 'custom';
      } else {

        if (reporter() !== 'custom' && reporter() !== 'junit') return;
        specs = [{ spec: String(globalThis.__cruft_test_reporter), destination: globalThis.__cruft_test_reporter_destination }];
        reporterName = 'custom';
      }
      custom = { sinks: [], ended: false, files: [] };
      for (var i = 0; i < specs.length; i++) {
        var loaded = await loadReporter(specs[i].spec);
        if (!loaded) return;
        var sink = { queue: [], waiters: [], fileOut: '', destination: specs[i].destination };
        custom.sinks.push(sink);
        startSink(sink, loaded);
      }
    },
    writable: true,
    enumerable: false,
    configurable: true,
  });
  Object.defineProperty(globalThis, '__cruft_test_custom_file_begin', {
    value: function (file) {
      if (!custom) return;
      custom.files.push(file);
      var data = { name: file, nesting: 0, file: file };
      customEvent('test:enqueue', data);
      customEvent('test:dequeue', data);
    },
    writable: true,
    enumerable: false,
    configurable: true,
  });
  function finishRunCustom(total) {
    var success = counts.fail === 0 && counts.cancelled === 0;
    custom.files.forEach(function (file) {
      var top = reportedChildren(root).filter(function (c) { return customFile(c) === file; });
      var failed = top.some(function (c) { var r = c.result; return !(r.passed || r.skipped || (r.todo && !r.error)); });
      customEvent('test:plan', { nesting: 0, count: top.length, file: file });
      customEvent('test:complete', { name: file, nesting: 0, file: file, passed: !failed, details: { duration_ms: total, type: 'test' } });
      customEvent('test:summary', { file: file, success: !failed, counts: summaryCounts(), duration_ms: total });
    });
    ['tests ' + counts.tests, 'suites ' + counts.suites, 'pass ' + counts.pass, 'fail ' + counts.fail,
      'cancelled ' + counts.cancelled, 'skipped ' + counts.skipped, 'todo ' + counts.todo,
      'duration_ms ' + total.toFixed(6)].forEach(function (message) {
      customEvent('test:diagnostic', { nesting: 0, message: message });
    });
    customEvent('test:summary', { success: success, counts: summaryCounts(), duration_ms: total });
    custom.ended = true;
    custom.sinks.forEach(function (sink) {
      while (sink.waiters.length) sink.waiters.shift()();
    });
  }
  function summaryCounts() {
    return {
      tests: counts.tests, suites: counts.suites, passed: counts.pass, failed: counts.fail,
      cancelled: counts.cancelled, skipped: counts.skipped, todo: counts.todo,
      topLevel: reportedChildren(root).length,
    };
  }
  Object.defineProperty(globalThis, '__cruft_test_reporter_finish', {
    value: function () {
      if (!custom) return undefined;
      return Promise.all(custom.sinks.map(function (sink) {
        return Promise.resolve(sink.done).then(function () {
          var dest = sink.destination;
          if (dest && dest !== 'stdout' && dest !== 'stderr') {
            try { require('node:fs').writeFileSync(dest, sink.fileOut); } catch (_) {}
          }
        });
      }));
    },
    writable: true,
    enumerable: false,
    configurable: true,
  });

  var dotFailures = [];
  var dotColumn = 0;
  function emitDotResult(node) {
    if (node === root || isStreamOwned(node)) return;
    var r = node.result;
    var failed = r.todo && !r.skipped ? false : !(r.passed || r.skipped);
    if (r.cancelled) failed = true;
    out(failed ? 'X' : '.');
    if (failed) dotFailures.push(node);
    var columns = Math.max((globalThis.process && process.stdout && process.stdout.columns) || 20, 20);
    if (++dotColumn === columns) {
      out('\n');
      dotColumn = 0;
    }
  }
  function finishRunDot() {
    out('\n');
    if (!dotFailures.length) return;
    out('\nFailed tests:\n\n');
    dotFailures.forEach(function (node) {
      var r = node.result;
      out('✖ ' + node.name + ' ' + fmtDuration(r.duration_ms) + '\n');
      var err = r.error;
      var body;
      if (err && err.stack) body = String(err.stack);
      else if (err) body = String(err.message || err);
      else {
        var failedKids = reportedChildren(node).filter(function (c) {
          var cr = c.result;
          return cr && !cr.passed && !cr.skipped && !cr.todo;
        }).length;
        body = "'" + failedKids + (failedKids === 1 ? ' subtest failed' : ' subtests failed') + "'";
      }
      out(body.split('\n').map(function (l) { return '  ' + l; }).join('\n') + '\n');
    });
  }

  function emitSpecResult(node) {
    var r = node.result;
    var pad = indent(node.depth - 1 < 0 ? 0 : node.depth - 1);
    var expectedFailureDirective = r.expectFailure
      ? ' # EXPECTED FAILURE' + (r.expectFailureLabel ? ' ' + r.expectFailureLabel : '')
      : '';
    var suffix = r.skipped ? ' # SKIP' : r.todo ? ' # TODO' : expectedFailureDirective;
    var symbol = r.skipped ? '﹣' : r.cancelled ? '✖' : r.passed ? '✔' : '✖';
    var replayed = r.passed_on_attempt !== undefined ? ' (passed on attempt ' + r.passed_on_attempt + ')' : '';
    out(pad + symbol + ' ' + node.name + ' ' + fmtDuration(r.duration_ms) + suffix + replayed + '\n');
  }

  function reportedChildren(node) {
    return node.children.filter(function (c) { return !c._omitted; });
  }

  function tapOut(node, text) {
    if (!node || node === root) return out(text);
    (node._tapBuf || (node._tapBuf = [])).push(text);
  }
  function tapFlushInto(parent, text) {
    if (!parent || parent === root) out(text);
    else (parent._tapBuf || (parent._tapBuf = [])).push(text);
  }

  function tapReportOrder(parent) {
    return reportedChildren(parent).slice().sort(function (x, y) {
      var a = x._tapStartSeq === undefined ? Infinity : x._tapStartSeq;
      var b = y._tapStartSeq === undefined ? Infinity : y._tapStartSeq;
      return a - b;
    });
  }
  function tapAdvance(parent) {
    var kids = tapReportOrder(parent);
    var next = parent._tapNext || 0;
    while (next < kids.length && kids[next]._tapDone) {
      var buf = kids[next]._tapBuf;
      if (buf && buf.length) tapFlushInto(parent, buf.join(''));
      kids[next]._tapBuf = null;
      next++;
    }
    parent._tapNext = next;
  }

  function tapDrain(node) {
    node.children.forEach(function (c) {
      tapDrain(c);
      if (c._tapBuf && c._tapBuf.length) tapFlushInto(node, c._tapBuf.join(''));
      c._tapBuf = null;
    });
  }
  function yamlQuote(value) {
    return "'" + String(value).replace(/'/g, "''").replace(/\n/g, ' ') + "'";
  }
  function stackFrames(err) {
    var stack = err && typeof err.stack === 'string' ? err.stack.split('\n') : [];
    var frames = [];
    for (var i = 0; i < stack.length; i++) {
      var m = stack[i].match(/^\s+at (.*)$/);
      if (m) frames.push(m[1]);
    }
    return frames;
  }
  function emitTapResult(node) {
    ensureTapHeader();
    var out = function (text) { tapOut(node, text); };
    var r = node.result;
    var pad = tapIndent(node.depth - 1 < 0 ? 0 : node.depth - 1);

    var num = node.parent ? reportedChildren(node.parent).indexOf(node) + 1 : 1;

    var reported = reportedChildren(node).length;
    if (reported) {
      out(pad + '    1..' + reported + '\n');
    }

    var status = (r.todo && !r.skipped ? !r.error : r.passed || r.skipped) ? 'ok' : 'not ok';
    var expectedFailureDirective = r.expectFailure
      ? ' # EXPECTED FAILURE' + (r.expectFailureLabel ? ' ' + r.expectFailureLabel : '')
      : '';
    var directive = r.skipped
      ? ' # SKIP' + directiveReason(r, node.options)
      : r.todo
        ? ' # TODO' + directiveReason(r, node.options)
        : expectedFailureDirective;
    var rst = rerunInit();
    if (rst && globalThis.process && process.env && process.env.NODE_TEST_CONTEXT === 'child-v8') {
      out(pad + '# ' + TEST_ATTEMPT_MARKER + JSON.stringify({ attempt: rst.attempt, passed_on_attempt: r.passed_on_attempt }) + '\n');
    }
    out(pad + status + ' ' + num + ' - ' + node.name + directive + '\n');
    out(pad + '  ---\n');
    out(pad + '  duration_ms: ' + r.duration_ms.toFixed(6) + '\n');
    out(pad + "  type: '" + (node.isDescribe ? 'suite' : 'test') + "'\n");
    if (r.expectFailure) out(pad + '  expected_failure: true\n');
    if (r.cancelled) out(pad + "  cancelled: true\n");

    var failedKids = reportedChildren(node).filter(function (c) {
      var cr = c.result;
      return cr && !cr.passed && !cr.skipped && !cr.todo;
    }).length;
    if (!r.passed && !r.skipped && !r.todo && !r.cancelled && !r.error && failedKids) {
      if (node.options && node.options.__site) out(pad + '  location: ' + yamlQuote(node.options.__site) + '\n');
      out(pad + "  failureType: 'subtestsFailed'\n");
      out(pad + '  error: ' + yamlQuote(failedKids + (failedKids === 1 ? ' subtest failed' : ' subtests failed')) + '\n');
      out(pad + "  code: 'ERR_TEST_FAILURE'\n");
    }
    if (!r.passed && !r.skipped && !r.todo && !r.cancelled && r.error) {
      var err = r.error;
      var emsg = err && err.message ? String(err.message) : String(err);

      if (node.options && node.options.__site) out(pad + '  location: ' + yamlQuote(node.options.__site) + '\n');
      var failureType = (err && err.failureType) || 'testCodeFailure';
      out(pad + '  failureType: ' + yamlQuote(failureType) + '\n');
      out(pad + '  error: ' + yamlQuote(emsg) + '\n');
      out(pad + '  code: ' + yamlQuote((err && err.code) || 'ERR_TEST_FAILURE') + '\n');
      var frames = stackFrames(err);
      if (frames.length) {
        out(pad + '  stack: |-\n');
        frames.forEach(function (f) { out(pad + '    ' + f + '\n'); });
      }
    }
    out(pad + '  ...\n');

    (node._tapDiagnostics || []).forEach(function (d) { out(pad + '# ' + d + '\n'); });
    node._tapDone = true;
    if (node.parent) tapAdvance(node.parent);
  }

  function ctxFactory(node) {
    return new TestContext(node, onResult, onStart);
  }

  function ctxFactoryForProjection(resultSink, startSink) {
    return function (node) {
      return new TestContext(node, resultSink, startSink);
    };
  }

  function TestContext(node, resultSink, startSink) {
    this._node = node;
    this._resultSink = resultSink || onResult;
    this._startSink = startSink || onStart;
  }
  Object.defineProperty(TestContext.prototype, 'name', {
    get: function () {
      return this._node.name;
    },
  });
  Object.defineProperty(TestContext.prototype, 'filePath', {
    get: function () {
      return snapshotSourceFile(this._node);
    },
  });
  Object.defineProperty(TestContext.prototype, 'fullName', {
    get: function () {
      var names = [];
      var n = this._node;

      if (n && !n.parent) return n.name;
      while (n && n.parent) {
        names.push(n.name);
        n = n.parent;
      }
      return names.reverse().join(' > ');
    },
  });
  Object.defineProperty(TestContext.prototype, 'passed', {
    get: function () {
      return !!(this._node.result && this._node.result.passed);
    },
  });
  Object.defineProperty(TestContext.prototype, 'attempt', {
    get: function () {
      var st = rerunInit();
      return st ? st.attempt : 0;
    },
  });
  function makeTestSignal() {
    var listeners = [];
    return {
      aborted: false,
      addEventListener: function (type, fn) {
        if (type === 'abort' && typeof fn === 'function') listeners.push(fn);
      },
      removeEventListener: function (type, fn) {
        if (type !== 'abort') return;
        listeners = listeners.filter(function (entry) {
          return entry !== fn;
        });
      },
      __cruftAbort: function () {
        if (this.aborted) return;
        this.aborted = true;
        listeners.slice().forEach(function (fn) {
          fn.call(null);
        });
      },
    };
  }
  Object.defineProperty(TestContext.prototype, 'signal', {
    get: function () {
      if (!this._signal) this._signal = makeTestSignal();
      return this._signal;
    },
  });

  Object.defineProperty(TestContext.prototype, 'workerId', {
    get: function () {
      var id = globalThis.process && process.env.NODE_TEST_WORKER_ID;
      return id === undefined ? undefined : Number(id);
    },
  });
  Object.defineProperty(TestContext.prototype, 'tags', {
    get: function () {
      return flattenedTags(this._node);
    },
  });

  Object.defineProperty(TestContext.prototype, 'mock', {
    get: function () {
      if (!this._mock) this._mock = new MockTracker();
      return this._mock;
    },
  });

  var ASSERT_METHODS = [
    'ok', 'equal', 'notEqual', 'strictEqual', 'notStrictEqual', 'deepEqual',
    'notDeepEqual', 'deepStrictEqual', 'notDeepStrictEqual', 'throws',
    'doesNotThrow', 'rejects', 'doesNotReject', 'match', 'doesNotMatch',
    'ifError', 'fail', 'partialDeepStrictEqual',
  ];
  var customAssertions = {};

  function invalidArgType(name, expected, value) {
    var list = Array.isArray(expected) ? expected : String(expected).split(' or ');
    return globalThis.__cruft_node_invalid_arg_type(name, list, value);
  }

  var testAssertions = {
    register: function (name, fn) {
      if (typeof name !== 'string') throw invalidArgType('name', 'string', name);
      if (typeof fn !== 'function') throw invalidArgType('fn', 'function', fn);
      customAssertions[name] = fn;
    },
  };

  function sourceCallFromAssertionStack(error, marker) {
    var stack = String(error && error.stack || '');
    var frames = stack.split('\n');
    var file = null;
    var lineNumber = 0;
    for (var i = 1; i < frames.length; i++) {
      var match = /\bat (?:.* \()?(.+):(\d+):(\d+)\)?$/.exec(frames[i]);
      if (match && match[1].indexOf('cruft:internal/test_runner.js') === -1) {
        file = match[1];
        lineNumber = Number(match[2]);
        break;
      }
    }
    if (!file || !lineNumber) return null;
    try {
      var fs = require('node:fs');
      var lines = String(fs.readFileSync(file, 'utf8')).split('\n');

      var line = '';
      for (var offset = 0; offset <= 2 && !line; offset++) {
        var candidates = offset === 0 ? [lineNumber - 1] : [lineNumber - 1 - offset, lineNumber - 1 + offset];
        for (var c = 0; c < candidates.length; c++) {
          var candidate = lines[candidates[c]] || '';
          if (candidate.indexOf(marker) !== -1) {
            line = candidate;
            break;
          }
        }
      }
      var start = line.indexOf(marker);
      if (start === -1) return null;
      var depth = 0;
      var quote = '';
      var escaped = false;
      for (var j = start + marker.length - 1; j < line.length; j++) {
        var ch = line[j];
        if (quote) {
          if (escaped) escaped = false;
          else if (ch === '\\') escaped = true;
          else if (ch === quote) quote = '';
          continue;
        }
        if (ch === '"' || ch === "'" || ch === '`') {
          quote = ch;
        } else if (ch === '(') {
          depth++;
        } else if (ch === ')' && --depth === 0) {
          return line.slice(start, j + 1).trim();
        }
      }
    } catch (_) {

    }
    return null;
  }

  function enrichContextAssertionFailure(name, error) {
    if (name !== 'ok' || !error || error.name !== 'AssertionError') return;
    if (String(error.message) !== 'assertion failed') return;
    var call = sourceCallFromAssertionStack(error, 't.assert.ok(');
    if (!call) return;
    var message = 'The expression evaluated to a falsy value:\n\n  ' + call + '\n';
    error.message = message;
    if (typeof error.stack === 'string') {
      var newline = error.stack.indexOf('\n');
      error.stack = 'AssertionError: ' + message + (newline === -1 ? '' : error.stack.slice(newline));
    }
  }

  function makeContextAssert(ctx) {
    var nodeAssert = null;
    try {
      nodeAssert = require('node:assert');
    } catch (e) {
      nodeAssert = globalThis.assert || null;
    }
    var out = {};
    function installAssertMethod(name) {
      out[name] = function () {
        ctx._planCount = (ctx._planCount || 0) + 1;
        if (Object.prototype.hasOwnProperty.call(customAssertions, name)) {
          return customAssertions[name].apply(ctx, arguments);
        }
        if (nodeAssert && typeof nodeAssert[name] === 'function') {
          try {
            return nodeAssert[name].apply(nodeAssert, arguments);
          } catch (error) {
            enrichContextAssertionFailure(name, error);
            throw error;
          }
        }
        throw new Error('t.assert.' + name + ' is unavailable');
      };
    }
    ASSERT_METHODS.forEach(installAssertMethod);
    Object.keys(customAssertions).forEach(function (name) {
      if (!Object.prototype.hasOwnProperty.call(out, name)) installAssertMethod(name);
    });
    out.snapshot = function (value, options) {
      ctx._planCount = (ctx._planCount || 0) + 1;
      if (Object.prototype.hasOwnProperty.call(customAssertions, 'snapshot')) {
        return customAssertions.snapshot.apply(ctx, arguments);
      }
      return assertSnapshot(ctx, value, options);
    };
    out.fileSnapshot = function (value, path, options) {
      ctx._planCount = (ctx._planCount || 0) + 1;
      if (Object.prototype.hasOwnProperty.call(customAssertions, 'fileSnapshot')) {
        return customAssertions.fileSnapshot.apply(ctx, arguments);
      }
      return assertFileSnapshot(ctx, value, path, options);
    };

    function mockCalls(fn) {
      if (typeof fn !== 'function' || !fn.mock || !Array.isArray(fn.mock.calls)) {
        throw invalidArgType('fn', 'function', fn);
      }
      return fn.mock.calls;
    }
    function matcherFailure(message, actual, expected) {
      var error = new Error(message);
      error.name = 'AssertionError';
      error.code = 'ERR_ASSERTION';
      error.actual = actual;
      error.expected = expected;
      return error;
    }
    function argumentsMatch(actual, expected, message) {
      try {
        nodeAssert.deepStrictEqual(actual, expected);
      } catch (error) {
        error.message = message + '\n' + error.message;
        throw error;
      }
    }
    out.called = function (fn) {
      ctx._planCount = (ctx._planCount || 0) + 1;
      var calls = mockCalls(fn);
      if (calls.length === 0) {
        throw matcherFailure('Expected mock function to have been called', [], undefined);
      }
    };
    out.callCount = function (fn, expected) {
      ctx._planCount = (ctx._planCount || 0) + 1;
      var calls = mockCalls(fn);
      if (typeof expected !== 'number' || !Number.isInteger(expected) || expected < 0) {
        throw outOfRange('count', expected);
      }
      if (calls.length !== expected) {
        throw matcherFailure(
          'Expected mock function to have been called ' + expected +
            ' times, but it was called ' + calls.length + ' times',
          calls.length,
          expected
        );
      }
    };
    out.nthCalledWith = function (fn, nth) {
      ctx._planCount = (ctx._planCount || 0) + 1;
      var calls = mockCalls(fn);
      if (typeof nth !== 'number' || !Number.isInteger(nth) || nth < 1) {
        throw outOfRange('nth', nth);
      }
      var expected = Array.prototype.slice.call(arguments, 2);
      if (calls.length < nth) {
        throw matcherFailure(
          'Expected call ' + nth + ' of mock function to have been called at least ' + nth + ' times',
          calls.length,
          nth
        );
      }
      argumentsMatch(calls[nth - 1].arguments, expected,
        'Expected call ' + nth + ' of mock function to have been called with:');
    };
    out.lastCalledWith = function (fn) {
      ctx._planCount = (ctx._planCount || 0) + 1;
      var calls = mockCalls(fn);
      var expected = Array.prototype.slice.call(arguments, 1);
      if (calls.length === 0) {
        throw matcherFailure('Expected mock function to have been called', [], expected);
      }
      argumentsMatch(calls[calls.length - 1].arguments, expected,
        'Expected last call of mock function to have been called with:');
    };
    return out;
  }
  Object.defineProperty(TestContext.prototype, 'assert', {
    get: function () {
      if (!this._assert) this._assert = makeContextAssert(this);
      return this._assert;
    },
  });

  TestContext.prototype.plan = function (count, options) {
    if (typeof count !== 'number') {
      throw invalidArgType('count', 'number', count);
    }
    if (options !== undefined &&
        (options === null || typeof options !== 'object')) {
      throw invalidArgType('options', 'object', options);
    }
    if (options && options.wait !== undefined &&
        typeof options.wait !== 'boolean' && typeof options.wait !== 'number') {
      var waitError = new TypeError(
        'The "options.wait" property must be one of type boolean or number. ' +
        'Received type ' + typeof options.wait
      );
      waitError.code = 'ERR_INVALID_ARG_TYPE';
      throw waitError;
    }
    this._planExpected = count;
  };
  TestContext.prototype.test = function (name, options, fn) {
    var a = normalizeArgs(name, options, fn);
    validateTestOptions(a.options);
    a.options.__loc = captureLocation();
    a.options.__site = captureCallSite();

    this._planCount = (this._planCount || 0) + 1;
    var child = new TestNode(a.name, a.options, a.fn, this._node);
    rerunAssign(child);
    this._node.children.push(child);

    announceSubtestParent(this._node);
    var parent = this._node;
    var ctxFactory = ctxFactoryForProjection(this._resultSink, this._startSink);

    if (parent._childRandom) {
      return child.donePromise().then(function () { return undefined; });
    }

    var p = runNode(child, ctxFactory, this._resultSink, this._startSink);
    return p.then(function () {
      return undefined;
    });
  };
  TestContext.prototype.diagnostic = function (msg) {
    if (reporter() === 'tap') {
      (this._node._tapDiagnostics || (this._node._tapDiagnostics = [])).push(String(msg));
      return;
    }
    if (reporter() === 'custom') {
      customEvent('test:diagnostic', { nesting: this._node.depth, message: String(msg), file: customFile(this._node) });
      return;
    }
    if (reporter() === 'dot') return;
    out(indent(this._node.depth) + 'ℹ ' + msg + '\n');
  };

  var TEST_LOG_MARKER = '__cruft_test_log__ ';
  TestContext.prototype.log = function () {
    var util = require('node:util');
    var message = util.format.apply(util, arguments);
    var node = this._node;
    var env = globalThis.process && process.env;
    if (reporter() === 'tap') {
      ensureTapHeader();
      var marker = env && env.NODE_TEST_CONTEXT === 'child-v8' ? TEST_LOG_MARKER + JSON.stringify(message) : message;
      tapOut(node, tapIndent(Math.max(0, node.depth - 1)) + '# ' + marker + '\n');
    } else if (reporter() !== 'junit' && reporter() !== 'dot') {
      out(indent(Math.max(0, node.depth - 1)) + 'ℹ ' + message + '\n');
    }
  };
  TestContext.prototype.skip = function (msg) {
    this._node.result.skipped = true;
    this._node.options.skip = true;
    if (msg) this._node.result.skipMessage = msg;
  };
  TestContext.prototype.todo = function (msg) {
    this._node.options.todo = true;
    if (msg) this._node.result.todoMessage = msg;
  };
  TestContext.prototype.runOnly = function () {};
  TestContext.prototype.before = function (fn) {
    this._node.hooks.before.push(makeHookEntry(fn, this._node));
  };
  TestContext.prototype.after = function (fn) {
    this._node.hooks.after.push(makeHookEntry(fn, this._node));
  };
  TestContext.prototype.beforeEach = function (fn) {
    this._node.hooks.beforeEach.push(makeHookEntry(fn, this._node));
  };
  TestContext.prototype.afterEach = function (fn) {
    this._node.hooks.afterEach.push(makeHookEntry(fn, this._node));
  };
  TestContext.prototype.waitFor = function (value) {
    try {
      if (typeof value === 'function') value = value();
    } catch (e) {
      return Promise.reject(e);
    }
    return Promise.resolve(value);
  };

  var snapshotCache = {};
  function defaultResolveSnapshotPath(testFile) {
    return String(testFile) + '.snapshot';
  }
  var snapshotResolvePath = defaultResolveSnapshotPath;
  function defaultSnapshotSerializer(value) {
    return JSON.stringify(value, null, 2);
  }
  var defaultSerializers = [defaultSnapshotSerializer];
  var snapshotDefaultSerializers = defaultSerializers.slice();
  function snapshotSourceFile(node) {
    var loc = node && node.result && node.result.location;
    if (!loc) return null;
    loc = String(loc);
    var m = loc.match(/^(.*):\d+:\d+$/);
    var file = m ? m[1] : loc;
    if (file.indexOf('file://') === 0) file = file.slice('file://'.length);
    return file;
  }
  function snapshotError(message, code) {
    var e = new Error(message);
    if (code) e.code = code;
    return e;
  }
  function snapshotInvalidArg(name, expected, value, isProperty) {
    var actual = value === null ? 'null' : typeof value;
    var e = new TypeError(
      'The "' + name + '" ' + (isProperty ? 'property' : 'argument') + ' must be of type ' + expected +
        '. Received ' + actual
    );
    e.code = 'ERR_INVALID_ARG_TYPE';
    return e;
  }
  function snapshotInvalidArray(name) {
    var e = new TypeError('The "' + name + '" property must be an instance of Array');
    e.code = 'ERR_INVALID_ARG_TYPE';
    return e;
  }
  function validateSnapshotOptions(options) {
    if (options === undefined) return null;
    if (options === null || typeof options !== 'object' || Array.isArray(options)) {
      throw snapshotInvalidArg('options', 'object', options);
    }
    if (options.serializers !== undefined) {
      if (!Array.isArray(options.serializers)) throw snapshotInvalidArray('options.serializers');
      for (var i = 0; i < options.serializers.length; i++) {
        if (typeof options.serializers[i] !== 'function') {
          throw snapshotInvalidArg('options.serializers[' + i + ']', 'function', options.serializers[i], true);
        }
      }
    }
    return options;
  }
  function snapshotSerialize(value) {
    var s = JSON.stringify(value, null, 2);
    if (s === undefined) s = String(value);
    return s;
  }
  function snapshotApplySerializers(value, serializers) {
    if (serializers && serializers.length) {
      var current = value;
      for (var i = 0; i < serializers.length; i++) {
        if (typeof serializers[i] !== 'function') {
          throw snapshotError('Snapshot serializer must be a function', 'ERR_INVALID_ARG_TYPE');
        }
        current = serializers[i](current);
      }
      return String(current);
    }
    return null;
  }
  function snapshotSerializeWithOptions(value, options) {
    options = validateSnapshotOptions(options);
    var serializers = options && options.serializers;
    var serialized = snapshotApplySerializers(value, serializers);
    if (serialized !== null) return serialized;
    serialized = snapshotApplySerializers(value, snapshotDefaultSerializers);
    if (serialized !== null) return serialized;
    return snapshotSerialize(value);
  }
  function snapshotEscapeKey(key) {
    return String(key).replace(/\\/g, '\\\\').replace(/`/g, '\\`').replace(/\$\{/g, '\\${');
  }
  function snapshotEscapeBody(body) {
    return String(body).replace(/\\/g, '\\\\').replace(/`/g, '\\`').replace(/\$\{/g, '\\${');
  }
  function readSnapshotFile(filename) {
    var fs = require('node:fs');
    var src = fs.readFileSync(filename, 'utf8');
    if (src.indexOf('exports[`') === -1) {
      throw snapshotError('Malformed snapshot file', 'ERR_INVALID_STATE');
    }
    var entries = {};
    try {
      Function('exports', src)(entries);
    } catch (e) {
      var malformed = snapshotError('Malformed snapshot file', 'ERR_INVALID_STATE');
      malformed.cause = e;
      throw malformed;
    }
    var order = Object.keys(entries);
    return { entries: entries, order: order };
  }
  function loadSnapshotState(filename, update) {
    var state = snapshotCache[filename];
    if (state) return state;
    if (update) {
      state = { entries: {}, order: [] };
    } else {
      state = readSnapshotFile(filename);
    }
    snapshotCache[filename] = state;
    return state;
  }
  function writeSnapshotFile(filename, state) {
    var fs = require('node:fs');
    var body = '';
    state.order.forEach(function (key) {
      body += 'exports[`' + snapshotEscapeKey(key) + '`] = `\n';
      body += snapshotEscapeBody(state.entries[key]) + '\n';
      body += '`;\n\n';
    });
    fs.writeFileSync(filename, body);
  }
  function assertSnapshot(ctx, value, options) {

    validateSnapshotOptions(options);
    var file = snapshotSourceFile(ctx._node);
    if (!file) throw snapshotError('Cannot determine snapshot file', 'ERR_INVALID_STATE');
    var filename = String(snapshotResolvePath(file));
    var update = !!globalThis.__cruft_test_update_snapshots;
    var state;
    try {
      state = loadSnapshotState(filename, update);
    } catch (e) {
      var missing = snapshotError(
        "Cannot read snapshot file '" + filename + "'. Missing snapshots can be generated by rerunning the command with the --test-update-snapshots flag.",
        'ERR_INVALID_STATE'
      );
      missing.cause = e;
      missing.filename = filename;
      throw missing;
    }
    var index = (ctx._snapshotCount || 0) + 1;
    ctx._snapshotCount = index;
    var key = escapeSnapshotName(ctx._node.name + ' ' + index);
    var actual = snapshotSerializeWithOptions(value, options);
    var comparableActual = '\n' + actual + '\n';
    if (update) {
      if (!Object.prototype.hasOwnProperty.call(state.entries, key)) state.order.push(key);
      state.entries[key] = actual;
      writeSnapshotFile(filename, state);
      return;
    }
    if (!Object.prototype.hasOwnProperty.call(state.entries, key)) {
      throw snapshotError("Snapshot '" + key + "' is missing", 'ERR_INVALID_STATE');
    }
    if (state.entries[key] !== comparableActual) {
      var err = snapshotError("Snapshot '" + key + "' does not match", 'ERR_ASSERTION');
      err.actual = comparableActual;
      err.expected = state.entries[key];
      err.operator = 'snapshot';
      throw err;
    }
  }
  function assertFileSnapshot(ctx, value, path, options) {
    if (typeof path !== 'string') {
      throw snapshotInvalidArg('path', 'string', path);
    }
    var filename = String(path);
    var update = !!globalThis.__cruft_test_update_snapshots;
    var actual = snapshotSerializeWithOptions(value, options);
    var fs = require('node:fs');
    if (update) {
      try {
        var pathMod = require('node:path');
        fs.mkdirSync(pathMod.dirname(filename), { recursive: true });
      } catch (e) {
        void e;
      }
      fs.writeFileSync(filename, actual);
      return;
    }
    var expected;
    try {
      expected = fs.readFileSync(filename, 'utf8');
    } catch (e) {
      var missing = snapshotError(
        "Cannot read snapshot file '" + filename + "'. Missing snapshots can be generated by rerunning the command with the --test-update-snapshots flag.",
        'ERR_INVALID_STATE'
      );
      missing.cause = e;
      missing.filename = filename;
      throw missing;
    }
    if (expected !== actual) {
      var err = snapshotError("Snapshot file '" + filename + "' does not match", 'ERR_ASSERTION');
      err.actual = actual;
      err.expected = expected;
      err.operator = 'fileSnapshot';
      throw err;
    }
  }

  var snapshot = {
    setResolveSnapshotPath: function (fn) {
      if (typeof fn !== 'function') {
        throw snapshotError('Snapshot path resolver must be a function', 'ERR_INVALID_ARG_TYPE');
      }
      snapshotResolvePath = fn;
    },
    setDefaultSnapshotSerializers: function (serializers) {
      if (!Array.isArray(serializers)) {
        throw snapshotInvalidArray('serializers');
      }
      var next = [];
      for (var i = 0; i < serializers.length; i++) {
        if (typeof serializers[i] !== 'function') {
          throw snapshotInvalidArg('serializers[' + i + ']', 'function', serializers[i], true);
        }
        next.push(serializers[i]);
      }
      snapshotDefaultSerializers = next;
    },
  };
  function escapeSnapshotName(name) {
    return String(name)
      .replace(/\\/g, '\\\\')
      .replace(/`/g, '\\`')
      .replace(/\$\{/g, '\\${')
      .replace(/\r/g, '\\r')
      .replace(/\n/g, '\\n');
  }
  function SnapshotFile(snapshotFile) {
    this.snapshotFile = snapshotFile;
    this.snapshots = {};
    this._counts = {};
    this._dirty = false;
  }
  SnapshotFile.prototype.nextId = function (name) {
    name = String(name);
    var next = (this._counts[name] || 0) + 1;
    this._counts[name] = next;
    return name + ' ' + next;
  };
  SnapshotFile.prototype.readFile = function () {
    if (this._manager && this._manager.update) return;
    try {
      var state = readSnapshotFile(this.snapshotFile);
      this.snapshots = {};
      for (var i = 0; i < state.order.length; i++) {
        var key = state.order[i];
        this.snapshots[key] = state.entries[key];
      }
    } catch (e) {
      var err = snapshotError(
        "Cannot read snapshot file '" + this.snapshotFile + "'. Missing snapshots can be generated by rerunning the command with the --test-update-snapshots flag.",
        'ERR_INVALID_STATE'
      );
      err.filename = this.snapshotFile;
      err.cause = e;
      throw err;
    }
  };
  SnapshotFile.prototype.getSnapshot = function (name) {
    name = String(name);
    if (!Object.prototype.hasOwnProperty.call(this.snapshots, name)) {
      var err = snapshotError("Snapshot '" + name + "' not found", 'ERR_INVALID_STATE');
      err.snapshot = name;
      err.filename = this.snapshotFile;
      throw err;
    }
    return this.snapshots[name];
  };
  SnapshotFile.prototype.setSnapshot = function (name, value) {
    this.snapshots[escapeSnapshotName(name)] = value;
    this._dirty = true;
  };
  SnapshotFile.prototype.writeFile = function () {
    var fs = require('node:fs');
    var path = require('node:path');
    try {
      var body = '';
      var keys = Object.keys(this.snapshots);
      keys.forEach(function (key) {
        body += 'exports[`' + key + '`] = `\n';
        body += String(this.snapshots[key]);
        body += '\n`;\n';
      }, this);
      fs.mkdirSync(path.dirname(this.snapshotFile), { recursive: true });
      fs.writeFileSync(this.snapshotFile, body);
    } catch (e) {
      var err = snapshotError("Cannot write snapshot file '" + this.snapshotFile + "'", 'ERR_INVALID_STATE');
      err.filename = this.snapshotFile;
      err.cause = e;
      throw err;
    }
  };
  function SnapshotManager(update) {
    this.update = !!update;
    this._files = {};
  }
  SnapshotManager.prototype.resolveSnapshotFile = function (testFile) {
    var filename = snapshotResolvePath(testFile);
    if (typeof filename !== 'string' || !filename) {
      var err = snapshotError('Invalid snapshot filename', 'ERR_INVALID_STATE');
      err.filename = filename;
      throw err;
    }
    var file = this._files[filename];
    if (!file) {
      file = new SnapshotFile(filename);
      file._manager = this;
      this._files[filename] = file;
    }
    return file;
  };
  SnapshotManager.prototype.serialize = function (value, serializers) {
    if (serializers === undefined) serializers = snapshotDefaultSerializers;
    try {
      var current = value;
      for (var i = 0; i < serializers.length; i++) current = serializers[i](current);
      if (typeof current !== 'string') current = String(current);
      return '\n' + snapshotEscapeBody(current) + '\n';
    } catch (e) {
      var err = snapshotError('The provided serializers did not generate a string', 'ERR_INVALID_STATE');
      err.input = value;
      err.cause = e;
      throw err;
    }
  };
  SnapshotManager.prototype.createAssert = function () {
    var manager = this;
    return function (value, options) {
      var filename = this && this.filePath;
      if (typeof filename !== 'string' || !filename) {
        var err = snapshotError('Invalid snapshot filename', 'ERR_INVALID_STATE');
        err.filename = filename;
        throw err;
      }
      var file = manager.resolveSnapshotFile(filename);
      var id = file.nextId(this.name || 'snapshot');
      var serialized = manager.serialize(value, options && options.serializers);
      if (manager.update) {
        file.setSnapshot(id, serialized);
        return;
      }
      var expected = file.getSnapshot(id);
      if (expected !== serialized) {
        var mismatch = snapshotError("Snapshot '" + id + "' does not match", 'ERR_ASSERTION');
        mismatch.actual = serialized;
        mismatch.expected = expected;
        mismatch.operator = 'snapshot';
        throw mismatch;
      }
    };
  };
  SnapshotManager.prototype.writeSnapshotFiles = function () {
    if (!this.update) return;
    var keys = Object.keys(this._files);
    for (var i = 0; i < keys.length; i++) this._files[keys[i]].writeFile();
  };
  var internalSnapshot = {
    SnapshotManager: SnapshotManager,
    defaultResolveSnapshotPath: defaultResolveSnapshotPath,
    defaultSerializers: defaultSerializers,
  };

  function runAll() {

    if (root._streamClaimed) return Promise.resolve(counts.fail);
    prepareCliFilters();
    runStart = now();
    if (namePattern === null && globalThis.__cruft_test_name_pattern) {
      try {
        namePattern = parseTestPattern(String(globalThis.__cruft_test_name_pattern));
      } catch (e) {
        namePattern = null;
      }
    }
    if (globalThis.__cruft_test_randomize && reporter() === 'tap') {
      ensureTapHeader();
      out('# Randomized test order seed: ' + (Number(globalThis.__cruft_test_random_seed) >>> 0) + '\n');
    }
    return runNode(root, ctxFactory, onResult, onStart).then(
      function () {
        finishRun();

        if (globalThis.__cruft_test_force_exit === true && globalThis.process && !cliGlobalSetup.active) {
          process.exit(process.exitCode === undefined ? 0 : process.exitCode);
        }
        return counts.fail;
      },
      function (e) {
        out('✖ test harness error: ' + (e && e.stack ? e.stack : e) + '\n');
        finishRun();
        return counts.fail || 1;
      }
    );
  }

  function scheduleDrain() {
    if (scheduled) return;
    scheduled = true;

    if (globalThis.__cruft_test_cli_mode) return;

    if (globalThis.queueMicrotask)
      queueMicrotask(function () {

        Promise.resolve().then(runAll);
      });
    else setTimeout(runAll, 0);
  }

  function finishRun() {
    rerunWrite();
    var total = now() - runStart;

    if (root._streamClaimed || (root.children.length > 0 && root.children.every(function (c) { return c._streamOwned; }))) return;
    if (reporter() === 'custom') {
      if (custom) finishRunCustom(total);
      if ((counts.fail > 0 || counts.cancelled > 0) && globalThis.process) process.exitCode = 1;
      return;
    }
    if (reporter() === 'dot') {
      finishRunDot();
      flushReporterDestination();
      if ((counts.fail > 0 || counts.cancelled > 0) && globalThis.process) process.exitCode = 1;
      return;
    }
    if (reporter() === 'junit') {
      finishRunJunit(total);
      flushReporterDestination();
      if ((counts.fail > 0 || counts.cancelled > 0) && globalThis.process) process.exitCode = 1;
      return;
    }
    if (reporter() === 'tap') {
      finishRunTap(total);
      flushReporterDestination();
      if ((counts.fail > 0 || counts.cancelled > 0) && globalThis.process) process.exitCode = 1;
      return;
    }
    out('ℹ tests ' + counts.tests + '\n');
    out('ℹ suites ' + counts.suites + '\n');
    out('ℹ pass ' + counts.pass + '\n');
    out('ℹ fail ' + counts.fail + '\n');
    out('ℹ cancelled ' + counts.cancelled + '\n');
    out('ℹ skipped ' + counts.skipped + '\n');
    out('ℹ todo ' + counts.todo + '\n');
    out('ℹ duration_ms ' + total.toFixed(6) + '\n');

    if (failures.length) {
      out('\n✖ failing tests:\n');
      failures.forEach(function (node) {
        var r = node.result;
        out('\n');
        if (r.location) out('test at ' + r.location + '\n');
        out('✖ ' + node.name + ' ' + fmtDuration(r.duration_ms) + '\n');
        var err = r.error;
        var msg = err && err.stack ? String(err.stack) : String(err && err.message ? err.message : err);
        out(
          msg
            .split('\n')
            .map(function (l) {
              return '  ' + l;
            })
            .join('\n') + '\n'
        );
      });
    }

    if ((counts.fail > 0 || counts.cancelled > 0) && globalThis.process) {
      process.exitCode = 1;
    }
    flushReporterDestination();
  }

  function MockTimers() {
    this._enabled = false;
    this._now = 0;
    this._seq = 0;
    this._queue = [];
    this._orig = {};
  }
  MockTimers.prototype.enable = function (options) {
    if (this._enabled) throw invalidState('Mock timers are already enabled');
    var apis = (options && options.apis) || ['setTimeout', 'setInterval', 'setImmediate', 'Date'];
    for (var ai = 0; ai < apis.length; ai++) {
      if (typeof apis[ai] !== 'string') throw invalidArgType('options.apis[' + ai + ']', 'string', apis[ai]);
      if (
        apis[ai] !== 'setTimeout' &&
        apis[ai] !== 'setInterval' &&
        apis[ai] !== 'setImmediate' &&
        apis[ai] !== 'Date' &&
        apis[ai] !== 'scheduler.wait' &&
        apis[ai] !== 'AbortSignal.timeout'
      ) {
        throw invalidArgValue('apis', apis[ai]);
      }
    }
    var initialNow =
      options && options.now !== undefined
        ? options.now instanceof Date
          ? options.now.getTime()
          : Number(options.now)
        : 0;
    if (options && options.now !== undefined) {
      if (typeof options.now !== 'number' && !(options.now instanceof Date)) {
        throw invalidArgType('now', 'number', options.now);
      }
      if (!isFinite(initialNow) || initialNow < 0) throw invalidArgValue('now', options.now);
    }
    this._now = initialNow;
    this._enabled = true;
    var self = this;
    var g = globalThis;
    function normalizeMockDelay(delay) {
      var n = Number(delay || 0);
      if (!isFinite(n) || n < 0 || n > 2147483647) return 1;
      return n;
    }
    function timerHandle(id) {
      return {
        __mockTimerId: id,
        close: function () {
          cancel(id);
          return this;
        },
        ref: function () { return this; },
        unref: function () { return this; },
        hasRef: function () { return true; },
        [Symbol.dispose]: function () {
          cancel(id);
        },
      };
    }
    function schedule(cb, delay, args, interval, kind) {
      var id = ++self._seq;
      var d = kind === 'immediate' ? 0 : normalizeMockDelay(delay);
      self._queue.push({ id: id, due: self._now + d, cb: cb, args: args, interval: interval, kind: kind || 'timeout' });
      return timerHandle(id);
    }
    function cancel(id) {
      if (id && typeof id === 'object' && typeof id.close === 'function' && id.__mockTimerId !== undefined) {
        id = id.__mockTimerId;
      }
      self._queue = self._queue.filter(function (t) {
        return t.id !== id;
      });
    }
    function makeSet(kind, interval) {
      return function (cb, delay) {
        return schedule(cb, delay, Array.prototype.slice.call(arguments, 2), interval ? normalizeMockDelay(delay) || 1 : 0, kind);
      };
    }
    function abortError() {
      var e = new Error('The operation was aborted');
      e.name = 'AbortError';
      e.code = 'ABORT_ERR';
      return e;
    }
    function validateSignal(signal) {
      if (
        signal !== undefined &&
        (!signal ||
          (typeof signal !== 'object' && typeof signal !== 'function') ||
          typeof signal.aborted !== 'boolean' ||
          typeof signal.addEventListener !== 'function')
      ) {
        throw invalidArgType('options.signal', 'AbortSignal', signal);
      }
    }
    function mockPromiseTimeout(delay, value, options) {
      var signal = options && options.signal;
      try {
        validateSignal(signal);
      } catch (e) {
        return Promise.reject(e);
      }
      return new Promise(function (resolve, reject) {
        var done = false;
        var handle;
        function cleanup() {
          if (signal && signal.removeEventListener) signal.removeEventListener('abort', onAbort);
        }
        function onAbort() {
          if (done) return;
          done = true;
          cancel(handle);
          cleanup();
          reject(abortError());
        }
        if (signal) {
          if (signal.aborted) {
            reject(abortError());
            return;
          }
          signal.addEventListener('abort', onAbort);
        }
        handle = schedule(function () {
          if (done) return;
          done = true;
          cleanup();
          resolve(value);
        }, delay || 0, [], 0, 'timeout');
      });
    }
    function mockPromiseImmediate(value, options) {
      var signal = options && options.signal;
      try {
        validateSignal(signal);
      } catch (e) {
        return Promise.reject(e);
      }
      return new Promise(function (resolve, reject) {
        var done = false;
        var handle;
        function cleanup() {
          if (signal && signal.removeEventListener) signal.removeEventListener('abort', onAbort);
        }
        function onAbort() {
          if (done) return;
          done = true;
          cancel(handle);
          cleanup();
          reject(abortError());
        }
        if (signal) {
          if (signal.aborted) {
            reject(abortError());
            return;
          }
          signal.addEventListener('abort', onAbort);
        }
        handle = schedule(function () {
          if (done) return;
          done = true;
          cleanup();
          resolve(value);
        }, 0, [], 0, 'immediate');
      });
    }
    function mockPromiseInterval(delay, value, options) {
      var signal = options && options.signal;
      try {
        validateSignal(signal);
      } catch (e) {
        return {
          next: function () { return Promise.reject(e); },
          return: function () { return Promise.resolve({ done: true, value: undefined }); },
          [Symbol.asyncIterator]: function () { return this; },
        };
      }
      var waiters = [];
      var values = [];
      var done = false;
      var handle;
      function cleanup() {
        if (signal && signal.removeEventListener) signal.removeEventListener('abort', onAbort);
      }
      function settleNext(result) {
        var waiter = waiters.shift();
        if (waiter) waiter.resolve(result);
        else values.push(result);
      }
      function rejectNext(err) {
        var waiter = waiters.shift();
        if (waiter) waiter.reject(err);
        else values.push({ error: err });
      }
      function onAbort() {
        if (done) return;
        done = true;
        cancel(handle);
        cleanup();
        rejectNext(abortError());
      }
      if (signal) {
        if (signal.aborted) done = true;
        else signal.addEventListener('abort', onAbort);
      }
      if (!done) {
        handle = schedule(function () {
          settleNext({ done: false, value: value });
        }, delay || 0, [], normalizeMockDelay(delay) || 1, 'interval');
      }
      return {
        next: function () {
          if (signal && signal.aborted && done) return Promise.reject(abortError());
          if (values.length) {
            var result = values.shift();
            if (result && result.error) return Promise.reject(result.error);
            return Promise.resolve(result);
          }
          if (done) return Promise.reject(abortError());
          return new Promise(function (resolve, reject) {
            waiters.push({ resolve: resolve, reject: reject });
          });
        },
        return: function () {
          done = true;
          cancel(handle);
          cleanup();
          return Promise.resolve({ done: true, value: undefined });
        },
        [Symbol.asyncIterator]: function () { return this; },
      };
    }
    if (apis.indexOf('setTimeout') !== -1) {
      this._orig.setTimeout = g.setTimeout;
      this._orig.clearTimeout = g.clearTimeout;
      g.setTimeout = makeSet('timeout', false);
      g.clearTimeout = function (id) {
        cancel(id);
      };
      if (g.timers) {
        this._orig.timersSetTimeout = g.timers.setTimeout;
        this._orig.timersClearTimeout = g.timers.clearTimeout;
        g.timers.setTimeout = g.setTimeout;
        g.timers.clearTimeout = g.clearTimeout;
      }
      if (g.timers_promises) {
        this._orig.timersPromisesSetTimeout = g.timers_promises.setTimeout;
        g.timers_promises.setTimeout = mockPromiseTimeout;
      }
    }
    if (apis.indexOf('setInterval') !== -1) {
      this._orig.setInterval = g.setInterval;
      this._orig.clearInterval = g.clearInterval;
      g.setInterval = makeSet('interval', true);
      g.clearInterval = function (id) {
        cancel(id);
      };
      if (g.timers) {
        this._orig.timersSetInterval = g.timers.setInterval;
        this._orig.timersClearInterval = g.timers.clearInterval;
        g.timers.setInterval = g.setInterval;
        g.timers.clearInterval = g.clearInterval;
      }
      if (g.timers_promises) {
        this._orig.timersPromisesSetInterval = g.timers_promises.setInterval;
        g.timers_promises.setInterval = mockPromiseInterval;
      }
    }
    if (apis.indexOf('setImmediate') !== -1) {
      this._orig.setImmediate = g.setImmediate;
      this._orig.clearImmediate = g.clearImmediate;
      g.setImmediate = function (cb) {
        return schedule(cb, 0, Array.prototype.slice.call(arguments, 1), 0, 'immediate');
      };
      g.clearImmediate = function (id) {
        cancel(id);
      };
      if (g.timers) {
        this._orig.timersSetImmediate = g.timers.setImmediate;
        this._orig.timersClearImmediate = g.timers.clearImmediate;
        g.timers.setImmediate = g.setImmediate;
        g.timers.clearImmediate = g.clearImmediate;
      }
      if (g.timers_promises) {
        this._orig.timersPromisesSetImmediate = g.timers_promises.setImmediate;
        g.timers_promises.setImmediate = mockPromiseImmediate;
      }
    }
    if (apis.indexOf('Date') !== -1) {
      var OriginalDate = g.Date;
      if (OriginalDate && OriginalDate.isMock) throw invalidState('Date is already mocked');
      this._orig.Date = OriginalDate;
      function MockDate() {
        var args = Array.prototype.slice.call(arguments);
        if (!(this instanceof MockDate)) {
          if (args.length === 0) return OriginalDate(self._now).toString();
          return OriginalDate.apply(null, args);
        }
        if (args.length === 0) return new OriginalDate(self._now);
        switch (args.length) {
          case 1:
            return new OriginalDate(args[0]);
          case 2:
            return new OriginalDate(args[0], args[1]);
          case 3:
            return new OriginalDate(args[0], args[1], args[2]);
          case 4:
            return new OriginalDate(args[0], args[1], args[2], args[3]);
          case 5:
            return new OriginalDate(args[0], args[1], args[2], args[3], args[4]);
          case 6:
            return new OriginalDate(args[0], args[1], args[2], args[3], args[4], args[5]);
          default:
            return new OriginalDate(
              args[0],
              args[1],
              args[2],
              args[3],
              args[4],
              args[5],
              args[6]
            );
        }
      }
      MockDate.now = function () {
        return self._now;
      };
      MockDate.parse = OriginalDate.parse;
      MockDate.UTC = OriginalDate.UTC;
      MockDate.isMock = true;
      MockDate.toString = function () {
        return 'function Date() { [native code] }';
      };
      MockDate.prototype = OriginalDate.prototype;
      g.Date = MockDate;
    }
    if (apis.indexOf('scheduler.wait') !== -1) {
      var timersPromises = g.timers_promises;
      if (
        timersPromises &&
        timersPromises.scheduler &&
        typeof timersPromises.scheduler.wait === 'function'
      ) {
        this._orig.schedulerWait = timersPromises.scheduler.wait;
        timersPromises.scheduler.wait = function (delay, options) {
          var signal = options && options.signal;
          if (
            signal !== undefined &&
            (!signal ||
              (typeof signal !== 'object' && typeof signal !== 'function') ||
              typeof signal.aborted !== 'boolean' ||
              typeof signal.addEventListener !== 'function')
          ) {
            return Promise.reject(invalidArgType('options.signal', 'AbortSignal', signal));
          }
          return new Promise(function (resolve, reject) {
            var done = false;
            function abortError() {
              var e = new Error('The operation was aborted');
              e.name = 'AbortError';
              e.code = 'ABORT_ERR';
              return e;
            }
            function finish(kind) {
              if (done) return;
              done = true;
              if (kind === 'abort') reject(abortError());
              else resolve(undefined);
            }
            if (signal) {
              if (signal.aborted) {
                finish('abort');
                return;
              }
              signal.addEventListener('abort', function () {
                finish('abort');
              });
            }
            schedule(function () {
              finish('resolve');
            }, delay || 0, [], 0, 'timeout');
          });
        };
      }
    }
    if (apis.indexOf('AbortSignal.timeout') !== -1) {
      if (g.AbortSignal && typeof g.AbortSignal.timeout === 'function' && typeof g.AbortController === 'function') {
        this._orig.abortSignalTimeout = g.AbortSignal.timeout;
        g.AbortSignal.timeout = function (delay) {
          var controller = new g.AbortController();
          schedule(function () {
            controller.abort();
          }, delay, [], 0, 'timeout');
          return controller.signal;
        };
      }
    }
  };
  MockTimers.prototype._fireDue = function (upTo) {

    var guard = 0;
    while (guard++ < 1e6) {
      var next = null;
      for (var i = 0; i < this._queue.length; i++) {
        var t = this._queue[i];
        if (
          t.due <= upTo &&
          (next === null ||
            t.due < next.due ||
            (t.due === next.due &&
              ((t.kind === 'immediate' && next.kind !== 'immediate') ||
                (t.kind === next.kind && t.id < next.id))))
        ) {
          next = t;
        }
      }
      if (!next) break;
      this._queue = this._queue.filter(function (t) {
        return t !== next;
      });
      this._now = next.due;
      if (next.interval) {
        next.due = this._now + next.interval;
        this._queue.push(next);
      }
      next.cb.apply(null, next.args || []);
    }
    this._now = upTo;
  };
  MockTimers.prototype.tick = function (ms) {
    if (!this._enabled) throw invalidState('Mock timers are not enabled');
    if (ms !== undefined && Number(ms) < 0) throw invalidArgValue('ms', ms);
    this._fireDue(this._now + (ms || 0));
  };
  MockTimers.prototype.runAll = function () {
    if (!this._enabled) throw invalidState('Mock timers are not enabled');
    var max = this._now;
    this._queue.forEach(function (t) {
      if (t.due > max) max = t.due;
    });
    this._fireDue(max);
  };
  MockTimers.prototype.setTime = function (ms) {
    if (!this._enabled) throw invalidState('Mock timers are not enabled');
    this._now = ms;
  };
  MockTimers.prototype.reset = function () {
    if (!this._enabled) return;
    var g = globalThis;
    if (this._orig.schedulerWait && g.timers_promises && g.timers_promises.scheduler) {
      g.timers_promises.scheduler.wait = this._orig.schedulerWait;
    }
    if (this._orig.abortSignalTimeout && g.AbortSignal) {
      g.AbortSignal.timeout = this._orig.abortSignalTimeout;
    }
    if (this._orig.timersSetTimeout && g.timers) g.timers.setTimeout = this._orig.timersSetTimeout;
    if (this._orig.timersClearTimeout && g.timers) g.timers.clearTimeout = this._orig.timersClearTimeout;
    if (this._orig.timersSetInterval && g.timers) g.timers.setInterval = this._orig.timersSetInterval;
    if (this._orig.timersClearInterval && g.timers) g.timers.clearInterval = this._orig.timersClearInterval;
    if (this._orig.timersSetImmediate && g.timers) g.timers.setImmediate = this._orig.timersSetImmediate;
    if (this._orig.timersClearImmediate && g.timers) g.timers.clearImmediate = this._orig.timersClearImmediate;
    if (this._orig.timersPromisesSetTimeout && g.timers_promises) g.timers_promises.setTimeout = this._orig.timersPromisesSetTimeout;
    if (this._orig.timersPromisesSetInterval && g.timers_promises) g.timers_promises.setInterval = this._orig.timersPromisesSetInterval;
    if (this._orig.timersPromisesSetImmediate && g.timers_promises) g.timers_promises.setImmediate = this._orig.timersPromisesSetImmediate;
    for (var k in this._orig) {
      if (
        k !== 'schedulerWait' &&
        k !== 'abortSignalTimeout' &&
        k !== 'timersSetTimeout' &&
        k !== 'timersClearTimeout' &&
        k !== 'timersSetInterval' &&
        k !== 'timersClearInterval' &&
        k !== 'timersSetImmediate' &&
        k !== 'timersClearImmediate' &&
        k !== 'timersPromisesSetTimeout' &&
        k !== 'timersPromisesSetInterval' &&
        k !== 'timersPromisesSetImmediate'
      ) {
        g[k] = this._orig[k];
      }
    }
    this._orig = {};
    this._queue = [];
    this._enabled = false;
    this._now = 0;
  };
  MockTimers.prototype[Symbol.dispose] = function () {
    this.reset();
  };

  function MockTracker() {
    this._mocks = [];
    this.timers = new MockTimers();
  }
  var activeModuleMocks = [];
  var originalRequireForModuleMocks = null;
  var moduleMockRequireInstalled = false;

  function normalizeMockModuleSpecifier(specifier) {
    if (typeof specifier === 'string') return specifier;
    if (specifier && typeof specifier === 'object' && typeof specifier.href === 'string') {
      return String(specifier.href);
    }
    throw invalidArgType('specifier', 'string', specifier);
  }

  function normalizeRequiredSpecifier(specifier) {
    var s = String(specifier);
    if (s.indexOf('node:') === 0) s = s.slice(5);
    if (s.indexOf('file://') === 0) {
      var rest = s.slice('file://'.length);
      var cut = rest.search(/[?#]/);
      if (cut !== -1) rest = rest.slice(0, cut);
      return rest;
    }
    return s;
  }

  function copyEnumerableProperties(target, source, skipName) {
    if (!source || (typeof source !== 'object' && typeof source !== 'function')) return;
    var names = Object.keys(source);
    for (var i = 0; i < names.length; i++) {
      var name = names[i];
      if (name === skipName) continue;
      try {
        Object.defineProperty(target, name, Object.getOwnPropertyDescriptor(source, name));
      } catch (_) {
        target[name] = source[name];
      }
    }
  }

  function materializeModuleMock(record, mode) {
    if (record.error) throw record.error;
    var exportsValue = record.hasExports ? record.options.exports : undefined;
    var namedExports = record.hasNamed ? record.options.namedExports : undefined;
    var defaultExport = record.hasDefault ? record.options.defaultExport : undefined;
    if (
      mode === 'cjs' &&
      !record.hasExports &&
      !record.hasNamed &&
      record.hasDefault
    ) {
      return defaultExport;
    }
    if (mode === 'cjs' && record.hasExports && exportsValue && Object.prototype.hasOwnProperty.call(exportsValue, 'default')) {
      var cjsDefault = exportsValue.default;
      if (cjsDefault && (typeof cjsDefault === 'object' || typeof cjsDefault === 'function')) {
        copyEnumerableProperties(cjsDefault, exportsValue, 'default');
        return cjsDefault;
      }
      return cjsDefault;
    }
    var out = {};
    if (record.hasExports) {
      copyEnumerableProperties(out, exportsValue);
      return out;
    }
    if (record.hasDefault) {
      if (
        mode === 'cjs' &&
        record.hasNamed &&
        (defaultExport === null ||
          (typeof defaultExport !== 'object' && typeof defaultExport !== 'function'))
      ) {
        throw new Error('Cannot create mock module from non-object default export');
      }
      copyEnumerableProperties(out, defaultExport);
    }
    if (
      mode === 'esm' &&
      record.hasNamed &&
      record.hasDefault &&
      record.normalized.slice(-3) === '.js' &&
      (defaultExport === null ||
        (typeof defaultExport !== 'object' && typeof defaultExport !== 'function'))
    ) {
      throw new Error('Cannot create mock module from non-object default export');
    }
    copyEnumerableProperties(out, namedExports);
    if (record.hasDefault && out.default === undefined) out.default = defaultExport;
    return out;
  }

  function findModuleMock(specifier) {
    var normalized = normalizeRequiredSpecifier(specifier);
    for (var i = activeModuleMocks.length - 1; i >= 0; i--) {
      var record = activeModuleMocks[i];
      if (!record.active) continue;
      if (record.normalized === normalized || record.specifier === normalized) return record;
      if (record.normalized.indexOf('/') !== -1 && normalized === record.normalized) return record;
    }
    return null;
  }

  function ensureModuleMockRequireWrapper() {
    if (moduleMockRequireInstalled) return;
    if (typeof globalThis.require !== 'function') return;
    originalRequireForModuleMocks = globalThis.require;
    var wrapped = function (specifier) {
      var record = findModuleMock(specifier);
      if (record) {
        if (record.cache && record.cachedValue !== undefined) return record.cachedValue;
        var value = materializeModuleMock(record);
        if (record.cache) record.cachedValue = value;
        return value;
      }
      return originalRequireForModuleMocks.apply(this, arguments);
    };
    try {
      Object.defineProperty(wrapped, 'resolve', Object.getOwnPropertyDescriptor(originalRequireForModuleMocks, 'resolve'));
    } catch (_) {
      wrapped.resolve = originalRequireForModuleMocks.resolve;
    }
    if (originalRequireForModuleMocks.cache !== undefined) wrapped.cache = originalRequireForModuleMocks.cache;
    if (originalRequireForModuleMocks.extensions !== undefined) wrapped.extensions = originalRequireForModuleMocks.extensions;
    globalThis.require = wrapped;
    moduleMockRequireInstalled = true;
  }

  function maybeRestoreModuleMockRequireWrapper() {
    for (var i = 0; i < activeModuleMocks.length; i++) {
      if (activeModuleMocks[i].active) return;
    }
    if (moduleMockRequireInstalled && originalRequireForModuleMocks) {
      globalThis.require = originalRequireForModuleMocks;
    }
    moduleMockRequireInstalled = false;
    originalRequireForModuleMocks = null;
    activeModuleMocks = [];
  }

  Object.defineProperty(globalThis, '__cruft_test_module_mock_require', {
    value: function (specifier, mode) {
      if ((mode || 'cjs') === 'cjs' && typeof specifier === 'string' && specifier.indexOf('file://') === 0) {
        var err = new Error("Cannot find module '" + specifier + "'");
        err.code = 'MODULE_NOT_FOUND';
        throw err;
      }
      var record = findModuleMock(specifier);
      if (!record) return { __cruftNoModuleMock: true };
      if (record.cache && record.cachedValue !== undefined) return record.cachedValue;
      var value = materializeModuleMock(record, mode || 'cjs');
      if (record.cache) record.cachedValue = value;
      return value;
    },
    writable: true,
    enumerable: false,
    configurable: true,
  });

  Object.defineProperty(globalThis, '__cruft_test_module_mock_active', {
    value: function (specifier) {
      return findModuleMock(specifier) !== null;
    },
    writable: true,
    enumerable: false,
    configurable: true,
  });

  function validateMockOptions(options) {
    var times = options && options.times;
    if (times === undefined) return Infinity;

    if (typeof times !== 'number') throw invalidArgType('options.times', 'number', times);
    if (!Number.isInteger(times)) throw outOfRange('options.times', times, 'an integer');
    if (times < 1 || times > 9007199254740991) {
      throw outOfRange('options.times', times, '>= 1 && <= 9007199254740991');
    }
    return times;
  }
  MockTracker.prototype.fn = function (original, implementation, options) {

    if (original && typeof original === 'object') {
      options = original;
      original = undefined;
    }
    if (implementation && typeof implementation === 'object') {
      options = implementation;
      implementation = undefined;
    }
    original = typeof original === 'function' ? original : undefined;
    implementation = typeof implementation === 'function' ? implementation : undefined;
    var times = validateMockOptions(options);
    var ctx = { calls: [], impl: implementation, original: original, once: [], times: times };
    var mockFn = function () {
      var args = Array.prototype.slice.call(arguments);
      var idx = ctx.calls.length;
      var useImpl = idx >= ctx.times ? ctx.original : (ctx.once[idx] !== undefined ? ctx.once[idx] : ctx.impl || ctx.original);
      var isConstruct = !!new.target;
      var receiver = isConstruct ? this : (this === globalThis ? undefined : this);
      var target = isConstruct ? (ctx.original || mockFn) : undefined;
      var call = { arguments: args, this: receiver, result: undefined, error: undefined, target: target };
      ctx.calls.push(call);
      try {
        var r;
        if (isConstruct) {
          r = useImpl ? Reflect.construct(useImpl, args, ctx.original || useImpl) : this;
          if (r && (typeof r === 'object' || typeof r === 'function')) {
            try { Object.setPrototypeOf(r, (ctx.original || useImpl).prototype); } catch (_) {}
          }
          call.this = r && (typeof r === 'object' || typeof r === 'function') ? r : this;
          r = call.this;
        } else {
          r = useImpl ? useImpl.apply(this, args) : undefined;
        }
        call.result = r;
        return r;
      } catch (e) {
        if (isConstruct) call.this = undefined;
        call.error = e;
        throw e;
      }
    };
    var ctrl = {
      calls: ctx.calls,
      callCount: function () {
        return ctx.calls.length;
      },
      mockImplementation: function (fn) {
        ctx.impl = fn;
      },
      mockImplementationOnce: function (fn, onCall) {
        if (onCall !== undefined && onCall < ctx.calls.length) {
          throw new RangeError('The value of "onCall" is out of range. It must be >= ' + ctx.calls.length);
        }
        ctx.once[onCall === undefined ? ctx.calls.length : onCall] = fn;
      },
      resetCalls: function () {
        ctx.calls.length = 0;
      },
      restore: function () {
        ctx.impl = undefined;
      },
    };
    Object.defineProperty(mockFn, 'mock', { value: ctrl, enumerable: false });
    defineFunctionShape(mockFn, original || implementation);
    this._mocks.push(ctrl);
    return mockFn;
  };
  MockTracker.prototype.method = function (object, methodName, implementation, options) {
    if (implementation && typeof implementation === 'object') {
      options = implementation;
      implementation = undefined;
    }
    if (object === null || object === undefined) throw invalidArgType('object', 'Object', object);
    if (typeof methodName !== 'string' && typeof methodName !== 'symbol') {
      throw new TypeError('The "methodName" argument must be one of type string or symbol');
    }
    options = options || {};
    if (options.getter && options.setter) {
      throw new TypeError("The property 'options.setter' cannot be used with 'options.getter'");
    }
    if (options.getter) return this.getter(object, methodName, implementation, options);
    if (options.setter) return this.setter(object, methodName, implementation, options);
    var found = findOwnOrInheritedDescriptor(object, methodName);
    if (!found) throw invalidArgValue('methodName', methodName);
    var desc = found.descriptor;
    var original = desc && desc.value;
    if (typeof original !== 'function') throw new TypeError("The argument 'methodName' must be a method");
    if (found.owner === object && desc.configurable === false) {
      throw new TypeError('Cannot redefine property: ' + String(methodName));
    }
    var mockFn = this.fn(original, implementation, options);
    Object.defineProperty(object, methodName, {
      configurable: desc.configurable,
      enumerable: desc.enumerable,
      writable: true,
      value: mockFn,
    });

    mockFn.mock.restore = function () {
      if (found && found.owner === object) {
        Object.defineProperty(object, methodName, desc);
      } else {
        Object.defineProperty(object, methodName, {
          configurable: desc.configurable,
          enumerable: desc.enumerable,
          writable: true,
          value: original,
        });
      }
    };
    return mockFn;
  };
  function findOwnOrInheritedDescriptor(object, name) {
    var cur = object;
    while (cur !== null && cur !== undefined) {
      var desc = Object.getOwnPropertyDescriptor(cur, name);
      if (desc) return { owner: cur, descriptor: desc };
      cur = Object.getPrototypeOf(cur);
    }
    return null;
  }
  MockTracker.prototype.getter = function (object, methodName, implementation, options) {
    if (implementation && typeof implementation === 'object') {
      options = implementation;
      implementation = undefined;
    }
    options = options || {};
    if (options.getter === false) throw new TypeError("The property 'options.getter' cannot be false");
    if (options.setter === true) {
      throw new TypeError("The property 'options.setter' cannot be used with 'options.getter'");
    }
    var found = findOwnOrInheritedDescriptor(object, methodName);
    var desc = found && found.descriptor;
    var original = desc && typeof desc.get === 'function' ? desc.get : undefined;
    if (!desc || typeof original !== 'function') throw invalidArgValue('methodName', methodName);
    var mockFn = this.fn(original, implementation, options);
    var next = {
      configurable: desc ? desc.configurable : true,
      enumerable: desc ? desc.enumerable : true,
      get: mockFn,
      set: desc && desc.set,
    };
    Object.defineProperty(object, methodName, next);
    mockFn.mock.restore = function () {
      if (found && found.owner === object) {
        Object.defineProperty(object, methodName, desc);
      } else {
        delete object[methodName];
      }
    };
    return mockFn;
  };
  MockTracker.prototype.setter = function (object, methodName, implementation, options) {
    if (implementation && typeof implementation === 'object') {
      options = implementation;
      implementation = undefined;
    }
    options = options || {};
    if (options.setter === false) throw new TypeError("The property 'options.setter' cannot be false");
    if (options.getter === true) {
      throw new TypeError("The property 'options.setter' cannot be used with 'options.getter'");
    }
    var found = findOwnOrInheritedDescriptor(object, methodName);
    var desc = found && found.descriptor;
    var original = desc && typeof desc.set === 'function' ? desc.set : undefined;
    if (!desc || typeof original !== 'function') throw invalidArgValue('methodName', methodName);
    var mockFn = this.fn(original, implementation, options);
    var next = {
      configurable: desc ? desc.configurable : true,
      enumerable: desc ? desc.enumerable : true,
      get: desc && desc.get,
      set: mockFn,
    };
    Object.defineProperty(object, methodName, next);
    mockFn.mock.restore = function () {
      if (found && found.owner === object) {
        Object.defineProperty(object, methodName, desc);
      } else {
        delete object[methodName];
      }
    };
    return mockFn;
  };
  MockTracker.prototype.property = function (object, propertyName, value) {
    if (object === null || object === undefined) throw invalidArgType('object', 'Object', object);
    if (typeof propertyName !== 'string' && typeof propertyName !== 'symbol') throw invalidArgType('propertyName', 'string or symbol', propertyName);
    var found = findOwnOrInheritedDescriptor(object, propertyName);
    if (!found) throw invalidArgValue('propertyName', propertyName);
    var desc = found.descriptor;
    var current = arguments.length >= 3 ? value : object[propertyName];
    var accesses = [];
    var once = {};
    var implSet = false;
    var implValue;
    function nextValue() {
      var idx = accesses.length;
      if (Object.prototype.hasOwnProperty.call(once, String(idx))) return once[String(idx)];
      if (implSet) return implValue;
      return current;
    }
    var ctrl = {
      accesses: accesses,
      accessCount: function () { return accesses.length; },
      resetAccesses: function () { accesses.length = 0; },
      mockImplementation: function (v) {
        implSet = true;
        implValue = v;
        accesses.push({ type: 'get', value: v });
      },
      mockImplementationOnce: function (v, onAccess) {
        if (onAccess !== undefined && onAccess < accesses.length) {
          throw new RangeError('The value of "onAccess" is out of range. It must be >= ' + accesses.length);
        }
        once[String(onAccess === undefined ? accesses.length : onAccess)] = v;
      },
      restore: function () {
        if (found && found.owner === object) Object.defineProperty(object, propertyName, desc);
        else delete object[propertyName];
      },
    };
    var prop = {};
    Object.defineProperty(prop, 'mock', { value: ctrl, enumerable: false });
    Object.defineProperty(object, propertyName, {
      configurable: true,
      enumerable: desc ? desc.enumerable : true,
      get: function () {
        var v = nextValue();
        accesses.push({ type: 'get', value: v });
        return v;
      },
      set: function (v) {
        if (desc && desc.writable === false) throw invalidArgValue('propertyName', propertyName);
        current = v;
        implSet = false;
        accesses.push({ type: 'set', value: v });
      },
    });
    this._mocks.push(ctrl);
    return prop;
  };
  MockTracker.prototype.module = function (specifier, options) {
    var spec = normalizeMockModuleSpecifier(specifier);
    if (options === undefined) options = {};
    if (!options || typeof options !== 'object') throw invalidArgType('options', 'object', options);
    if (options.cache !== undefined && typeof options.cache !== 'boolean') {
      throw invalidArgType('options.cache', 'boolean', options.cache);
    }
    var hasExports = Object.prototype.hasOwnProperty.call(options, 'exports');
    var hasNamed = Object.prototype.hasOwnProperty.call(options, 'namedExports');
    var hasDefault = Object.prototype.hasOwnProperty.call(options, 'defaultExport');
    if (hasNamed && (!options.namedExports || typeof options.namedExports !== 'object')) {
      throw invalidArgType('options.namedExports', 'object', options.namedExports);
    }
    if (hasExports && (!options.exports || typeof options.exports !== 'object')) {
      throw invalidArgType('options.exports', 'object', options.exports);
    }
    if (hasExports && hasNamed) throw invalidArgValue('options.exports', options.exports);
    if (hasExports && hasDefault) throw invalidArgValue('options.exports', options.exports);

    var normalized = normalizeRequiredSpecifier(spec);
    for (var mi = 0; mi < activeModuleMocks.length; mi++) {
      if (activeModuleMocks[mi].active && activeModuleMocks[mi].normalized === normalized) {
        throw invalidState('Module is already mocked');
      }
    }
    var record = {
      specifier: spec,
      normalized: normalized,
      cache: options.cache === true,
      options: options,
      hasNamed: hasNamed,
      hasDefault: hasDefault,
      hasExports: hasExports,
      cachedValue: undefined,
      active: true,
    };
    activeModuleMocks.push(record);
    ensureModuleMockRequireWrapper();
    var ctrl = {
      restore: function () {
        record.active = false;
        maybeRestoreModuleMockRequireWrapper();
      },
    };
    this._mocks.push(ctrl);
    return ctrl;
  };
  MockTracker.prototype.reset = function () {
    this._mocks.forEach(function (m) {
      if (m.restore) m.restore();
    });
    this._mocks = [];
  };
  MockTracker.prototype.restoreAll = function () {
    this._mocks.slice().reverse().forEach(function (m) {
      m.restore();
    });
    if (this.timers) this.timers.reset();
  };

  function makeTest(defaultOptions) {
    function test(name, options, fn) {
      var a = normalizeArgs(name, options, fn);
      Object.keys(defaultOptions).forEach(function (k) { if (a.options[k] === undefined) a.options[k] = defaultOptions[k]; });
      validateTestOptions(a.options);
      a.options.__loc = captureLocation();
      a.options.__site = captureCallSite();
      if (a.options.only) hasOnly = true;
      var parent = registrationParent();
      var node = new TestNode(a.name, a.options, a.fn, parent);
      rerunAssign(node);
      parent.children.push(node);
      scheduleDrain();
      return node.donePromise ? node.donePromise() : Promise.resolve();
    }
    return test;
  }

  var suiteBuildStore = null;
  function suiteBuildALS() {
    if (suiteBuildStore === null) {
      try {
        suiteBuildStore = new (require('node:async_hooks').AsyncLocalStorage)();
      } catch (_) {
        suiteBuildStore = false;
      }
    }
    return suiteBuildStore;
  }
  function withSuiteBuild(suite, fn) {
    var als = suiteBuildALS();
    return als ? als.run(suite, fn) : fn();
  }
  function registrationParent() {
    if (currentSuite !== root) return currentSuite;
    var als = suiteBuildStore || null;
    var building = als && als.getStore();
    return building && building._building ? building : currentSuite;
  }

  function makeDescribe(defaultOptions) {
    function describe(name, options, fn) {
      var a = normalizeArgs(name, options, fn);
      Object.keys(defaultOptions).forEach(function (k) { if (a.options[k] === undefined) a.options[k] = defaultOptions[k]; });
      validateTestOptions(a.options);
      a.options.__loc = captureLocation();
      a.options.__site = captureCallSite();
      var parent = registrationParent();
      var suite = new TestNode(a.name, a.options, null, parent);
      rerunAssign(suite);
      suite.isDescribe = true;
      parent.children.push(suite);

      var prev = currentSuite;
      currentSuite = suite;
      try {
        if (a.fn && !a.options.skip) {
          var ctx = new TestContext(suite);
          var built = withSuiteBuild(suite, function () { return a.fn.call(ctx, ctx); });

          if (built && typeof built.then === 'function') {
            suite._building = true;
            suite._buildPromise = Promise.resolve(built).then(
              function () { suite._building = false; },
              function (e) { suite._building = false; suite.result.error = e; }
            );
          }
        }
      } finally {
        currentSuite = prev;
      }
      scheduleDrain();
      return suite.donePromise ? suite.donePromise() : Promise.resolve();
    }
    return describe;
  }

  var test = makeTest({});
  test.skip = makeTest({ skip: true });
  test.todo = makeTest({ todo: true });
  test.only = makeTest({ only: true });

  var describe = makeDescribe({});
  describe.skip = makeDescribe({ skip: true });
  describe.todo = makeDescribe({ todo: true });
  describe.only = makeDescribe({ only: true });

  var it = test;

  var rootEagerBefore = null;
  var cliEagerBeforeDone = false;

  function cliEagerBefore() {
    if (rootEagerBefore || cliEagerBeforeDone || !globalThis.__cruft_test_cli_mode) return rootEagerBefore;
    var env = globalThis.process && process.env;
    if (!env || env.CRUFT_NODE_TEST_ISOLATION !== 'none') return null;
    rootEagerBefore = { queue: [], ctxFactory: ctxFactory, cli: true };
    return rootEagerBefore;
  }
  function before(fn) {
    if ((rootEagerBefore || cliEagerBefore()) && currentSuite === root) {
      var rootCtx = rootEagerBefore.ctxFactory(root);

      rootEagerBefore.queue.push(runMaybeAsync(fn, [rootCtx], rootCtx, rootCtx));
      return;
    }
    currentSuite.hooks.before.push(makeHookEntry(fn, currentSuite));
  }
  function after(fn) {
    currentSuite.hooks.after.push(makeHookEntry(fn, currentSuite));
  }
  function beforeEach(fn) {
    currentSuite.hooks.beforeEach.push(makeHookEntry(fn, currentSuite));
  }
  function afterEach(fn) {
    currentSuite.hooks.afterEach.push(makeHookEntry(fn, currentSuite));
  }

  function makeTestsStream() {
    var EE = require('events').EventEmitter;
    var stream = new EE();
    stream._buffer = [];
    stream._waiters = [];
    stream._ended = false;
    stream._tally = { tests: 0, suites: 0, pass: 0, fail: 0, cancelled: 0, skipped: 0, todo: 0 };
    stream._startedAt = now();
    stream._event = function (type, data) {
      if ((type === 'test:pass' || type === 'test:fail') && data) {
        var t = this._tally;
        var details = data.details || {};
        if (details.type === 'suite') t.suites++;
        else {
          t.tests++;
          var err = details.error;
          if (err && err.failureType === 'cancelledByParent') t.cancelled++;
          else if (data.skip) t.skipped++;
          else if (data.todo) t.todo++;
          else if (type === 'test:pass') t.pass++;
          else t.fail++;
        }
      }
      this.emit(type, data);
      var rec = { type: type, data: data };
      if (this._waiters.length) this._waiters.shift()({ value: rec, done: false });
      else this._buffer.push(rec);
    };
    stream._finish = function (failed) {

      var t = this._tally;
      var self = this;
      ['tests', 'suites', 'pass', 'fail', 'cancelled', 'skipped', 'todo'].forEach(function (k) {
        self._event('test:diagnostic', { nesting: 0, message: k + ' ' + t[k] });
      });
      this._event('test:diagnostic', { nesting: 0, message: 'duration_ms ' + (now() - this._startedAt).toFixed(6) });
      this.emit('test:complete', { passed: !failed, testId: 0 });
      this._ended = true;
      while (this._waiters.length) this._waiters.shift()({ value: undefined, done: true });
    };
    stream.resume = function () {
      return this;
    };
    stream.compose = function (transform) {
      var source = this;
      var iterable = typeof transform === 'function' ? transform(source) : source;

      try {
        var Readable = require('node:stream').Readable;
        if (Readable && typeof Readable.from === 'function') {
          return Readable.from(iterable && iterable[Symbol.asyncIterator] ? iterable : source, { objectMode: true });
        }
      } catch (_) {}
      return {
        on: function () {
          return this;
        },
        resume: function () {
          return this;
        },
        [Symbol.asyncIterator]: function () {
          return iterable && iterable[Symbol.asyncIterator]
            ? iterable[Symbol.asyncIterator]()
            : source[Symbol.asyncIterator]();
        },
      };
    };
    stream[Symbol.asyncIterator] = function () {
      var self = this;
      return {
        next: function () {
          if (self._buffer.length)
            return Promise.resolve({ value: self._buffer.shift(), done: false });
          if (self._ended) return Promise.resolve({ value: undefined, done: true });
          return new Promise(function (resolve) {
            self._waiters.push(resolve);
          });
        },
      };
    };
    return stream;
  }
  function flushPendingTapFailure(stream, parser) {
    if (!parser.pendingFail) return;
    stream._event('test:fail', parser.pendingFail);
    stream._event('test:complete', {
      name: parser.pendingFail.name,
      nesting: parser.pendingFail.nesting,
      testNumber: parser.pendingFail.testNumber,
      testId: parser.pendingFail.testId,
      file: parser.pendingFail.file,
      passed: false,
      details: parser.pendingFail.details,
    });
    parser.pendingFail = null;
    parser.inFailureBlock = false;
  }
  function parseTapDetailValue(v) {
    v = String(v == null ? '' : v).trim();
    if ((v[0] === "'" && v[v.length - 1] === "'") || (v[0] === '"' && v[v.length - 1] === '"')) {
      v = v.slice(1, -1);
    }
    return v;
  }
  var TEST_ATTEMPT_MARKER = '__cruft_test_attempt__ ';
  function parseTapLine(line, stream, file, parser) {

    var am = line.trim().match(/^# __cruft_test_attempt__ (.*)$/);
    if (am) {
      try { parser.pendingAttempt = JSON.parse(am[1]); } catch (_) {}
      return;
    }
    var m = line.match(/^(\s*)(ok|not ok)\s+(\d+)\s+-\s+(.*?)(\s+#\s+(SKIP|TODO|EXPECTED FAILURE).*)?$/);
    if (m) {
      flushPendingTapFailure(stream, parser);
      var passed = m[2] === 'ok';
      var nesting = Math.floor(m[1].length / 2);
      var directive = m[6];
      parser.counter.n++;
      var testId = parser.counter.n;
      var data = {
        name: m[4],
        nesting: nesting,
        testNumber: parser.counter.n,
        testId: testId,

        skip: directive === 'SKIP' ? true : undefined,
        todo: directive === 'TODO' ? true : undefined,
        expectFailure: directive === 'EXPECTED FAILURE' ? true : undefined,
        file: file,
        details: { duration_ms: 0 },
      };
      if (parser.pendingAttempt) {
        data.details.attempt = parser.pendingAttempt.attempt;
        if (parser.pendingAttempt.passed_on_attempt !== undefined) data.details.passed_on_attempt = parser.pendingAttempt.passed_on_attempt;
        parser.pendingAttempt = null;
      }
      stream._event('test:start', {
        name: data.name,
        nesting: data.nesting,
        testNumber: data.testNumber,
        testId: data.testId,
        file: data.file,
      });
      if (passed) {
        stream._event('test:pass', data);
        stream._event('test:complete', {
          name: data.name,
          nesting: data.nesting,
          testNumber: data.testNumber,
          testId: data.testId,
          file: data.file,
          passed: true,
          details: data.details,
        });
      } else {
        parser.pendingFail = data;
      }
      return;
    }
    if (parser.pendingFail) {
      var trimmed = line.trim();
      if (trimmed === '---') {
        parser.inFailureBlock = true;
        return;
      }
      if (trimmed === '...') {
        flushPendingTapFailure(stream, parser);
        return;
      }
      if (parser.inFailureBlock) {
        var dm = trimmed.match(/^duration_ms:\s*(.*)$/);
        if (dm) {
          var dur = Number(parseTapDetailValue(dm[1]));
          if (isFinite(dur)) parser.pendingFail.details.duration_ms = dur;
          return;
        }
        var em = trimmed.match(/^error:\s*(.*)$/);
        if (em) {
          parser.pendingFail.details.error = parser.pendingFail.details.error || {};
          parser.pendingFail.details.error.message = parseTapDetailValue(em[1]);
          return;
        }
        var cm = trimmed.match(/^code:\s*(.*)$/);
        if (cm) {
          parser.pendingFail.details.error = parser.pendingFail.details.error || {};
          parser.pendingFail.details.error.code = parseTapDetailValue(cm[1]);
          return;
        }
      }
    }
    var d = line.match(/^\s*# (.*)$/);
    if (d && d[1].indexOf(TEST_LOG_MARKER) === 0) {
      var logMessage;
      try {
        logMessage = JSON.parse(d[1].slice(TEST_LOG_MARKER.length));
      } catch (_) {
        logMessage = d[1].slice(TEST_LOG_MARKER.length);
      }
      stream._event('test:log', { message: logMessage, file: file });
      return;
    }
    if (d && !/^(Subtest|tests|suites|pass|fail|cancelled|skipped|todo|duration_ms)\b/.test(d[1])) {
      flushPendingTapFailure(stream, parser);
      stream._event('test:diagnostic', { message: d[1], file: file });
    }
  }

  function run(options) {
    if (options && typeof options === 'object' && options.globalSetupPath != null) {
      if (typeof options.globalSetupPath !== 'string') {
        throw invalidArgType('options.globalSetupPath', ['string', 'Buffer', 'URL'], options.globalSetupPath);
      }
      return runWithGlobalSetup(options);
    }
    return runCore(options);
  }
  function loadGlobalSetupModule(file) {
    if (/\.(?:cjs|js)$/i.test(file) && file.indexOf('file://') !== 0) {
      try {
        return Promise.resolve(require(file));
      } catch (e) {
        if (!e || e.code !== 'ERR_REQUIRE_ESM') return Promise.reject(e);
      }
    }
    return import(file.indexOf('file://') === 0 ? file : 'file://' + file);
  }

  var cliGlobalSetup = { active: false, mod: null };
  function cliGlobalHook(mod, name) {
    return mod && (mod[name] || (mod.default && mod.default[name]));
  }
  Object.defineProperty(globalThis, '__cruft_test_global_setup_begin', {
    value: function (file) {
      cliGlobalSetup.active = true;
      return loadGlobalSetupModule(file).then(function (m) {
        cliGlobalSetup.mod = m;
        var setup = cliGlobalHook(m, 'globalSetup');
        return typeof setup === 'function' ? setup() : undefined;
      });
    },
    writable: true,
    enumerable: false,
    configurable: true,
  });
  Object.defineProperty(globalThis, '__cruft_test_global_setup_end', {
    value: function () {
      var teardown = cliGlobalHook(cliGlobalSetup.mod, 'globalTeardown');
      return Promise.resolve(typeof teardown === 'function' ? teardown() : undefined).then(function () {
        if (globalThis.__cruft_test_force_exit === true && globalThis.process) {
          process.exit(process.exitCode === undefined ? 0 : process.exitCode);
        }
      });
    },
    writable: true,
    enumerable: false,
    configurable: true,
  });
  function runWithGlobalSetup(options) {

    ['child_process', 'node:path', 'node:fs', 'node:module'].forEach(function (id) {
      try { require(id); } catch (_) {}
    });
    var outer = makeTestsStream();
    var rest = Object.assign({}, options);
    delete rest.globalSetupPath;
    var mod = null;
    loadGlobalSetupModule(require('node:path').resolve(options.globalSetupPath))
      .then(function (m) {
        mod = m;
        var setup = m && (m.globalSetup || (m.default && m.default.globalSetup));
        return typeof setup === 'function' ? setup() : undefined;
      })
      .then(
        function () {
          var inner = runCore(rest);
          inner._event = function (type, data) { outer._event(type, data); };
          inner._finish = function (failed) {
            var teardown = mod && (mod.globalTeardown || (mod.default && mod.default.globalTeardown));
            Promise.resolve(typeof teardown === 'function' ? teardown() : undefined).then(
              function () { outer._finish(failed); },
              function (e) {
                if (globalThis.process) process.exitCode = 1;
                outer._event('test:diagnostic', { message: String(e && e.stack ? e.stack : e), nesting: 0 });
                outer._finish(true);
              }
            );
          };
        },
        function (e) {
          if (globalThis.process) process.exitCode = 1;
          outer._event('test:diagnostic', { message: String(e && e.stack ? e.stack : e), nesting: 0 });
          outer._finish(true);
        }
      );
    return outer;
  }

  var TEST_FILE_EXTS = { js: 1, cjs: 1, mjs: 1, ts: 1, cts: 1, mts: 1 };
  function isRunTestFile(name, underTestDir) {
    var dot = name.lastIndexOf('.');
    if (dot <= 0) return false;
    var ext = name.slice(dot + 1);
    if (!TEST_FILE_EXTS[ext]) return false;
    var stem = name.slice(0, dot);
    if (stem === 'test' || /\.test$|-test$|_test$/.test(stem) || stem.indexOf('test-') === 0) return true;
    return underTestDir && (ext === 'js' || ext === 'cjs' || ext === 'mjs');
  }
  function discoverRunFiles(cwd) {
    var fs = require('node:fs');
    var path = require('node:path');
    var base = path.resolve(typeof cwd === 'string' ? cwd : process.cwd());
    var out = [];
    (function walk(dir, underTestDir) {
      var entries;
      try {
        entries = fs.readdirSync(dir, { withFileTypes: true });
      } catch (_) {
        return;
      }
      for (var i = 0; i < entries.length; i++) {
        var e = entries[i];
        if (e.name === 'node_modules' || e.name.charAt(0) === '.') continue;
        var full = path.join(dir, e.name);
        if (e.isDirectory()) walk(full, underTestDir || e.name === 'test');
        else if (isRunTestFile(e.name, underTestDir)) out.push(full);
      }
    })(base, false);
    return out.sort();
  }
  function runCore(options) {
    options = options || {};
    options.testTagFilters = normalizeTestTagFilters(options.testTagFilters);
    if (options.testTagFilters && options.testTagFilters.length) {
      emitTagsExperimentalWarning();
    }
    var files = options.files === undefined ? discoverRunFiles(options.cwd) : (options.files || []).slice();

    if (files.length && globalThis.process && process.env && process.env.NODE_TEST_CONTEXT) {
      if (typeof process.emitWarning === 'function') {
        process.emitWarning('node:test run() is being called recursively within a test file. skipping running files.');
      }
      files = [];
    }
    var stream = makeTestsStream();
    var counter = { n: 0 };
    var cp;
    try {
      cp = require('child_process');
    } catch (e) {
      cp = null;
    }
    if (!files.length || !cp) {
      if (globalThis.queueMicrotask)
        queueMicrotask(function () {
          stream._finish(false);
        });
      return stream;
    }
    if (options.isolation === 'none') {
      queueMicrotask(async function () {
        var anyImportFail = false;
        function eventData(node, file) {
          var location = node && node.result && node.result.location;
          return {
            name: node && node.name,
            nesting: node ? Math.max(0, node.depth - 1) : 0,
            testNumber: node && node.testId,
            testId: node && node.testId,
            file: sourceFileFromLocation(location) || file,
          };
        }
        function publishStart(node, file) {
          var data = eventData(node, file);
          stream._event('test:enqueue', data);
          stream._event('test:dequeue', data);
          stream._event('test:start', data);
        }
        function publishResult(node, file) {
          var data = eventData(node, file);
          var result = node.result || {};
          data.passed = !!result.passed;
          data.skip = !!result.skipped;
          data.todo = !!result.todo;
          data.details = { duration_ms: Number(result.duration_ms) || 0 };
          if (result.error) data.details.error = result.error;
          stream._event(data.passed ? 'test:pass' : 'test:fail', data);
          stream._event('test:complete', {
            name: data.name,
            nesting: data.nesting,
            testNumber: data.testNumber,
            testId: data.testId,
            file: data.file,
            passed: data.passed,
            details: data.details,
          });
          if (!data.passed && !data.skip && !data.todo) anyImportFail = true;
        }

        var isolatedFactory = ctxFactoryForProjection(
          function (node) { if (node !== root) publishResult(node); },
          function (node) { if (node !== root) publishStart(node); }
        );
        var preexisting = root.children.slice();
        for (var pi = 0; pi < preexisting.length; pi++) {
          if (!preexisting[pi]._omitted) {
            preexisting[pi]._omitted = true;
            preexisting[pi]._streamPreexisting = true;
          }
        }
        root._streamClaimed = true;
        rootEagerBefore = { queue: [], ctxFactory: isolatedFactory };
        for (var i = 0; i < files.length; i++) {
          var file = String(files[i]);
          var importTestId = ++nextTestId;
          stream._event('test:enqueue', { file: file, testId: importTestId, testNumber: importTestId });
          try {

            if (/\.(?:cjs|js)$/i.test(file) && file.indexOf('file://') !== 0) {
              require(file);
            } else {
              await import(file.indexOf('file://') === 0 ? file : 'file://' + file);
            }
            while (rootEagerBefore.queue.length) await rootEagerBefore.queue.shift();
          } catch (e) {
            anyImportFail = true;
            stream._event('test:fail', {
              name: file,
              nesting: 0,
              testNumber: importTestId,
              testId: importTestId,
              file: file,
              details: {
                duration_ms: 0,
                error: e,
              },
            });
          }
        }
        rootEagerBefore = null;
        for (var ri = 0; ri < root.children.length; ri++) {
          if (!root.children[ri]._streamPreexisting) root.children[ri]._streamOwned = true;
        }
        try {
          await runNode(
            root,
            isolatedFactory,
            function (node) { if (node !== root) publishResult(node); },
            function (node) { if (node !== root) publishStart(node); }
          );
        } catch (e) {
          anyImportFail = true;
        }
        for (var qi = 0; qi < preexisting.length; qi++) {
          if (preexisting[qi]._streamPreexisting) {
            preexisting[qi]._omitted = false;
            preexisting[qi]._streamPreexisting = false;
          }
        }
        stream._finish(anyImportFail);
      });
      return stream;
    }
    var pending = files.length;
    var anyFail = false;
    var extraArgs = [];

    if (typeof options.randomSeed === 'number' && isFinite(options.randomSeed)) {
      extraArgs.push('--test-random-seed=' + options.randomSeed);
    }

    if (typeof options.rerunFailuresFilePath === 'string') {
      extraArgs.push('--test-rerun-failures', require('node:path').resolve(options.rerunFailuresFilePath));
    }
    if (options.testNamePatterns) {
      var pats = [].concat(options.testNamePatterns);
      if (pats[0]) extraArgs.push('--test-name-pattern=' + pats[0]);
    }
    var timeoutMs =
      typeof options.timeout === 'number' && isFinite(options.timeout) && options.timeout > 0
        ? Math.floor(options.timeout)
        : 0;
    var concurrency = files.length;
    if (typeof options.concurrency === 'number' && isFinite(options.concurrency)) {
      concurrency = Math.max(1, Math.floor(options.concurrency));
    } else if (options.concurrency === false) {
      concurrency = 1;
    }
    if (concurrency > files.length) concurrency = files.length;
    var signal = options.signal && typeof options.signal === 'object' ? options.signal : null;
    var children = [];
    var aborted = false;
    var watchMode = !!options.watch;
    var watchers = [];
    var watchArmed = false;
    var watchRunning = false;
    var watchDirty = false;
    var abortMessage = 'test run aborted';
    function cleanupAbortListener() {
      if (signal && onAbort && typeof signal.removeEventListener === 'function') {
        signal.removeEventListener('abort', onAbort);
      }
    }
    function closeWatchers() {
      for (var i = 0; i < watchers.length; i++) {
        try {
          if (watchers[i] && typeof watchers[i].close === 'function') watchers[i].close();
        } catch (e) {}
      }
      watchers = [];
      watchArmed = false;
    }
    var finishStream = function () {
      cleanupAbortListener();
      closeWatchers();
      stream._finish(anyFail);
    };
    function scheduleWatchRun() {
      if (aborted || !watchMode || !watchArmed) return;
      if (watchRunning) {
        watchDirty = true;
        return;
      }
      watchRunning = true;
      watchDirty = false;
      pending = files.length;
      nextFile = 0;
      launchMore();
    }
    function armWatchers() {
      if (!watchMode || watchArmed) return;
      var fs = null;
      try {
        fs = require('node:fs');
      } catch (e) {
        fs = null;
      }
      if (!fs || typeof fs.watch !== 'function') return;
      watchArmed = true;
      for (var i = 0; i < files.length; i++) {
        try {
          watchers.push(fs.watch(files[i], function () {
            scheduleWatchRun();
          }));
        } catch (e) {}
      }
    }
    function emitAbortFailure(state) {
      if (!state || state.sawEvent) return;
      state.sawEvent = true;
      counter.n++;
      stream._event('test:fail', {
        name: state.file,
        nesting: 0,
        testNumber: counter.n,
        file: state.file,
        details: {
          duration_ms: 0,
          error: {
            name: 'AbortError',
            message: abortMessage,
          },
        },
      });
    }
    var onAbort = function () {
      if (aborted) return;
      aborted = true;
      var abortsActiveWork = active > 0 || pending > 0;
      if (abortsActiveWork) anyFail = true;
      for (var i = 0; i < children.length; i++) {
        var state = children[i];
        if (!state.child) continue;
        state.aborted = true;
        if (abortsActiveWork) emitAbortFailure(state);
        if (state.child && typeof state.child.kill === 'function') state.child.kill();
      }
      while (nextFile < files.length) {
        emitAbortFailure({ file: files[nextFile++], sawEvent: false });
        pending--;
      }
      if (pending === 0) finishStream();
    };
    var nextFile = 0;
    var active = 0;

    var EXECUTION_ORDERED = { 'test:complete': true, 'test:log': true, 'test:enqueue': true, 'test:dequeue': true };
    var order = { head: 0, queues: [], done: [] };
    function orderedEvent(idx, type, data) {
      if (EXECUTION_ORDERED[type] || idx === order.head) {
        stream._event(type, data);
        return;
      }
      (order.queues[idx] || (order.queues[idx] = [])).push([type, data]);
    }
    function orderFileDone(idx) {
      order.done[idx] = true;
      while (order.done[order.head]) {
        order.head++;
        var q = order.queues[order.head];
        if (q) {
          order.queues[order.head] = null;
          for (var qi = 0; qi < q.length; qi++) stream._event(q[qi][0], q[qi][1]);
        }
      }
    }
    function launchMore() {
      while (!aborted && nextFile < files.length && active < concurrency) {
        if (nextFile === 0) order = { head: 0, queues: [], done: [] };
        spawnFile(files[nextFile], nextFile);
        nextFile++;
      }
    }
    if (signal) {
      if (signal.aborted) onAbort();
      else if (typeof signal.addEventListener === 'function') signal.addEventListener('abort', onAbort);
      else if ('onabort' in signal && !signal.onabort) signal.onabort = onAbort;
    }
    function spawnFile(file, fileIndex) {
      var fileStream = {
        _event: function (type, data) { orderedEvent(fileIndex, type, data); },
      };
      active++;
      var args = ['--test', '--test-reporter=tap'].concat(extraArgs, [file]);

      var childEnv = Object.assign({}, process.env, { NODE_TEST_CONTEXT: 'child-v8' });

      if (Array.isArray(options.argv) && options.argv.length) {
        childEnv.CRUFT_NODE_TEST_CHILD_ARGV = JSON.stringify(options.argv.map(String));
      }
      var spawnOptions = { env: childEnv };
      if (typeof options.cwd === 'string') spawnOptions.cwd = options.cwd;
      var child = cp.spawn(process.execPath, args, spawnOptions);
      var state = { file: file, child: child, sawEvent: false, aborted: false };
      children.push(state);
      var buf = '';
      var tapParser = { counter: counter, pendingFail: null, inFailureBlock: false };
      var timedOut = false;
      var timeoutId = null;
      if (timeoutMs && globalThis.setTimeout) {
        timeoutId = setTimeout(function () {
          timedOut = true;
          anyFail = true;
          if (!state.sawEvent) {
            counter.n++;
            state.sawEvent = true;
            fileStream._event('test:fail', {
              name: file,
              nesting: 0,
              testNumber: counter.n,
              file: file,
              details: {
                duration_ms: timeoutMs,
                error: {
                  name: 'TimeoutError',
                  message: 'test timed out after ' + timeoutMs + 'ms',
                },
              },
            });
          }
          if (child && typeof child.kill === 'function') child.kill();
        }, timeoutMs);
      }
      child.stdout.on('data', function (chunk) {
        buf += chunk.toString();
        var lines = buf.split('\n');
        buf = lines.pop();
        lines.forEach(function (line) {
          var before = counter.n;
          parseTapLine(line, fileStream, file, tapParser);
          if (counter.n !== before) state.sawEvent = true;
        });
      });
      child.on('exit', function (code) {
        if (timeoutId !== null && globalThis.clearTimeout) clearTimeout(timeoutId);
        if (buf) {
          var before = counter.n;
          parseTapLine(buf, fileStream, file, tapParser);
          if (counter.n !== before) state.sawEvent = true;
        }
        flushPendingTapFailure(fileStream, tapParser);
        if (code && !state.sawEvent && !timedOut && !state.aborted) {

          state.sawEvent = true;
          counter.n++;
          var failure = new Error('test failed');
          failure.code = 'ERR_TEST_FAILURE';
          failure.failureType = 'testCodeFailure';
          failure.exitCode = code;
          var absolute = file;
          try {
            absolute = require('node:path').resolve(typeof options.cwd === 'string' ? options.cwd : process.cwd(), file);
          } catch (_) {}
          fileStream._event('test:fail', {
            name: file,
            nesting: 0,
            testNumber: counter.n,
            line: 1,
            column: 1,
            file: absolute,
            details: { duration_ms: 0, type: 'test', error: failure },
          });
        }
        orderFileDone(fileIndex);
        if (code || timedOut || state.aborted) anyFail = true;
        active--;
        pending--;
        if (pending === 0) {
          if (watchMode && !aborted) {
            watchRunning = false;
            armWatchers();
            stream._event('test:watch:drained', { files: files.slice() });
            if (watchDirty) scheduleWatchRun();
          } else {
            finishStream();
          }
        } else launchMore();
      });
      if (aborted) {
        state.aborted = true;
        emitAbortFailure(state);
        if (child && typeof child.kill === 'function') child.kill();
      }
    }
    watchRunning = watchMode;
    launchMore();
    return stream;
  }

  test.test = test;
  test.describe = describe;
  test.suite = describe;
  test.it = it;
  test.before = before;
  test.after = after;
  test.beforeEach = beforeEach;
  test.afterEach = afterEach;
  test.getTestContext = getTestContext;
  test.default = test;
  test.assert = testAssertions;

  test.mock = new MockTracker();
  test.run = run;
  test.snapshot = snapshot;

  async function* tapReporter(source) {
    yield 'TAP version 13\n';
    var n = 0;
    for await (var ev of source) {
      if (ev.type === 'test:pass' || ev.type === 'test:fail') {
        var ok = ev.type === 'test:pass' ? 'ok' : 'not ok';
        var dir = ev.data.skip ? ' # SKIP' : ev.data.todo ? ' # TODO' : '';
        yield ok + ' ' + ++n + ' - ' + ev.data.name + dir + '\n';
      } else if (ev.type === 'test:diagnostic') {
        yield '# ' + ev.data.message + '\n';
      }
    }
    yield '1..' + n + '\n';
  }

  function streamFailureText(data, pad) {
    var d = data.details || {};
    var head = pad + '✖ ' + data.name + ' ' + fmtDuration(Number(d.duration_ms) || 0) + '\n';
    var err = d.error;
    if (!err) return head;
    var cause = err.cause !== undefined ? err.cause : err;
    var body = typeof cause === 'string' ? "'" + cause + "'" : String(cause && cause.stack ? cause.stack : cause && cause.message ? cause.message : cause);
    return head + body.split('\n').map(function (l) { return pad + '  ' + l; }).join('\n') + '\n';
  }
  function streamDirective(data) {
    return data.skip ? ' # SKIP' : data.todo ? ' # TODO' : '';
  }
  async function* specReporter(source) {

    var stack = [];
    var failures = [];
    for await (var ev of source) {
      var data = ev.data || {};
      if (ev.type === 'test:start') {
        stack.push({ name: data.name, nesting: data.nesting, printed: false });
      } else if (ev.type === 'test:pass' || ev.type === 'test:fail') {
        var text = '';
        for (var i = 0; i < stack.length; i++) {
          var entry = stack[i];
          if (entry.nesting < data.nesting && !entry.printed) {
            entry.printed = true;
            text += indent(entry.nesting) + '▶ ' + entry.name + '\n';
          }
        }
        var top = stack[stack.length - 1];
        if (top && top.nesting === data.nesting) stack.pop();
        var d = data.details || {};
        var symbol = ev.type === 'test:fail' ? '✖' : data.skip ? '﹣' : '✔';
        text += indent(data.nesting) + symbol + ' ' + data.name + ' ' + fmtDuration(Number(d.duration_ms) || 0) + streamDirective(data) + '\n';
        if (ev.type === 'test:fail') failures.push(data);
        yield text;
      } else if (ev.type === 'test:diagnostic' && !data.file) {
        yield indent(data.nesting || 0) + 'ℹ ' + data.message + '\n';
      }
    }
    if (failures.length) {
      var out = '\n✖ failing tests:\n\n';
      failures.forEach(function (f) {
        if (f.file) out += 'test at ' + f.file + (f.line ? ':' + f.line + ':' + f.column : '') + '\n';
        out += streamFailureText(f, '') + '\n';
      });
      yield out;
    }
  }
  async function* dotReporter(source) {
    var failures = [];
    var count = 0;
    var columns = Math.max((globalThis.process && process.stdout && process.stdout.columns) || 20, 20);
    for await (var ev of source) {
      if (ev.type !== 'test:pass' && ev.type !== 'test:fail') continue;
      var text = ev.type === 'test:pass' ? '.' : 'X';
      if (ev.type === 'test:fail') failures.push(ev.data);
      if (++count === columns) {
        text += '\n';
        count = 0;
      }
      yield text;
    }
    yield '\n';
    if (failures.length) {
      var out = '\nFailed tests:\n\n';
      failures.forEach(function (f) { out += streamFailureText(f, ''); });
      yield out;
    }
  }

  function junitEscape(v) {
    return String(v).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  }
  async function* junitReporter(source) {
    var rootNode = { children: [] };
    var stack = [rootNode];
    var comments = [];
    var started = new Date().toISOString();
    var hostname = '';
    try { hostname = require('node:os').hostname(); } catch (_) {}
    for await (var ev of source) {
      var data = ev.data || {};
      if (ev.type === 'test:start') {
        var node = { name: data.name, file: data.file, children: [] };
        stack[stack.length - 1].children.push(node);
        stack.push(node);
      } else if (ev.type === 'test:pass' || ev.type === 'test:fail') {
        var done = stack.length > 1 ? stack.pop() : { name: data.name, children: [] };
        done.failed = ev.type === 'test:fail';
        done.data = data;
      } else if (ev.type === 'test:diagnostic' && !data.file) {
        comments.push(data.message);
      }
    }
    function leafCount(n, pick) {
      return n.children.reduce(function (sum, c) {
        return sum + (c.children.length ? leafCount(c, pick) : pick(c) ? 1 : 0);
      }, 0);
    }
    function render(n, depth, classname) {
      var pad = new Array(depth + 1).join('\t');
      var d = (n.data && n.data.details) || {};
      var time = ((Number(d.duration_ms) || 0) / 1000).toFixed(6);
      if (n.children.length) {
        var head = pad + '<testsuite name="' + junitEscape(n.name) + '" time="' + time + '" disabled="0" errors="0" tests="' +
          leafCount(n, function () { return true; }) + '" failures="' + leafCount(n, function (c) { return c.failed; }) +
          '" skipped="' + leafCount(n, function (c) { return c.data && (c.data.skip || c.data.todo); }) +
          '" timestamp="' + started + '" hostname="' + junitEscape(hostname) + '">\n';
        return head + n.children.map(function (c) { return render(c, depth + 1, n.name); }).join('') + pad + '</testsuite>\n';
      }
      var attrs = 'name="' + junitEscape(n.name) + '" time="' + time + '" classname="' + junitEscape(classname) + '"' +
        (n.file ? ' file="' + junitEscape(n.file) + '"' : '');
      if (n.failed) {
        var err = d.error;
        var cause = err && err.cause !== undefined ? err.cause : err;
        var message = err ? (typeof cause === 'string' ? cause : cause && cause.message ? cause.message : String(cause)) : '';
        var type = (err && err.failureType) || 'testCodeFailure';
        var body = cause && cause.stack ? String(cause.stack) : String(message);
        return pad + '<testcase ' + attrs + ' failure="' + junitEscape(message) + '">\n' +
          pad + '\t<failure type="' + junitEscape(type) + '" message="' + junitEscape(message) + '">\n' +
          junitEscape(body) + '\n' + pad + '\t</failure>\n' + pad + '</testcase>\n';
      }
      if (n.data && (n.data.skip || n.data.todo)) {
        var kind = n.data.skip ? 'skipped' : 'todo';
        return pad + '<testcase ' + attrs + '>\n' + pad + '\t<skipped type="' + kind + '" message="' + kind + '"/>\n' + pad + '</testcase>\n';
      }
      return pad + '<testcase ' + attrs + '/>\n';
    }
    var out = '<?xml version="1.0" encoding="utf-8"?>\n<testsuites>\n';
    rootNode.children.forEach(function (c) { out += render(c, 1, 'test'); });
    comments.forEach(function (m) { out += '\t<!-- ' + junitEscape(m) + ' -->\n'; });
    yield out + '</testsuites>\n';
  }
  async function* lcovReporter(source) {
    for await (var ev of source) {
      void ev;
    }
    yield '';
  }
  var reporters = {
    tap: tapReporter,
    spec: specReporter,
    dot: dotReporter,
    junit: junitReporter,
    lcov: lcovReporter,
  };
  Object.defineProperty(globalThis, '__cruft_test_reporters', {
    value: reporters,
    writable: true,
    enumerable: false,
    configurable: true,
  });
  Object.defineProperty(globalThis, '__cruft_internal_test_runner_snapshot', {
    value: internalSnapshot,
    writable: true,
    enumerable: false,
    configurable: true,
  });
  var internalUtils = {

    createSeededGenerator: createSeededGenerator,
    kMaxRandomSeed: 0xffffffff,
    convertStringToRegExp: function (value, name) {

      var match = String(value).match(/^\/(.*)\/([a-z]*)$/i);
      if (!match) return new RegExp(String(value));
      try {
        if (/[^dgimsuvy]/.test(match[2])) {
          throw new SyntaxError("Invalid flags supplied to RegExp constructor '" + match[2] + "'");
        }
        return new RegExp(match[1], match[2]);
      } catch (err) {
        var e = new TypeError(
          "The argument '" + String(name) + "' is an invalid regular expression. " +
            err.message + ". Received '" + String(value) + "'"
        );
        e.code = 'ERR_INVALID_ARG_VALUE';
        throw e;
      }
    },
  };
  Object.defineProperty(globalThis, '__cruft_internal_test_runner_utils', {
    value: internalUtils,
    writable: true,
    enumerable: false,
    configurable: true,
  });
  var internalTagFilter = {
    evaluateTagFilters: evaluateTagFilters,
    parseTagFilterExpression: parseTagFilterExpression,
  };
  internalTagFilter.default = internalTagFilter;
  Object.defineProperty(globalThis, '__cruft_internal_test_runner_tag_filter', {
    value: internalTagFilter,
    writable: true,
    enumerable: false,
    configurable: true,
  });
  Object.defineProperty(globalThis, '__cruft_internal_timers', {
    value: { TIMEOUT_MAX: 2147483647 },
    writable: true,
    enumerable: false,
    configurable: true,
  });

  Object.defineProperty(globalThis, '__cruft_test', {
    value: kernel,
    writable: true,
    enumerable: false,
    configurable: true,
  });

  Object.defineProperty(globalThis, '__cruft_test_run_all', {
    value: async function () {
      if (rootEagerBefore && rootEagerBefore.cli) {
        var eager = rootEagerBefore;
        while (eager.queue.length) await eager.queue.shift();
        rootEagerBefore = null;
      }
      cliEagerBeforeDone = true;
      return runAll();
    },
    writable: true,
    enumerable: false,
    configurable: true,
  });
  function testFileDisplayName(file) {
    var name = String(file);
    var given = globalThis.__cruft_test_target_files;
    var at = Array.isArray(given) ? given.indexOf(name) : -1;
    if (at !== -1) {
      var spelled = globalThis.__cruft_test_target_names[at];

      if (spelled.charAt(0) === '/') return spelled;
    }
    try {
      var rel = require('node:path').relative(globalThis.process.cwd(), name);
      if (rel && rel.indexOf('..') !== 0) name = rel;
    } catch (_) {}
    return name;
  }

  Object.defineProperty(globalThis, '__cruft_test_is_child', {
    value: function () {
      var env = globalThis.process && process.env;
      return !!(env && env.NODE_TEST_CONTEXT === 'child-v8');
    },
    writable: true,
    enumerable: false,
    configurable: true,
  });
  Object.defineProperty(globalThis, '__cruft_test_root_child_count', {
    value: function () { return root.children.length; },
    writable: true,
    enumerable: false,
    configurable: true,
  });

  Object.defineProperty(globalThis, '__cruft_test_report_file_without_tests', {
    value: function (file) {
      test(testFileDisplayName(file), function () {});
    },
    writable: true,
    enumerable: false,
    configurable: true,
  });

  Object.defineProperty(globalThis, '__cruft_test_report_load_failure', {
    value: function (file, error) {
      test(testFileDisplayName(file), function () {
        throw error;
      });
    },
    writable: true,
    enumerable: false,
    configurable: true,
  });

  Object.defineProperty(globalThis, '__cruft_test_prepare_cli', {
    value: prepareCliFilters,
    writable: true,
    enumerable: false,
    configurable: true,
  });

  Object.defineProperty(globalThis, '__cruft_node_test', {
    value: test,
    writable: true,
    enumerable: false,
    configurable: true,
  });
})();
