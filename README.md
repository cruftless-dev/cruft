# Cruft

[![test262](https://img.shields.io/badge/test262-100%25-2ea44f)](https://test262.fyi)
[![Node v26.13.1 tests](https://img.shields.io/badge/node%20v26.13.1%20tests-73.9%25%20(3%2C882%20%2F%205%2C250)-4c8bf5)](https://cruft.sh/docs)
[![Node v26.3.0 tests](https://img.shields.io/badge/node%20v26.3.0%20tests-76.6%25%20(3%2C530%20%2F%204%2C608)-4c8bf5)](https://cruft.sh/docs)
[![npm](https://img.shields.io/npm/v/cruftjs?color=555)](https://www.npmjs.com/package/cruftjs)
[![license](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-555)](#license)

A JavaScript and TypeScript runtime with its own engine. Run npm code without
handing it your files, network, and environment.

**[cruft.sh](https://cruft.sh)** · [Docs](https://cruft.sh/docs)

```sh
npm install -g cruftjs
cruft app.ts
```

## Why

Every package you install runs with your full authority. Cruft lets you give
code only what it needs, in-process:

```js
const c = new Compartment({
  globals: { fetch },   // fetch, and nothing else
  timeout_ms: 50,       // runaway code is stopped, and can't catch it
});
c.evaluate(untrustedSource);
```

The same idea scales to your whole dependency tree:

```sh
cruft --sealed-deps app.js   # dependencies get no host authority unless they declare it
cruft --audit app.js         # record what each package asked for
```

## What you get

- **Its own engine.** Parser, bytecode compiler, interpreter, GC and JIT, written
  in Rust to the ECMAScript and WHATWG specs. Not a V8 or JavaScriptCore wrapper.
- **The npm ecosystem.** `node:*` modules, CommonJS and ES modules,
  `package.json` resolution.
- **TypeScript with no build step.** Types are stripped the way Node's
  `--strip-types` does.
- **A package manager in the same binary.** `cruft install`, a lockfile, a
  content-addressed store.

## Use

```sh
cruft app.js                 # run a file
cruft app.ts                 # TypeScript, directly
cruft install                # install dependencies
cruft                        # REPL
cruft --sealed-deps app.js   # withhold host authority from dependencies
```

## Conformance

| Suite | Result |
| --- | --- |
| test262 (test262.fyi harness, normal + strict) | 53,618 / 53,618 · 100% |
| Node v26.13.1 `test/` corpus | 3,882 / 5,250 · 73.9% |
| Node v26.3.0 `test/` corpus | 3,530 / 4,608 · 76.6% |

Node numbers are raw exit-status passes from full sweeps, scored the way Bun's
public Node test-suite tracker scores them. Some passing rows contain upstream
skips.

## Good to know

- Cruft's engine is younger than V8. Expect different bugs and a different
  performance curve: startup and HTTP are fast, and some workloads are still
  slower than Node.
- Node compatibility is broad, not a drop-in guarantee. Where Node departs from
  the spec, Cruft follows the spec and models Node's behavior as an explicit
  exception.
- The security-policy commands (`cruft trust`, `cruft doctor`) report findings. By default these are advisory flags. Cruft
  does not claim to block npm installs, block malicious packages, or sandbox Node child processes.
  To enforce at install time, use `cruft trust install --enforce -- npm install`.
  `cruft doctor --json` reports each decision with `level`, `enforced`, `action`, `next_action`, `owner`, and sandbox capability predicates.

## Build from source

```sh
cargo build --release --bin cruft -p cruft   # target/release/cruft
```

## License

MIT or Apache-2.0, at your option ([LICENSE-MIT](LICENSE-MIT),
[LICENSE-APACHE](LICENSE-APACHE)).

Cruft and CruftScript are trademarks of Frist Development, LLC. The code licenses
grant no rights in these names, logos, or trade dress.
