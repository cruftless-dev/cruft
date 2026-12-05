
(() => {
  'use strict';
  const fs = globalThis.__cruft_vfs_host_fs;
  const fsp = globalThis.__cruft_vfs_host_fs_promises;
  const pathMod = globalThis.__cruft_vfs_host_path;
  const { Buffer } = globalThis.__cruft_vfs_host_buffer;

  let streamModCache;
  const hostModule = (spec) => globalThis.__cruft_vfs_view.hostModule(spec);
  const lazyStream = () => (streamModCache || (streamModCache = hostModule('node:stream')));
  const EventEmitter = globalThis.__cruft_vfs_host_events;
  const posix = pathMod.posix || pathMod;
  const C = fs.constants;

  const S_IFREG = 0o100000, S_IFDIR = 0o040000, S_IFLNK = 0o120000;
  const VFS_DEV = 4085;
  const FD_BASE = 1073741824;
  const VFS_ROOT = '/dev/null/vfs';
  const ERRNO = {
    ENOENT: [-2, 'no such file or directory'],
    EEXIST: [-17, 'file already exists'],
    ENOTDIR: [-20, 'not a directory'],
    EISDIR: [-21, 'illegal operation on a directory'],
    ENOTEMPTY: [-39, 'directory not empty'],
    EBADF: [-9, 'bad file descriptor'],
    EINVAL: [-22, 'invalid argument'],
    EXDEV: [-18, 'cross-device link not permitted'],
    EACCES: [-13, 'permission denied'],
    EROFS: [-30, 'read-only file system'],
    ELOOP: [-40, 'too many symbolic links encountered'],
    EPERM: [-1, 'operation not permitted'],
    EBUSY: [-16, 'resource busy or locked'],
  };

  function fsError(code, syscall, path, dest) {
    const [errno, desc] = ERRNO[code] || [-1, code];
    let message = `${code}: ${desc}, ${syscall}`;
    if (path !== undefined) message += ` '${path}'`;
    if (dest !== undefined) message += ` -> '${dest}'`;
    const err = new Error(message);
    err.errno = errno;
    err.code = code;
    err.syscall = syscall;
    if (path !== undefined) err.path = path;
    if (dest !== undefined) err.dest = dest;
    return err;
  }

  function nodeError(Ctor, code, message) {
    const err = new Ctor(message);
    err.code = code;
    return err;
  }

  function notImplemented(name) {
    return nodeError(Error, 'ERR_METHOD_NOT_IMPLEMENTED', `The ${name} method is not implemented`);
  }

  function invalidArgType(name, expected, value) {
    let received;
    if (value === null) received = 'Received null';
    else if (value === undefined) received = 'Received undefined';
    else if (typeof value === 'function') received = `Received function ${value.name}`;
    else if (typeof value === 'object') received = `Received an instance of ${value.constructor ? value.constructor.name : 'Object'}`;
    else received = `Received type ${typeof value} (${typeof value === 'string' ? `'${value}'` : String(value)})`;
    return nodeError(TypeError, 'ERR_INVALID_ARG_TYPE', `The "${name}" argument must be ${expected}. ${received}`);
  }

  function outOfRange(name, range, value) {
    return nodeError(RangeError, 'ERR_OUT_OF_RANGE', `The value of "${name}" is out of range. It must be ${range}. Received ${value}`);
  }

  function toPathString(p) {
    if (typeof p === 'string') return p;
    if (Buffer.isBuffer(p)) return p.toString();
    if (p instanceof URL) {
      if (p.protocol !== 'file:') return undefined;
      return decodeURIComponent(p.pathname);
    }
    return undefined;
  }

  function requirePath(p, name = 'path') {
    const s = toPathString(p);
    if (s === undefined) throw invalidArgType(name, 'of type string or an instance of Buffer or URL', p);
    return s;
  }

  function toBuffer(data, encoding) {
    if (typeof data === 'string') return Buffer.from(data, encoding || 'utf8');
    if (Buffer.isBuffer(data)) return Buffer.from(data);
    if (ArrayBuffer.isView(data)) return Buffer.from(data.buffer, data.byteOffset, data.byteLength);
    if (data instanceof ArrayBuffer) return Buffer.from(data);
    return Buffer.from(String(data));
  }

  function validEncoding(enc) {
    if (enc === undefined || enc === null || enc === 'buffer') return enc === null ? undefined : enc;
    if (typeof enc === 'string' && Buffer.isEncoding(enc)) return enc;
    throw nodeError(TypeError, 'ERR_INVALID_ARG_VALUE', `The argument 'encoding' is invalid encoding. Received ${typeof enc === 'string' ? `'${enc}'` : String(enc)}`);
  }

  function encodingOf(options) {
    if (typeof options === 'string') return validEncoding(options);
    if (options && typeof options === 'object') return validEncoding(options.encoding);
    return undefined;
  }

  function encodeResult(buf, encoding) {
    if (!encoding || encoding === 'buffer') return buf;
    return buf.toString(encoding);
  }

  function parseMode(mode) {
    if (typeof mode === 'string') return parseInt(mode, 8);
    return mode & 0o7777;
  }

  function toMsLenient(t) {
    if (t === null || t === undefined) return undefined;
    if (t instanceof Date) return t.getTime();
    if (typeof t === 'number' || typeof t === 'bigint') return Number(t) * 1000;
    if (typeof t === 'string') return t.trim() !== '' && !Number.isNaN(Number(t)) ? Number(t) * 1000 : Date.now();
    return Date.now();
  }

  function toMs(t, name = 'time') {
    if (t instanceof Date) return t.getTime();
    if (typeof t === 'number') return t * 1000;
    if (typeof t === 'bigint') return Number(t) * 1000;
    if (typeof t === 'string' && t.trim() !== '' && !Number.isNaN(Number(t))) return Number(t) * 1000;
    throw invalidArgType(name, 'of type number or an instance of Date', t);
  }

  function parseFlags(flags) {
    if (flags === undefined || flags === null) return 'r';
    if (typeof flags === 'number') {
      const acc = flags & 3;
      let s = acc === C.O_RDONLY ? 'r' : acc === C.O_WRONLY ? 'w' : 'w+';
      const creat = flags & C.O_CREAT, trunc = flags & C.O_TRUNC;
      if (flags & C.O_APPEND) s = acc === C.O_RDWR ? 'a+' : 'a';
      else if (acc === C.O_RDWR && !creat && !trunc) s = 'r+';
      else if (acc === C.O_WRONLY && !creat && !trunc) s = 'W';
      else if (acc === C.O_RDWR && !trunc) s = 'R+';
      if (flags & C.O_EXCL) s += 'x';
      return s;
    }
    return String(flags);
  }

  function flagFacts(f) {
    const base = f.replace(/[xs]/g, '');
    return {
      read: base.startsWith('r') || base.startsWith('R') || base.includes('+'),
      write: base !== 'r' && base !== 'rs',
      create: base.startsWith('w') || base.startsWith('a') || base.startsWith('R'),
      truncate: base.startsWith('w'),
      append: base.startsWith('a'),
      exclusive: f.includes('x'),
      mustExist: base.startsWith('r') || base === 'W',
    };
  }

  let nextIno = 1;
  function statsFrom(fields, bigint) {
    const proto = bigint && fs.BigIntStats ? fs.BigIntStats.prototype : fs.Stats.prototype;
    const s = Object.create(proto);
    for (const key of ['dev', 'mode', 'nlink', 'uid', 'gid', 'rdev', 'blksize', 'ino', 'size', 'blocks',
      'atimeMs', 'mtimeMs', 'ctimeMs', 'birthtimeMs']) {
      s[key] = bigint ? BigInt(Math.floor(fields[key])) : fields[key];
    }
    if (bigint) {
      for (const t of ['atime', 'mtime', 'ctime', 'birthtime']) {
        s[t + 'Ns'] = BigInt(Math.floor(fields[t + 'Ms'])) * 1000000n;
      }
    }
    for (const t of ['atime', 'mtime', 'ctime', 'birthtime']) {
      Object.defineProperty(s, t, {
        value: new Date(fields[t + 'Ms']), writable: true, enumerable: true, configurable: true,
      });
    }
    return s;
  }

  function nodeStats(node, bigint) {
    const typeBits = node.kind === 'dir' ? S_IFDIR : node.kind === 'symlink' ? S_IFLNK : S_IFREG;
    const size = node.kind === 'file' ? node.data.length
      : node.kind === 'symlink' ? Buffer.byteLength(node.target) : 4096;
    return statsFrom({
      dev: VFS_DEV, mode: typeBits | (node.mode & 0o7777), nlink: node.nlink, uid: node.uid,
      gid: node.gid, rdev: 0, blksize: 4096, ino: node.ino, size, blocks: Math.ceil(size / 512),
      atimeMs: node.atimeMs, mtimeMs: node.mtimeMs, ctimeMs: node.ctimeMs, birthtimeMs: node.birthtimeMs,
    }, bigint);
  }

  function emptyStats(bigint) {
    return statsFrom({ dev: 0, mode: 0, nlink: 0, uid: 0, gid: 0, rdev: 0, blksize: 0, ino: 0, size: 0,
      blocks: 0, atimeMs: 0, mtimeMs: 0, ctimeMs: 0, birthtimeMs: 0 }, bigint);
  }

  function direntOf(name, stats, parentPath) {
    const type = stats.isDirectory() ? C.UV_DIRENT_DIR : stats.isSymbolicLink() ? C.UV_DIRENT_LINK : C.UV_DIRENT_FILE;
    return new fs.Dirent(name, type, parentPath);
  }

  class VirtualFileHandle {
    constructor(path, flags, source, mode = 0o666) {
      this.path = path;
      this.flags = flags;
      this.mode = mode;
      this._facts = flagFacts(flags);
      this._source = source;
      this.position = 0;
      this.closed = false;
    }
    _live(syscall) {
      if (this.closed) throw fsError('EBADF', syscall);
    }
    readSync(buffer, offset = 0, length, position) {
      this._live('read');
      if (!this._facts.read) throw fsError('EBADF', 'read');
      if (this._source.isDirectory()) throw fsError('EISDIR', 'read');
      if (length === undefined) length = buffer.byteLength - offset;
      const useCurrent = position === null || position === undefined || position === -1 || position === -1n;
      const pos = useCurrent ? this.position : Number(position);
      const data = this._source.read();
      const n = Math.max(0, Math.min(length, data.length - pos));
      if (n > 0) {
        const target = Buffer.from(buffer.buffer, buffer.byteOffset, buffer.byteLength);
        data.copy(target, offset, pos, pos + n);
      }
      if (useCurrent) this.position += n;
      return n;
    }
    writeSync(buffer, offset = 0, length, position) {
      this._live('write');
      if (!this._facts.write) throw fsError('EBADF', 'write');
      const src = toBuffer(buffer);
      if (length === undefined) length = src.length - offset;
      const chunk = src.subarray(offset, offset + length);
      const useCurrent = position === null || position === undefined || position === -1 || position === -1n;
      const data = this._source.read();
      const pos = this._facts.append ? data.length : (useCurrent ? this.position : Number(position));
      const end = pos + chunk.length;
      let next = data;
      if (end > data.length) {
        next = Buffer.alloc(end);
        data.copy(next, 0);
      } else {
        next = Buffer.from(data);
      }
      chunk.copy(next, pos);
      this._source.write(next);
      if (useCurrent || this._facts.append) this.position = end;
      return chunk.length;
    }
    statSync(options) {
      this._live('fstat');
      return this._source.stat(options && options.bigint);
    }
    truncateSync(len = 0) {
      this._live('ftruncate');
      if (!this._facts.write) throw fsError('EBADF', 'ftruncate');
      const data = this._source.read();
      const n = Math.max(0, Number(len));
      let next;
      if (n <= data.length) next = Buffer.from(data.subarray(0, n));
      else { next = Buffer.alloc(n); data.copy(next, 0); }
      this._source.write(next);
    }
    readFileSync(options) {
      this._live('read');
      if (!this._facts.read) throw fsError('EBADF', 'read');
      return encodeResult(Buffer.from(this._source.read()), encodingOf(options));
    }
    writeFileSync(data, options) {
      this._live('write');
      const buf = toBuffer(data, encodingOf(options));
      this.writeSync(buf, 0, buf.length, null);
    }

    chmodSync(mode) {
      this._live('fchmod');
      if (typeof mode !== 'number' && !(typeof mode === 'string' && /^[0-7]+$/.test(mode))) {
        throw invalidArgType('mode', 'of type number', mode);
      }
      this._source.meta({ mode: parseMode(mode) });
    }
    chownSync(uid, gid) {
      this._live('fchown');
      if (uid === undefined && gid === undefined) return;
      this._source.meta({ uid, gid });
    }
    utimesSync(atime, mtime) {
      this._live('futime');
      this._source.meta({ atimeMs: toMs(atime, 'atime'), mtimeMs: toMs(mtime, 'mtime') });
    }
    syncSync() { this._live('fsync'); }
    datasyncSync() { this._live('fdatasync'); }
    appendFileSync(data, options) { this.writeFileSync(data, options); }
    readvSync(buffers, position) {
      let total = 0;
      let pos = typeof position === 'number' ? position : null;
      for (const b of buffers) {
        const n = this.readSync(b, 0, b.byteLength, pos);
        total += n;
        if (pos !== null) pos += n;
        if (n < b.byteLength) break;
      }
      return total;
    }
    writevSync(buffers, position) {
      let total = 0;
      let pos = typeof position === 'number' ? position : null;
      for (const b of buffers) {
        const n = this.writeSync(b, 0, b.byteLength, pos);
        total += n;
        if (pos !== null) pos += n;
      }
      return total;
    }
    closeSync() {
      this._live('close');
      this.closed = true;
      if (this._source.close) this._source.close();
    }
    readableWebStream() { throw notImplemented('readableWebStream'); }
    readLines() { throw notImplemented('readLines'); }
    createReadStream() { throw notImplemented('createReadStream'); }
    createWriteStream() { throw notImplemented('createWriteStream'); }
    [Symbol.dispose]() { if (!this.closed) this.closeSync(); }
    [Symbol.asyncDispose]() {
      return new Promise((resolve, reject) => {
        try { if (!this.closed) this.closeSync(); resolve(); } catch (e) { reject(e); }
      });
    }
  }
  for (const name of ['stat', 'truncate', 'readFile', 'writeFile', 'appendFile', 'chmod', 'chown',
    'utimes', 'sync', 'datasync', 'close']) {
    VirtualFileHandle.prototype[name] = function (...args) {
      return new Promise((resolve, reject) => {
        try { resolve(this[name + 'Sync'](...args)); } catch (e) { reject(e); }
      });
    };
  }
  const handleIo = (sync, key, bufKey) => function (first, ...rest) {
    return new Promise((resolve, reject) => {
      try {
        const n = this[sync](first, ...rest);
        resolve({ [key]: n, [bufKey]: first });
      } catch (e) { reject(e); }
    });
  };
  VirtualFileHandle.prototype.read = handleIo('readSync', 'bytesRead', 'buffer');
  VirtualFileHandle.prototype.write = handleIo('writeSync', 'bytesWritten', 'buffer');
  VirtualFileHandle.prototype.readv = handleIo('readvSync', 'bytesRead', 'buffers');
  VirtualFileHandle.prototype.writev = handleIo('writevSync', 'bytesWritten', 'buffers');

  const MUTATORS = ['mkdirSync', 'rmdirSync', 'unlinkSync', 'renameSync', 'linkSync', 'symlinkSync',
    'copyFileSync', 'writeFileSync', 'appendFileSync', 'rmSync', 'truncateSync', 'chmodSync', 'lchmodSync',
    'chownSync', 'lchownSync', 'utimesSync', 'lutimesSync', 'mkdtempSync'];
  const PRIMITIVES = ['openSync', 'statSync', 'readdirSync', 'mkdirSync', 'rmdirSync', 'unlinkSync',
    'renameSync', 'linkSync', 'readlinkSync', 'symlinkSync', 'watch', 'watchAsync', 'watchFile',
    'unwatchFile'];

  class VirtualProvider {
    get readonly() { return false; }
    get supportsSymlinks() { return false; }
    get supportsWatch() { return false; }

    _guard(syscall, path) {
      if (this.readonly) throw fsError('EROFS', syscall, path);
    }

    lstatSync(p, options) { return this.statSync(p, options); }

    existsSync(p) {
      try { this.statSync(p); return true; } catch { return false; }
    }

    accessSync(p, mode) {
      const s = this.statSync(p);
      const m = mode === undefined || mode === null ? 0 : mode;
      if ((m & C.W_OK) && this.readonly) throw fsError('EROFS', 'access', p);
      const bits = (s.mode >> 6) & 0o7;
      if (((m & C.R_OK) && !(bits & 4)) || ((m & C.W_OK) && !(bits & 2)) || ((m & C.X_OK) && !(bits & 1))) {
        throw fsError('EACCES', 'access', p);
      }
    }

    readFileSync(p, options) {
      const flag = (options && typeof options === 'object' && options.flag) || 'r';
      const h = this.openSync(p, flag);
      try {
        if (h.statSync().isDirectory()) throw fsError('EISDIR', 'read');
        if (!flagFacts(flag).read) throw fsError('EBADF', 'read');
        const out = h.readFileSync();
        return encodeResult(out, encodingOf(options));
      } finally {
        h.closeSync();
      }
    }

    writeFileSync(p, data, options) {
      const opts = typeof options === 'string' ? { encoding: options } : (options || {});
      this._guard('open', p);
      const h = this.openSync(p, opts.flag || 'w', opts.mode);
      try { h.writeFileSync(data, opts); } finally { h.closeSync(); }
    }

    appendFileSync(p, data, options) {
      const opts = typeof options === 'string' ? { encoding: options } : { ...(options || {}) };
      opts.flag = opts.flag || 'a';
      return this.writeFileSync(p, data, opts);
    }

    copyFileSync(src, dest, mode = 0) {
      this._guard('copyfile', src);
      const s = this.statSync(src);
      if (s.isDirectory()) throw fsError('EISDIR', 'copyfile', src, dest);
      if ((mode & C.COPYFILE_EXCL) && this.existsSync(dest)) throw fsError('EEXIST', 'copyfile', src, dest);
      const data = this.readFileSync(src);
      this.writeFileSync(dest, data);
    }

    truncateSync(p, len = 0) {
      this._guard('open', p);
      const h = this.openSync(p, 'r+');
      try { h.truncateSync(len); } finally { h.closeSync(); }
    }

    realpathSync(p) {
      this.statSync(p);
      return posix.resolve('/', p);
    }

    rmSync(p, options) {
      this._guard('rm', p);
      let s;
      try { s = this.lstatSync(p); } catch (e) {
        if (options && options.force && e.code === 'ENOENT') return;
        throw e;
      }
      if (s.isDirectory()) {
        if (!(options && options.recursive)) throw fsError('EISDIR', 'rm', p);
        for (const name of this.readdirSync(p)) this.rmSync(posix.join(p, name), options);
        this.rmdirSync(p);
        return;
      }
      this.unlinkSync(p);
    }

    mkdtempSync(prefix) {
      const chars = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789';
      for (;;) {
        let suffix = '';
        for (let i = 0; i < 6; i++) suffix += chars[Math.floor(Math.random() * chars.length)];
        const candidate = prefix + suffix;
        if (!this.existsSync(candidate)) {
          this.mkdirSync(candidate, { mode: 0o700 });
          return candidate;
        }
      }
    }

    chmodSync() { throw notImplemented('chmodSync'); }
    lchmodSync(p, mode) { return this.chmodSync(p, mode); }
    chownSync() { throw notImplemented('chownSync'); }
    lchownSync() { throw notImplemented('lchownSync'); }
    utimesSync() { throw notImplemented('utimesSync'); }
    lutimesSync() { throw notImplemented('lutimesSync'); }

    exists(p) { return Promise.resolve(this.existsSync(p)); }
  }

  for (const name of PRIMITIVES) {
    VirtualProvider.prototype[name] = function () { throw notImplemented(name); };
  }

  function guardMutators(proto) {
    for (const name of MUTATORS) {
      if (!Object.prototype.hasOwnProperty.call(proto, name)) continue;
      const impl = proto[name];
      if (impl.__cruftGuarded) continue;
      const guarded = function (...args) {
        if (this.readonly) throw fsError('EROFS', syscallOf(name), toPathString(args[0]));
        return impl.apply(this, args);
      };
      guarded.__cruftGuarded = true;
      Object.defineProperty(proto, name, { value: guarded, writable: true, configurable: true });
    }
  }
  function syscallOf(name) {
    const base = name.replace(/Sync$/, '');
    return { mkdir: 'mkdir', rmdir: 'rmdir', unlink: 'unlink', rename: 'rename', link: 'link', symlink: 'symlink',
      copyFile: 'copyfile', writeFile: 'open', appendFile: 'open', rm: 'rm', truncate: 'open', chmod: 'chmod',
      chown: 'chown', lchown: 'lchown', lchmod: 'lchmod', utimes: 'utime', lutimes: 'lutime', mkdtemp: 'mkdtemp' }[base] || base;
  }

  const ASYNC_OF = ['open', 'stat', 'lstat', 'readdir', 'mkdir', 'rmdir', 'unlink', 'rename', 'link',
    'readlink', 'symlink', 'access', 'readFile', 'writeFile', 'appendFile', 'copyFile', 'truncate',
    'realpath', 'rm', 'mkdtemp', 'chmod', 'lchmod', 'chown', 'lchown', 'utimes', 'lutimes'];
  function installAsync(proto) {
    for (const name of ASYNC_OF) {
      if (Object.prototype.hasOwnProperty.call(proto, name)) continue;
      Object.defineProperty(proto, name, {
        value: function (...args) {
          return new Promise((resolve, reject) => {
            try { resolve(this[name + 'Sync'](...args)); } catch (e) { reject(e); }
          });
        },
        writable: true,
        configurable: true,
      });
    }
  }
  installAsync(VirtualProvider.prototype);
  guardMutators(VirtualProvider.prototype);

  const guardedProtos = new WeakSet();
  function adoptProvider(provider) {
    let proto = Object.getPrototypeOf(provider);
    while (proto && proto !== VirtualProvider.prototype && !guardedProtos.has(proto)) {
      guardMutators(proto);
      guardedProtos.add(proto);
      proto = Object.getPrototypeOf(proto);
    }
  }

  function newNode(kind, mode) {
    const now = Date.now();
    return {
      kind, mode, ino: nextIno++, nlink: 1, uid: 0, gid: 0,
      atimeMs: now, mtimeMs: now, ctimeMs: now, birthtimeMs: now,
      data: kind === 'file' ? Buffer.alloc(0) : undefined,
      children: kind === 'dir' ? new Map() : undefined,
      target: undefined,
    };
  }

  class MemoryProvider extends VirtualProvider {
    constructor() {
      super();
      this._root = newNode('dir', 0o755);
      this._readonly = false;
      adoptProvider(this);
    }
    get readonly() { return this._readonly; }
    get supportsSymlinks() { return true; }
    get supportsWatch() { return true; }
    setReadOnly() { this._readonly = true; }

    _lookup(p, follow, syscall, depth = 0) {
      if (depth > 40) throw fsError('ELOOP', syscall, p);
      const parts = posix.resolve('/', p).split('/').filter(Boolean);
      let node = this._root;
      let parent = null;
      const real = [];
      for (let i = 0; i < parts.length; i++) {
        const name = parts[i];
        if (node.kind !== 'dir') throw fsError('ENOTDIR', syscall, p);
        const child = node.children.get(name);
        const last = i === parts.length - 1;
        if (!child) {
          if (last) return { node: undefined, parent: node, name, path: '/' + real.concat(name).join('/') };
          throw fsError('ENOENT', syscall, p);
        }
        if (child.kind === 'symlink' && (!last || follow)) {
          const target = child.target.startsWith('/') ? child.target : '/' + real.concat(child.target).join('/');
          const rest = parts.slice(i + 1).join('/');
          const r = this._lookup(posix.resolve('/', target + (rest ? '/' + rest : '')), follow, syscall, depth + 1);
          return r;
        }
        parent = node;
        node = child;
        real.push(name);
      }
      return { node, parent, name: real[real.length - 1], path: '/' + real.join('/') };
    }

    _need(p, follow, syscall) {
      const r = this._lookup(p, follow, syscall);
      if (!r.node) throw fsError('ENOENT', syscall, p);
      return r;
    }

    _source(node) {
      return {
        read: () => node.data,
        write: (buf) => { node.data = buf; node.mtimeMs = node.ctimeMs = Date.now(); },
        stat: (bigint) => nodeStats(node, bigint),
        isDirectory: () => node.kind === 'dir',
        meta: (m) => applyMeta(node, m),
      };
    }

    openSync(p, flags = 'r', mode) {
      const f = parseFlags(flags);
      const facts = flagFacts(f);
      const r = this._lookup(p, true, 'open');
      let node = r.node;
      if (node) {
        if (facts.exclusive && facts.create) throw fsError('EEXIST', 'open', p);
        if (node.kind === 'dir' && (facts.write || f === 'r')) {
          if (facts.write || !facts.read || true) throw fsError('EISDIR', 'open', p);
        }
        if (facts.truncate) { node.data = Buffer.alloc(0); node.mtimeMs = node.ctimeMs = Date.now(); }
      } else {
        if (!facts.create || facts.mustExist) throw fsError('ENOENT', 'open', p);
        if (this.readonly) throw fsError('EROFS', 'open', p);
        if (!r.parent || r.parent.kind !== 'dir') throw fsError('ENOENT', 'open', p);
        node = newNode('file', (mode === undefined ? 0o666 : parseMode(mode)) & ~0o022);
        r.parent.children.set(r.name, node);
        r.parent.mtimeMs = r.parent.ctimeMs = Date.now();
      }
      if (facts.write && this.readonly) throw fsError('EROFS', 'open', p);
      return new VirtualFileHandle(p, f, this._source(node));
    }

    statSync(p, options) {
      const r = this._lookup(p, true, 'stat');
      if (!r.node) {
        if (options && options.throwIfNoEntry === false) return undefined;
        throw fsError('ENOENT', 'stat', p);
      }
      return nodeStats(r.node, options && options.bigint);
    }

    lstatSync(p, options) {
      const r = this._lookup(p, false, 'lstat');
      if (!r.node) {
        if (options && options.throwIfNoEntry === false) return undefined;
        throw fsError('ENOENT', 'lstat', p);
      }
      return nodeStats(r.node, options && options.bigint);
    }

    readdirSync(p, options) {
      const r = this._need(p, true, 'scandir');
      if (r.node.kind !== 'dir') throw fsError('ENOTDIR', 'scandir', p);
      const withFileTypes = options && typeof options === 'object' && options.withFileTypes;
      const recursive = options && typeof options === 'object' && options.recursive;
      const encoding = encodingOf(options);
      const out = [];
      const base = posix.resolve('/', p);
      const visit = (node, rel, parentPath, seen) => {
        const names = [...node.children.keys()].sort();
        for (const name of names) {
          let child = node.children.get(name);
          const relName = rel ? rel + '/' + name : name;
          if (withFileTypes) out.push(direntOf(name, nodeStats(child), parentPath));
          else out.push(encoding === 'buffer' ? Buffer.from(relName) : relName);
          if (recursive && child.kind === 'symlink') {
            try { child = this._lookup(posix.join(parentPath, name), true, 'scandir').node; } catch { child = undefined; }
          }
          if (recursive && child && child.kind === 'dir' && !seen.has(child)) {
            visit(child, relName, posix.join(parentPath, name), new Set(seen).add(child));
          }
        }
      };
      visit(r.node, '', base, new Set([r.node]));
      return out;
    }

    readlinkSync(p, options) {
      const r = this._need(p, false, 'readlink');
      if (r.node.kind !== 'symlink') throw fsError('EINVAL', 'readlink', p);
      return encodeResult(Buffer.from(r.node.target), encodingOf(options) || 'utf8');
    }

    realpathSync(p) {
      const r = this._need(p, true, 'realpath');
      return r.path;
    }

    mkdirSync(p, options) {
      const recursive = options && typeof options === 'object' && options.recursive;
      const mode = typeof options === 'number' ? options : (options && options.mode !== undefined ? parseMode(options.mode) : 0o777);
      if (!recursive) {
        const r = this._lookup(p, false, 'mkdir');
        if (r.node) throw fsError('EEXIST', 'mkdir', p);
        if (!r.parent) throw fsError('ENOENT', 'mkdir', p);
        r.parent.children.set(r.name, newNode('dir', mode & ~0o022));
        r.parent.mtimeMs = r.parent.ctimeMs = Date.now();
        return undefined;
      }
      const parts = posix.resolve('/', p).split('/').filter(Boolean);
      let node = this._root;
      let first;
      const walked = [];
      for (let i = 0; i < parts.length; i++) {
        const name = parts[i];
        walked.push(name);
        let child = node.children.get(name);
        if (child && child.kind === 'symlink') {
          const resolved = this._lookup('/' + walked.join('/'), true, 'mkdir');
          if (!resolved.node) throw fsError('ENOENT', 'mkdir', p);
          child = resolved.node;
        }
        if (!child) {
          child = newNode('dir', mode & ~0o022);
          node.children.set(name, child);
          if (first === undefined) first = '/' + walked.join('/');
        } else if (child.kind !== 'dir') {
          throw fsError(i === parts.length - 1 ? 'EEXIST' : 'ENOTDIR', 'mkdir', p);
        }
        node = child;
      }
      return first;
    }

    rmdirSync(p) {
      if (posix.resolve('/', p) === '/') throw fsError('EBUSY', 'rmdir', p);
      const r = this._need(p, false, 'rmdir');
      if (r.node.kind !== 'dir') throw fsError('ENOTDIR', 'rmdir', p);
      if (r.node.children.size > 0) throw fsError('ENOTEMPTY', 'rmdir', p);
      r.parent.children.delete(r.name);
    }

    unlinkSync(p) {
      const r = this._need(p, false, 'unlink');
      if (r.node.kind === 'dir') throw fsError('EISDIR', 'unlink', p);
      r.parent.children.delete(r.name);
      r.node.nlink = Math.max(0, r.node.nlink - 1);
    }

    renameSync(from, to) {
      if (posix.resolve('/', from) === '/' || posix.resolve('/', to) === '/') throw fsError('EBUSY', 'rename', from, to);
      const a = this._need(from, false, 'rename');
      const b = this._lookup(to, false, 'rename');
      if (!b.parent) throw fsError('ENOENT', 'rename', from, to);
      if (a.node.kind === 'dir') {

        const target = b.path;
        const source = a.path;
        if (target === source) return;
        if (target.startsWith(source + '/')) throw fsError('EINVAL', 'rename', from, to);
        if (b.node && b.node.kind !== 'dir') throw fsError('ENOTDIR', 'rename', from, to);
        if (b.node && b.node.children.size > 0) throw fsError('ENOTEMPTY', 'rename', from, to);
      } else if (b.node && b.node.kind === 'dir') {
        throw fsError('EISDIR', 'rename', from, to);
      }
      if (a.node === b.node) return;
      if (b.node && b.node.kind !== 'dir') b.node.nlink = Math.max(0, b.node.nlink - 1);
      a.parent.children.delete(a.name);
      b.parent.children.set(b.name, a.node);
      a.node.ctimeMs = Date.now();
    }

    linkSync(existing, newPath) {
      const a = this._need(existing, false, 'link');
      if (a.node.kind === 'dir') throw fsError('EINVAL', 'link', existing, newPath);
      const b = this._lookup(newPath, false, 'link');
      if (b.node) throw fsError('EEXIST', 'link', existing, newPath);
      if (!b.parent) throw fsError('ENOENT', 'link', existing, newPath);
      b.parent.children.set(b.name, a.node);
      a.node.nlink++;
    }

    symlinkSync(target, p) {
      const r = this._lookup(p, false, 'symlink');
      if (r.node) throw fsError('EEXIST', 'symlink', target, p);
      if (!r.parent) throw fsError('ENOENT', 'symlink', target, p);
      const node = newNode('symlink', 0o777);
      node.target = target;
      r.parent.children.set(r.name, node);
    }

    chmodSync(p, mode) { applyMeta(this._need(p, true, 'chmod').node, { mode: parseMode(mode) }); }
    lchmodSync(p, mode) { applyMeta(this._need(p, false, 'lchmod').node, { mode: parseMode(mode) }); }
    chownSync(p, uid, gid) { applyMeta(this._need(p, true, 'chown').node, { uid, gid }); }
    lchownSync(p, uid, gid) { applyMeta(this._need(p, false, 'lchown').node, { uid, gid }); }
    utimesSync(p, a, m) { applyMeta(this._need(p, true, 'utime').node, { atimeMs: toMsLenient(a), mtimeMs: toMsLenient(m) }); }
    lutimesSync(p, a, m) { applyMeta(this._need(p, false, 'lutime').node, { atimeMs: toMsLenient(a), mtimeMs: toMsLenient(m) }); }

    _version(p) {
      try {
        const r = this._lookup(p, true, 'watch');
        if (!r.node) return 'missing';
        const n = r.node;
        return `${n.ino}:${n.mtimeMs}:${n.ctimeMs}:${n.kind === 'file' ? n.data.length : n.kind === 'dir' ? [...n.children.keys()].join('/') : n.target}`;
      } catch { return 'missing'; }
    }
  }

  function applyMeta(node, m) {
    if (m.mode !== undefined) node.mode = m.mode;
    if (m.uid !== undefined && m.uid >= 0) node.uid = m.uid;
    if (m.gid !== undefined && m.gid >= 0) node.gid = m.gid;
    if (m.atimeMs !== undefined) node.atimeMs = m.atimeMs;
    if (m.mtimeMs !== undefined) node.mtimeMs = m.mtimeMs;
    node.ctimeMs = Date.now();
  }

  class RealFSProvider extends VirtualProvider {
    constructor(rootPath) {
      super();
      if (typeof rootPath !== 'string') throw invalidArgType('rootPath', 'of type string', rootPath);
      this.rootPath = pathMod.resolve(rootPath);
      adoptProvider(this);
    }
    get supportsSymlinks() { return true; }
    get supportsWatch() { return true; }

    _host(p) {
      const joined = pathMod.join(this.rootPath, posix.resolve('/', p));
      if (joined !== this.rootPath && !joined.startsWith(this.rootPath + pathMod.sep)) return this.rootPath;
      return joined;
    }

    _call(fn, p, dest) {
      try {
        return fn();
      } catch (e) {
        if (e && typeof e === 'object' && typeof e.code === 'string') {
          const hostP = this._host(p);
          for (const k of ['message', 'path', 'dest']) {
            if (typeof e[k] === 'string') {
              e[k] = e[k].split(hostP).join(p);
              if (dest !== undefined) e[k] = e[k].split(this._host(dest)).join(dest);
            }
          }
        }
        throw e;
      }
    }
    _source(fd) {
      return {
        read: () => hostFs().readFileSync(fd),
        write: (buf) => { hostFs().ftruncateSync(fd, 0); hostFs().writeSync(fd, buf, 0, buf.length, 0); },
        stat: (bigint) => hostFs().fstatSync(fd, { bigint }),
        isDirectory: () => hostFs().fstatSync(fd).isDirectory(),
        meta: (m) => {
          if (m.mode !== undefined) hostFs().fchmodSync(fd, m.mode);
          if (m.atimeMs !== undefined) hostFs().futimesSync(fd, m.atimeMs / 1000, m.mtimeMs / 1000);
        },
        close: () => hostFs().closeSync(fd),
      };
    }
    openSync(p, flags = 'r', mode) {
      const f = parseFlags(flags);
      const hostFlags = f === 'W' ? C.O_WRONLY : f === 'R+' ? (C.O_RDWR | C.O_CREAT) : f;
      const fd = this._call(() => hostFs().openSync(this._host(p), hostFlags, mode), p);
      return new RealFileHandle(p, f, this._source(fd), fd);
    }
    statSync(p, options) {
      const s = this._call(() => hostFs().statSync(this._host(p), { ...(options || {}), throwIfNoEntry: true }), p);
      return s;
    }
    lstatSync(p, options) {
      return this._call(() => hostFs().lstatSync(this._host(p), { ...(options || {}), throwIfNoEntry: true }), p);
    }
    readdirSync(p, options) {
      const out = this._call(() => hostFs().readdirSync(this._host(p), options), p);
      if (options && options.withFileTypes) {
        for (const d of out) {
          const parent = d.parentPath || d.path;
          if (typeof parent === 'string') {
            const mapped = '/' + pathMod.relative(this.rootPath, parent).split(pathMod.sep).filter(Boolean).join('/');
            try { d.parentPath = mapped; } catch {}
            try { if ('path' in d) d.path = mapped; } catch {}
          }
        }
      }
      return out;
    }
    readlinkSync(p, options) {
      const target = this._call(() => hostFs().readlinkSync(this._host(p), options), p);
      if (typeof target === 'string' && pathMod.isAbsolute(target) &&
          (target === this.rootPath || target.startsWith(this.rootPath + pathMod.sep))) {
        return '/' + pathMod.relative(this.rootPath, target).split(pathMod.sep).join('/');
      }
      return target;
    }
    realpathSync(p) {
      const host = this._call(() => hostFs().realpathSync(this._host(p)), p);
      if (host !== this.rootPath && !host.startsWith(this.rootPath + pathMod.sep)) {
        throw fsError('EACCES', 'realpath', p);
      }
      return '/' + pathMod.relative(this.rootPath, host).split(pathMod.sep).filter(Boolean).join('/');
    }
    mkdirSync(p, options) {
      const r = this._call(() => hostFs().mkdirSync(this._host(p), options), p);
      if (typeof r === 'string') return '/' + pathMod.relative(this.rootPath, r).split(pathMod.sep).join('/');
      return r;
    }
    rmdirSync(p) { return this._call(() => hostFs().rmdirSync(this._host(p)), p); }
    unlinkSync(p) { return this._call(() => hostFs().unlinkSync(this._host(p)), p); }
    renameSync(a, b) { return this._call(() => hostFs().renameSync(this._host(a), this._host(b)), a, b); }
    linkSync(a, b) { return this._call(() => hostFs().linkSync(this._host(a), this._host(b)), a, b); }
    symlinkSync(target, p, type) {

      if (posix.isAbsolute(target)) throw fsError('EACCES', 'symlink', target, p);
      const resolved = posix.normalize(posix.join(posix.dirname(posix.resolve('/', p)).slice(1) || '.', target));
      if (resolved === '..' || resolved.startsWith('../')) throw fsError('EACCES', 'symlink', target, p);
      const t = target;
      return this._call(() => hostFs().symlinkSync(t, this._host(p), type), p);
    }
    chmodSync(p, mode) { return this._call(() => hostFs().chmodSync(this._host(p), mode), p); }
    chownSync(p, u, g) { return this._call(() => hostFs().chownSync(this._host(p), u, g), p); }
    lchownSync(p, u, g) { return this._call(() => hostFs().lchownSync(this._host(p), u, g), p); }
    utimesSync(p, a, m) { return this._call(() => hostFs().utimesSync(this._host(p), a, m), p); }
    lutimesSync(p, a, m) { return this._call(() => hostFs().lutimesSync(this._host(p), a, m), p); }
    accessSync(p, mode) {
      return this._call(() => (mode === undefined ? hostFs().accessSync(this._host(p)) : hostFs().accessSync(this._host(p), mode)), p);
    }
    existsSync(p) { return hostFs().existsSync(this._host(p)); }
    readFileSync(p, options) { return this._call(() => hostFs().readFileSync(this._host(p), options), p); }
    writeFileSync(p, d, o) { return this._call(() => hostFs().writeFileSync(this._host(p), d, o), p); }
    copyFileSync(a, b, m) { return this._call(() => hostFs().copyFileSync(this._host(a), this._host(b), m), a, b); }
    _version(p) {
      try {
        const s = hostFs().statSync(this._host(p));
        return `${s.ino}:${s.mtimeMs}:${s.ctimeMs}:${s.size}`;
      } catch { return 'missing'; }
    }
  }

  class RealFileHandle extends VirtualFileHandle {
    constructor(path, flags, source, fd) {
      super(path, flags, source);
      this.fd = fd;
    }
    readSync(buffer, offset = 0, length, position) {
      this._live('read');
      if (length === undefined) length = buffer.byteLength - offset;
      const useCurrent = position === null || position === undefined || position === -1;
      return hostFs().readSync(this.fd, buffer, offset, length, useCurrent ? null : position);
    }
    writeSync(buffer, offset = 0, length, position) {
      this._live('write');
      const src = toBuffer(buffer);
      if (length === undefined) length = src.length - offset;
      const useCurrent = position === null || position === undefined || position === -1;
      return hostFs().writeSync(this.fd, src, offset, length, useCurrent ? null : position);
    }
    truncateSync(len = 0) { this._live('ftruncate'); hostFs().ftruncateSync(this.fd, len); }
    readFileSync(options) { this._live('read'); return hostFs().readFileSync(this.fd, options); }
    writeFileSync(data, options) { this._live('write'); hostFs().writeFileSync(this.fd, data, options); }
    syncSync() { this._live('fsync'); hostFs().fsyncSync(this.fd); }
    datasyncSync() { this._live('fdatasync'); hostFs().fdatasyncSync(this.fd); }
    chownSync(uid, gid) { this._live('fchown'); hostFs().fchownSync(this.fd, uid, gid); }
  }

  class ComposableProvider extends VirtualProvider {
    constructor(providers) {
      super();
      if (!Array.isArray(providers)) throw invalidArgType('providers', 'an instance of Array', providers);
      if (providers.length === 0) throw outOfRange('providers.length', '> 0', 0);
      for (let i = 0; i < providers.length; i++) {
        if (!(providers[i] instanceof VirtualProvider)) {
          throw invalidArgType(`providers[${i}]`, 'an instance of VirtualProvider', providers[i]);
        }
      }
      this._layers = providers.slice();
      this._whiteouts = new Set();
      adoptProvider(this);
    }
    get providers() { return this._layers.slice(); }
    get readonly() { return this._layers[0].readonly; }
    get supportsSymlinks() { return this._layers[0].supportsSymlinks; }
    get supportsWatch() { return this._layers.some((l) => l.supportsWatch); }

    _norm(p) { return posix.resolve('/', p); }
    _hidden(p) {
      const n = this._norm(p);
      for (const w of this._whiteouts) if (n === w || n.startsWith(w + '/')) return true;
      return false;
    }

    _layerOf(p) {
      if (this._hidden(p)) return undefined;
      const parts = this._norm(p).split('/').filter(Boolean);
      for (const layer of this._layers) {
        let s;
        try { s = layer.statSync(p, { throwIfNoEntry: false }); } catch (e) {
          if (e.code === 'ENOTDIR') throw e;
          s = undefined;
        }
        if (s !== undefined) return layer;

        let prefix = '';
        for (let i = 0; i < parts.length - 1; i++) {
          prefix += '/' + parts[i];
          let ps;
          try { ps = layer.statSync(prefix, { throwIfNoEntry: false }); } catch { ps = undefined; }
          if (ps && !ps.isDirectory()) throw fsError('ENOTDIR', 'open', p);
        }
      }
      return undefined;
    }
    _top() { return this._layers[0]; }
    _copyUp(p) {
      const top = this._top();
      const n = this._norm(p);
      const parent = posix.dirname(n);
      if (parent !== '/' && !top.existsSync(parent)) top.mkdirSync(parent, { recursive: true });
      if (top.existsSync(n)) return;
      const layer = this._layerOf(n);
      if (layer && layer !== top) {
        const s = layer.statSync(n);
        if (s.isDirectory()) top.mkdirSync(n, { recursive: true });
        else top.writeFileSync(n, layer.readFileSync(n));
      }
    }
    _unhide(p) {
      const n = this._norm(p);
      this._whiteouts.delete(n);
    }

    statSync(p, options) {
      const layer = this._layerOf(p);
      if (!layer) {
        if (options && options.throwIfNoEntry === false) return undefined;
        throw fsError('ENOENT', 'stat', p);
      }
      return layer.statSync(p, options);
    }
    lstatSync(p, options) {
      const layer = this._layerOf(p);
      if (!layer) {
        if (options && options.throwIfNoEntry === false) return undefined;
        throw fsError('ENOENT', 'lstat', p);
      }
      return layer.lstatSync(p, options);
    }
    readlinkSync(p, o) {
      const layer = this._layerOf(p);
      if (!layer) throw fsError('ENOENT', 'readlink', p);
      return layer.readlinkSync(p, o);
    }
    readdirSync(p, options) {
      const n = this._norm(p);
      if (!this._layerOf(n)) throw fsError('ENOENT', 'scandir', p);
      const recursive = options && options.recursive;
      const withFileTypes = options && options.withFileTypes;
      const seen = new Map();
      for (const layer of this._layers) {
        let names;
        try {
          const s = layer.statSync(n, { throwIfNoEntry: false });
          if (!s || !s.isDirectory()) continue;
          names = layer.readdirSync(n, withFileTypes ? { withFileTypes: true } : undefined);
        } catch { continue; }
        for (const e of names) {
          const name = typeof e === 'string' ? e : e.name;
          if (seen.has(name) || this._hidden(posix.join(n, name))) continue;
          seen.set(name, withFileTypes ? new fs.Dirent(name, direntType(e), n) : name);
        }

      }
      const out = [];
      for (const name of [...seen.keys()].sort()) {
        out.push(seen.get(name));
        if (recursive) {
          const child = posix.join(n, name);
          let s;
          try { s = this.statSync(child); } catch { s = undefined; }
          if (s && s.isDirectory()) {
            for (const sub of this.readdirSync(child, options)) {
              out.push(typeof sub === 'string' ? name + '/' + sub : sub);
            }
          }
        }
      }
      return out;
    }
    openSync(p, flags = 'r', mode) {
      const f = parseFlags(flags);
      const facts = flagFacts(f);
      const layer = this._layerOf(p);
      if (layer && facts.exclusive && facts.create) throw fsError('EEXIST', 'open', p);
      if (!facts.write) {
        if (!layer) throw fsError('ENOENT', 'open', p);
        return layer.openSync(p, f, mode);
      }
      if (this.readonly) throw fsError('EROFS', 'open', p);
      if (!layer && facts.mustExist) throw fsError('ENOENT', 'open', p);
      this._copyUp(p);
      this._unhide(p);
      return this._top().openSync(p, f, mode);
    }
    mkdirSync(p, options) {
      if (this._layerOf(p) && !(options && options.recursive)) throw fsError('EEXIST', 'mkdir', p);
      this._unhide(p);
      const parent = posix.dirname(this._norm(p));
      if (parent !== '/' && !this._top().existsSync(parent) && this._layerOf(parent)) this._copyUp(parent);
      return this._top().mkdirSync(p, options);
    }
    unlinkSync(p) {
      const layer = this._layerOf(p);
      if (!layer) throw fsError('ENOENT', 'unlink', p);
      if (layer.statSync(p).isDirectory()) throw fsError('EISDIR', 'unlink', p);
      if (layer === this._top()) this._top().unlinkSync(p);
      if (this._layers.slice(1).some((l) => { try { return l.existsSync(p); } catch { return false; } })) {
        this._whiteouts.add(this._norm(p));
      }
    }
    rmdirSync(p) {
      const layer = this._layerOf(p);
      if (!layer) throw fsError('ENOENT', 'rmdir', p);
      if (this.readdirSync(p).length > 0) throw fsError('ENOTEMPTY', 'rmdir', p);
      if (this._top().existsSync(p)) this._top().rmdirSync(p);
      this._whiteouts.add(this._norm(p));
    }
    renameSync(from, to) {
      const layer = this._layerOf(from);
      if (!layer) throw fsError('ENOENT', 'rename', from, to);
      this._copyUp(from);
      const parent = posix.dirname(this._norm(to));
      if (parent !== '/' && !this._top().existsSync(parent)) this._top().mkdirSync(parent, { recursive: true });
      this._top().renameSync(from, to);
      this._unhide(to);
      if (this._layers.slice(1).some((l) => { try { return l.existsSync(from); } catch { return false; } })) {
        this._whiteouts.add(this._norm(from));
      }
    }
    linkSync(a, b) { this._copyUp(a); return this._top().linkSync(a, b); }
    symlinkSync(t, p, type) { this._unhide(p); return this._top().symlinkSync(t, p, type); }
    chmodSync(p, m) { this._copyUp(p); return this._top().chmodSync(p, m); }
    chownSync(p, u, g) { this._copyUp(p); return this._top().chownSync(p, u, g); }
    lchownSync(p, u, g) { this._copyUp(p); return this._top().lchownSync(p, u, g); }
    utimesSync(p, a, m) { this._copyUp(p); return this._top().utimesSync(p, a, m); }
    lutimesSync(p, a, m) { this._copyUp(p); return this._top().lutimesSync(p, a, m); }
    _version(p) {
      const layer = this._layerOf(p);
      return layer && layer._version ? layer._version(p) : 'missing';
    }
  }

  function direntType(d) {
    if (typeof d === 'string') return C.UV_DIRENT_FILE;
    return d.isDirectory() ? C.UV_DIRENT_DIR : d.isSymbolicLink() ? C.UV_DIRENT_LINK : C.UV_DIRENT_FILE;
  }

  class MountRootProvider extends VirtualProvider {
    get readonly() { return true; }
    _ids() {
      return [...liveMounts.keys()].map((mp) => mp.slice(VFS_ROOT.length + 1)).sort((x, y) => x - y);
    }
    _layer(id) { return liveMounts.get(`${VFS_ROOT}/${id}`); }
    _parts(p) { return posix.resolve('/', p).split('/').filter(Boolean); }
    _kind(p) {
      const parts = this._parts(p);
      if (parts.length === 0) return { root: true };
      const layer = this._layer(parts[0]);
      if (!layer || parts.length > 1) return { missing: true };
      return { layer, id: parts[0] };
    }
    _rootStats(bigint) {
      const now = Date.now();
      return statsFrom({ dev: VFS_DEV, mode: S_IFDIR | 0o555, nlink: 2, uid: 0, gid: 0, rdev: 0,
        blksize: 4096, ino: 0, size: 4096, blocks: 8, atimeMs: now, mtimeMs: now, ctimeMs: now,
        birthtimeMs: now }, bigint);
    }
    statSync(p, options) {
      const k = this._kind(p);
      if (k.root) return this._rootStats(options && options.bigint);
      if (k.missing) {
        if (options && options.throwIfNoEntry === false) return undefined;
        throw fsError('ENOENT', 'stat', p);
      }
      return k.layer.provider.statSync('/', options);
    }
    lstatSync(p, options) {
      const k = this._kind(p);
      if (k.missing) {
        if (options && options.throwIfNoEntry === false) return undefined;
        throw fsError('ENOENT', 'lstat', p);
      }
      return this.statSync(p, options);
    }
    existsSync(p) { return !this._kind(p).missing; }
    readlinkSync(p) {
      if (this._kind(p).missing) throw fsError('ENOENT', 'readlink', p);
      throw fsError('EINVAL', 'readlink', p);
    }
    realpathSync(p) {
      if (this._kind(p).missing) throw fsError('ENOENT', 'realpath', p);
      return posix.resolve('/', p);
    }
    readdirSync(p, options) {
      const k = this._kind(p);
      if (k.missing) throw fsError('ENOENT', 'scandir', p);
      if (!k.root) return k.layer.provider.readdirSync('/', options);
      const withFileTypes = options && options.withFileTypes;
      const encoding = encodingOf(options);
      const out = [];
      for (const id of this._ids()) {
        out.push(withFileTypes ? new fs.Dirent(id, C.UV_DIRENT_DIR, '/') : encoding === 'buffer' ? Buffer.from(id) : id);
        if (options && options.recursive) {
          for (const e of this._layer(id).provider.readdirSync('/', { recursive: true, withFileTypes })) {
            if (withFileTypes) {
              const parent = e.parentPath === '/' ? `/${id}` : `/${id}${e.parentPath}`;
              out.push(new fs.Dirent(e.name, direntType(e), parent));
            } else {
              const rel = `${id}/${typeof e === 'string' ? e : e.toString()}`;
              out.push(encoding === 'buffer' ? Buffer.from(rel) : rel);
            }
          }
        }
      }
      return out;
    }
    openSync(p, flags = 'r') {
      const f = parseFlags(flags);
      const facts = flagFacts(f);
      const k = this._kind(p);
      if (k.missing) {
        if (facts.create) throw fsError('EROFS', 'open', p);
        throw fsError('ENOENT', 'open', p);
      }
      if (facts.write) throw fsError('EROFS', 'open', p);
      throw fsError('EISDIR', 'open', p);
    }

    _mutate(syscall, p, dest) {
      if (this._kind(p).missing && syscall !== 'mkdir' && syscall !== 'symlink' && syscall !== 'open') {
        throw fsError('ENOENT', syscall, p, dest);
      }
      throw fsError('EROFS', syscall, p, dest);
    }
    mkdirSync(p, options) {
      const k = this._kind(p);
      if (!k.missing) {
        if (options && options.recursive) return undefined;
        throw fsError('EEXIST', 'mkdir', p);
      }
      throw fsError('EROFS', 'mkdir', p);
    }
    rmdirSync(p) {
      if (!this._kind(p).missing) throw fsError('EBUSY', 'rmdir', p);
      throw fsError('ENOENT', 'rmdir', p);
    }
    rmSync(p, options) {
      if (this._kind(p).missing) {
        if (options && options.force) return;
        throw fsError('ENOENT', 'rm', p);
      }
      throw fsError('EROFS', 'rm', p);
    }
    unlinkSync(p) { this._mutate('unlink', p); }
    renameSync(a, b) { this._mutate('rename', a, b); }
    linkSync(a, b) { this._mutate('link', a, b); }
    symlinkSync(t, p) { throw fsError('EROFS', 'symlink', t, p); }
    writeFileSync(p) { throw fsError('EROFS', 'open', p); }
    appendFileSync(p) { throw fsError('EROFS', 'open', p); }
    copyFileSync(a, b) { throw fsError('EROFS', 'copyfile', a, b); }
    truncateSync(p) { this._mutate('open', p); }
    mkdtempSync(prefix) { throw fsError('EROFS', 'mkdtemp', prefix); }
    chmodSync(p) { this._mutate('chmod', p); }
    lchmodSync(p) { this._mutate('lchmod', p); }
    chownSync(p) { this._mutate('chown', p); }
    lchownSync(p) { this._mutate('lchown', p); }
    utimesSync(p) { this._mutate('utime', p); }
    lutimesSync(p) { this._mutate('lutime', p); }
    _version() { return this._ids().join(','); }
  }

  class ZipProvider extends VirtualProvider {
    constructor(archive) {
      super();
      if (archive === null || typeof archive !== 'object' || typeof archive.has !== 'function' ||
          typeof archive.get !== 'function' || typeof archive.keys !== 'function') {
        throw invalidArgType('archive', 'an instance of ZipBuffer or ZipFile', archive);
      }
      this._zip = archive;
      adoptProvider(this);
    }
    get readonly() { return !this._zip.writable; }
    get supportsSymlinks() { return false; }
    get supportsWatch() { return false; }
    _name(p) { return posix.resolve('/', p).slice(1); }
    _keys() { return [...this._zip.keys()]; }

    _get(name) { return typeof this._zip.getSync === 'function' ? this._zip.getSync(name) : this._zip.get(name); }
    _delete(name) { return typeof this._zip.deleteSync === 'function' ? this._zip.deleteSync(name) : this._zip.delete(name); }
    _file(name) { return name !== '' && this._zip.has(name) ? this._get(name) : undefined; }
    _isDir(name) {
      if (name === '') return true;
      if (this._zip.has(name + '/')) return true;
      return this._keys().some((k) => k.startsWith(name + '/'));
    }
    _ancestorsAreDirs(name, syscall, p) {
      const parts = name.split('/');
      for (let i = 1; i < parts.length; i++) {
        const prefix = parts.slice(0, i).join('/');
        if (this._file(prefix) && !this._file(prefix).isDirectory) throw fsError('ENOTDIR', syscall, p);
        if (!this._isDir(prefix)) throw fsError('ENOENT', syscall, p);
      }
    }
    _entryStats(entry, bigint) {
      const modified = entry.modified instanceof Date ? entry.modified.getTime() : Date.now();
      return statsFrom({ dev: VFS_DEV, mode: S_IFREG | ((entry.mode || 0o644) & 0o7777), nlink: 1, uid: 0,
        gid: 0, rdev: 0, blksize: 4096, ino: 0, size: entry.size, blocks: Math.ceil(entry.size / 512),
        atimeMs: modified, mtimeMs: modified, ctimeMs: modified, birthtimeMs: modified }, bigint);
    }
    _dirStats(name, bigint) {
      const e = name === '' ? undefined : (this._zip.has(name + '/') ? this._get(name + '/') : undefined);
      const modified = e && e.modified instanceof Date ? e.modified.getTime() : 0;
      return statsFrom({ dev: VFS_DEV, mode: S_IFDIR | ((e && e.mode) || 0o755) & 0o7777 | S_IFDIR, nlink: 1,
        uid: 0, gid: 0, rdev: 0, blksize: 4096, ino: 0, size: 0, blocks: 0, atimeMs: modified,
        mtimeMs: modified, ctimeMs: modified, birthtimeMs: modified }, bigint);
    }
    statSync(p, options) {
      const name = this._name(p);
      this._ancestorsAreDirs(name, 'stat', p);
      const f = this._file(name);
      if (f && !f.isDirectory) return this._entryStats(f, options && options.bigint);
      if (this._isDir(name)) return this._dirStats(name, options && options.bigint);
      if (options && options.throwIfNoEntry === false) return undefined;
      throw fsError('ENOENT', 'stat', p);
    }
    readdirSync(p, options) {
      const name = this._name(p);
      if (this._file(name) && !this._file(name).isDirectory) throw fsError('ENOTDIR', 'scandir', p);
      if (!this._isDir(name)) throw fsError('ENOENT', 'scandir', p);
      const prefix = name === '' ? '' : name + '/';
      const recursive = options && options.recursive;
      const withFileTypes = options && options.withFileTypes;
      const seen = new Map();
      for (const k of this._keys()) {
        if (!k.startsWith(prefix) || k === prefix) continue;
        const rest = k.slice(prefix.length).replace(/\/$/, '');
        const segs = rest.split('/');
        const upto = recursive ? segs.length : 1;
        for (let i = 1; i <= upto; i++) {
          const rel = segs.slice(0, i).join('/');
          const isDir = i < segs.length || k.endsWith('/');
          if (!seen.has(rel)) seen.set(rel, isDir);
          else if (isDir) seen.set(rel, true);
        }
      }
      const out = [];
      for (const rel of [...seen.keys()].sort()) {
        if (withFileTypes) {

          out.push(new fs.Dirent(rel, seen.get(rel) ? C.UV_DIRENT_DIR : C.UV_DIRENT_FILE, posix.join('/', name)));
        } else {
          out.push(encodingOf(options) === 'buffer' ? Buffer.from(rel) : rel);
        }
      }
      return out;
    }
    _source(name, entry) {
      const zip = this._zip;
      let cache;
      let opts = { method: entry ? entry.method : undefined, mode: entry ? entry.mode : undefined };
      return {
        read: () => {
          if (cache === undefined) cache = entry ? Buffer.from(entry.contentSync()) : Buffer.alloc(0);
          return cache;
        },
        write: (buf) => {
          cache = buf;
          const o = {};
          if (opts.method !== undefined) o.method = opts.method === 0 ? 'store' : opts.method === 8 ? 'deflate' : opts.method === 93 ? 'zstd' : undefined;
          if (o.method === undefined) delete o.method;
          if (opts.mode !== undefined) o.mode = opts.mode & 0o7777;
          entry = zip.addSync(name, buf, o);
        },
        stat: (bigint) => (entry ? this._entryStats(entry, bigint) : this._entryStats({ size: cache ? cache.length : 0, mode: 0o644 }, bigint)),
        isDirectory: () => false,
        meta: (m) => { if (m.mode !== undefined) opts.mode = m.mode; },
      };
    }
    openSync(p, flags = 'r', mode) {
      const f = parseFlags(flags);
      const facts = flagFacts(f);
      const name = this._name(p);
      this._ancestorsAreDirs(name, 'open', p);
      const existing = this._file(name);
      if (this._isDir(name) && !(existing && !existing.isDirectory)) throw fsError('EISDIR', 'open', p);
      if (existing) {
        if (facts.exclusive && facts.create) throw fsError('EEXIST', 'open', p);
        if (facts.write && this.readonly) throw fsError('EROFS', 'open', p);
        const h = new VirtualFileHandle(p, f, this._source(name, existing), existing.mode);
        if (facts.truncate) h._source.write(Buffer.alloc(0));
        return h;
      }
      if (!facts.create || facts.mustExist) throw fsError('ENOENT', 'open', p);
      if (this.readonly) throw fsError('EROFS', 'open', p);
      const src = this._source(name, undefined);
      if (mode !== undefined) src.meta({ mode: parseMode(mode) });
      src.write(Buffer.alloc(0));
      return new VirtualFileHandle(p, f, src, mode === undefined ? 0o644 : parseMode(mode));
    }
    mkdirSync(p, options) {
      const name = this._name(p);
      const recursive = options && typeof options === 'object' && options.recursive;
      if (name === '' || this._isDir(name) || this._file(name)) {
        if (recursive && (name === '' || this._isDir(name))) return undefined;
        throw fsError('EEXIST', 'mkdir', p);
      }
      const parts = name.split('/');
      let first;
      for (let i = 1; i <= parts.length; i++) {
        const prefix = parts.slice(0, i).join('/');
        const f = this._file(prefix);
        if (f && !f.isDirectory) throw fsError(i === parts.length ? 'EEXIST' : 'ENOTDIR', 'mkdir', p);
        if (!this._isDir(prefix)) {
          if (i < parts.length && !recursive) throw fsError('ENOENT', 'mkdir', p);
          this._zip.addSync(prefix + '/', Buffer.alloc(0));
          if (first === undefined) first = '/' + prefix;
        }
      }
      return recursive ? first : undefined;
    }
    unlinkSync(p) {
      const name = this._name(p);
      const f = this._file(name);
      if (!f || f.isDirectory) {
        if (this._isDir(name)) throw fsError('EISDIR', 'unlink', p);
        throw fsError('ENOENT', 'unlink', p);
      }
      this._delete(name);
    }
    rmdirSync(p) {
      const name = this._name(p);
      if (name === '') throw fsError('EBUSY', 'rmdir', p);
      if (this._file(name) && !this._file(name).isDirectory) throw fsError('ENOTDIR', 'rmdir', p);
      if (!this._isDir(name)) throw fsError('ENOENT', 'rmdir', p);
      if (this._keys().some((k) => k.startsWith(name + '/') && k !== name + '/')) throw fsError('ENOTEMPTY', 'rmdir', p);
      this._delete(name + '/');
    }
    renameSync(from, to) {
      const a = this._name(from), b = this._name(to);
      if (a === '' || b === '') throw fsError('EBUSY', 'rename', from, to);
      const methodName = (m) => (m === 0 ? 'store' : m === 8 ? 'deflate' : m === 93 ? 'zstd' : undefined);
      const move = (src, dst) => {
        const e = this._get(src);
        const o = { mode: e.mode & 0o7777 };
        if (methodName(e.method)) o.method = methodName(e.method);
        if (e.modified instanceof Date) o.modified = e.modified;
        this._zip.addSync(dst, e.isDirectory ? Buffer.alloc(0) : Buffer.from(e.contentSync()), o);
        this._delete(src);
      };
      this._ancestorsAreDirs(b, 'rename', to);
      const f = this._file(a);
      if (f && !f.isDirectory) {
        if (this._isDir(b)) throw fsError('EISDIR', 'rename', from, to);
        move(a, b);
        return;
      }
      if (!this._isDir(a)) throw fsError('ENOENT', 'rename', from, to);
      if (b.startsWith(a + '/')) throw fsError('EINVAL', 'rename', from, to);
      for (const k of this._keys()) {
        if (k === a + '/' || k.startsWith(a + '/')) move(k, b + k.slice(a.length));
      }
    }
    closeSync() {
      if (typeof this._zip.closeSync === 'function') this._zip.closeSync();
    }
    close() {
      return new Promise((resolve, reject) => {
        try {
          if (typeof this._zip.close === 'function') Promise.resolve(this._zip.close()).then(resolve, reject);
          else { this.closeSync(); resolve(); }
        } catch (e) { reject(e); }
      });
    }
    _version(p) {
      try { const s = this.statSync(p); return `${s.size}:${s.mtimeMs}`; } catch { return 'missing'; }
    }
    [Symbol.dispose]() { this.closeSync(); }
    [Symbol.asyncDispose]() { return this.close(); }
  }

  const liveMounts = new Map();
  const fdTable = new Map();
  let nextFd = FD_BASE;
  let mountCounter = 0;
  let warned = false;

  function hostFs() { return fs[HOST]; }

  class VirtualFileSystem {
    constructor(provider, options) {
      if (provider !== undefined && provider !== null && !(provider instanceof VirtualProvider)) {
        if (typeof provider === 'object' && options === undefined) {
          options = provider;
          provider = undefined;
        } else {
          throw invalidArgType('provider', 'an instance of VirtualProvider', provider);
        }
      }
      if (options !== undefined && (options === null || typeof options !== 'object')) {
        throw invalidArgType('options', 'of type object', options);
      }
      const opts = options || {};
      if (opts.emitExperimentalWarning !== undefined && typeof opts.emitExperimentalWarning !== 'boolean') {
        throw invalidArgType('options.emitExperimentalWarning', 'of type boolean', opts.emitExperimentalWarning);
      }
      this._provider = provider || new MemoryProvider();
      this._options = opts;
      this._mountPoint = null;
      this._watchers = new Set();
      this._fileWatchers = new Map();
      if (!warned && opts.emitExperimentalWarning !== false) {
        warned = true;
        if (typeof process.emitWarning === 'function') {
          process.emitWarning('VirtualFileSystem is an experimental feature and might change at any time', 'ExperimentalWarning');
        }
      }
    }

    get provider() { return this._provider; }
    get readonly() { return this._provider.readonly; }
    get mounted() { return this._mountPoint !== null; }
    get mountPoint() { return this._mountPoint; }
    get mountPointURL() {
      if (this._mountPoint === null) return null;
      const { pathToFileURL } = globalThis.__cruft_vfs_host_url || {};
      return pathToFileURL ? pathToFileURL(this._mountPoint).href : 'file://' + this._mountPoint;
    }

    mount() {
      if (this._mountPoint !== null) throw nodeError(Error, 'ERR_INVALID_STATE', 'Invalid state: VFS is already mounted');

      if (this._mountId === undefined) this._mountId = ++mountCounter;
      this._mountPoint = `${VFS_ROOT}/${this._mountId}`;
      liveMounts.set(this._mountPoint, this);
      this._publish();
      return this._mountPoint;
    }

    _publish() {
      const view = globalThis.__cruft_vfs_view;
      if (!view || this._mountPoint === null || this._mountPoint === VFS_ROOT) return;
      if (this._provider instanceof RealFSProvider) {
        view.host(this._mountPoint, this._provider.rootPath);
        return;
      }
      const provider = this._provider;
      const flat = [];
      const walk = (dir) => {
        let names;
        try { names = provider.readdirSync(dir); } catch { return; }
        for (const name of names) {
          const p = dir === '/' ? '/' + name : dir + '/' + name;
          let st;
          try { st = provider.lstatSync(p); } catch { continue; }
          if (st.isSymbolicLink()) {
            let target = '';
            try { target = provider.readlinkSync(p, { encoding: 'utf8' }); } catch {}
            flat.push(p, 'l', String(target));
          } else if (st.isDirectory()) {
            flat.push(p, 'd', '');
            walk(p);
          } else {
            let bytes;
            try { bytes = provider.readFileSync(p); } catch { continue; }
            flat.push(p, 'f', Buffer.from(bytes).toString('latin1'));
          }
        }
      };
      walk('/');
      view.memory(this._mountPoint, flat);
    }

    unmount() {
      if (this._mountPoint === null) return;
      liveMounts.delete(this._mountPoint);
      for (const [fd, entry] of fdTable) {
        if (entry.vfs === this) {
          fdTable.delete(fd);
          try { entry.handle.closeSync(); } catch {}
        }
      }
      for (const w of this._watchers) w.close();
      this._watchers.clear();
      for (const key of [...this._fileWatchers.keys()]) this.unwatchFile(key);
      if (globalThis.__cruft_vfs_view) globalThis.__cruft_vfs_view.withdraw(this._mountPoint);

      const cache = hostModule('node:module')._cache;
      if (cache && typeof cache === 'object') {
        const prefix = this._mountPoint + '/';
        for (const key of Object.keys(cache)) if (key.startsWith(prefix)) delete cache[key];
      }
      this._mountPoint = null;
    }

    [Symbol.dispose]() { this.unmount(); }

    shouldHandleNormalized(p) {
      if (this._mountPoint === null) return false;
      return p === this._mountPoint || p.startsWith(this._mountPoint + '/');
    }

    _split(p, name) {
      const s = requirePath(p, name);
      const norm = posix.resolve('/', s);
      if (this._mountPoint !== null && (norm === this._mountPoint || norm.startsWith(this._mountPoint + '/'))) {
        return { inner: norm.slice(this._mountPoint.length) || '/', display: s, mounted: true };
      }
      return { inner: norm, display: s, mounted: false };
    }

    _run(fn, ...pairs) {
      try {
        return fn();
      } catch (e) {
        if (e && typeof e === 'object' && typeof e.code === 'string') {
          for (const pr of pairs) {
            if (!pr || pr.inner === pr.display) continue;
            if (e.path === pr.inner) {
              e.path = pr.display;
              if (typeof e.message === 'string') e.message = e.message.split(`'${pr.inner}'`).join(`'${pr.display}'`);
            } else if (e.dest === pr.inner) {
              e.dest = pr.display;
              if (typeof e.message === 'string') e.message = e.message.split(`'${pr.inner}'`).join(`'${pr.display}'`);
            }
          }
        }
        throw e;
      }
    }

    _external(inner, display) {
      if (this._mountPoint === null) return inner;
      if (display && !posix.resolve('/', display).startsWith(this._mountPoint)) return inner;
      return inner === '/' ? this._mountPoint : this._mountPoint + inner;
    }

    existsSync(p) {
      try {
        const sp = this._split(p);
        return !!this._provider.existsSync(sp.inner);
      } catch {
        return false;
      }
    }
    statSync(p, options) {
      const sp = this._split(p);
      return this._run(() => this._provider.statSync(sp.inner, options), sp);
    }
    lstatSync(p, options) {
      const sp = this._split(p);
      return this._run(() => this._provider.lstatSync(sp.inner, options), sp);
    }
    statfsSync(p, options) {
      const sp = this._split(p);
      if (!this._provider.existsSync(sp.inner)) throw fsError('ENOENT', 'statfs', sp.display);
      const v = (n) => (options && options.bigint ? BigInt(n) : n);
      return { type: v(0), bsize: v(4096), blocks: v(0), bfree: v(0), bavail: v(0), files: v(0), ffree: v(0) };
    }
    accessSync(p, mode) {
      const sp = this._split(p);
      return this._run(() => this._provider.accessSync(sp.inner, mode), sp);
    }
    realpathSync(p, options) {
      const sp = this._split(p);
      const real = this._run(() => this._provider.realpathSync(sp.inner), sp);
      return encodeResult(Buffer.from(this._external(real, sp.display)), encodingOf(options) || 'utf8');
    }
    readlinkSync(p, options) {
      const sp = this._split(p);
      const target = this._run(() => this._provider.readlinkSync(sp.inner, { encoding: 'utf8' }), sp);
      const out = sp.mounted && posix.isAbsolute(target) ? this._external(target, sp.display) : target;
      return encodeResult(Buffer.from(out), encodingOf(options) || 'utf8');
    }
    mkdirSync(p, options) {
      const sp = this._split(p);
      const r = this._run(() => this._provider.mkdirSync(sp.inner, options), sp);
      return typeof r === 'string' ? this._external(r, sp.display) : r;
    }
    mkdtempSync(prefix, options) {
      const sp = this._split(prefix, 'prefix');

      if (requirePath(prefix, 'prefix').endsWith('/') && !sp.inner.endsWith('/')) sp.inner += '/';
      const r = this._run(() => this._provider.mkdtempSync(sp.inner), sp);
      return encodeResult(Buffer.from(this._external(r, sp.display)), encodingOf(options) || 'utf8');
    }
    readdirSync(p, options) {
      encodingOf(options);
      const sp = this._split(p);
      const out = this._run(() => this._provider.readdirSync(sp.inner, options), sp);
      if (options && options.withFileTypes && sp.mounted) {
        for (const d of out) {
          const parent = d.parentPath;
          if (typeof parent === 'string') {
            const ext = this._external(parent, sp.display);
            try { d.parentPath = ext; } catch {}
            try { if ('path' in d) d.path = ext; } catch {}
          }
        }
      }
      return out;
    }
    rmdirSync(p) {
      const sp = this._split(p);
      return this._run(() => this._provider.rmdirSync(sp.inner), sp);
    }
    rmSync(p, options) {
      const sp = this._split(p);
      return this._run(() => this._provider.rmSync(sp.inner, options), sp);
    }
    unlinkSync(p) {
      const sp = this._split(p);
      return this._run(() => this._provider.unlinkSync(sp.inner), sp);
    }
    renameSync(a, b) {
      const sa = this._split(a, 'oldPath'), sb = this._split(b, 'newPath');
      return this._run(() => this._provider.renameSync(sa.inner, sb.inner), sa, sb);
    }
    linkSync(a, b) {
      const sa = this._split(a, 'existingPath'), sb = this._split(b, 'newPath');
      return this._run(() => this._provider.linkSync(sa.inner, sb.inner), sa, sb);
    }
    symlinkSync(target, p, type) {
      const t = requirePath(target, 'target');
      const sp = this._split(p);

      let stored = t;
      if (this._mountPoint !== null && (t === this._mountPoint || t.startsWith(this._mountPoint + '/'))) {
        stored = t.slice(this._mountPoint.length) || '/';
      }
      return this._run(() => this._provider.symlinkSync(stored, sp.inner, type), sp);
    }
    copyFileSync(a, b, mode) {
      const sa = this._split(a, 'src'), sb = this._split(b, 'dest');
      return this._run(() => this._provider.copyFileSync(sa.inner, sb.inner, mode), sa, sb);
    }
    truncateSync(p, len) {
      if (typeof p === 'number') return this.ftruncateSync(p, len);
      const sp = this._split(p);
      return this._run(() => this._provider.truncateSync(sp.inner, len), sp);
    }
    chmodSync(p, mode) { const sp = this._split(p); return this._run(() => this._provider.chmodSync(sp.inner, mode), sp); }
    lchmodSync(p, mode) { const sp = this._split(p); return this._run(() => this._provider.lchmodSync(sp.inner, mode), sp); }
    chownSync(p, u, g) { const sp = this._split(p); return this._run(() => this._provider.chownSync(sp.inner, u, g), sp); }
    lchownSync(p, u, g) { const sp = this._split(p); return this._run(() => this._provider.lchownSync(sp.inner, u, g), sp); }
    utimesSync(p, a, m) { const sp = this._split(p); return this._run(() => this._provider.utimesSync(sp.inner, a, m), sp); }
    lutimesSync(p, a, m) { const sp = this._split(p); return this._run(() => this._provider.lutimesSync(sp.inner, a, m), sp); }

    readFileSync(p, options) {
      if (typeof p === 'number') {
        const out = this._fdEntry(p, 'read').handle.readFileSync();
        return encodeResult(out, encodingOf(options));
      }
      const sp = this._split(p);
      return this._run(() => this._provider.readFileSync(sp.inner, options), sp);
    }
    writeFileSync(p, data, options) {
      if (typeof p === 'number') {
        this._fdEntry(p, 'write').handle.writeFileSync(data, typeof options === 'string' ? { encoding: options } : options);
        return undefined;
      }
      const sp = this._split(p);
      return this._run(() => this._provider.writeFileSync(sp.inner, data, options), sp);
    }
    appendFileSync(p, data, options) {
      const opts = typeof options === 'string' ? { encoding: options } : { ...(options || {}) };
      opts.flag = opts.flag || 'a';
      return this.writeFileSync(p, data, opts);
    }

    openSync(p, flags, mode) {
      const sp = this._split(p);
      const handle = this._run(() => this._provider.openSync(sp.inner, flags === undefined ? 'r' : flags, mode), sp);
      const fd = nextFd++;
      fdTable.set(fd, { vfs: this, handle, path: sp.display });
      return fd;
    }
    _fdEntry(fd, syscall) {
      const entry = fdTable.get(fd);
      if (!entry || entry.handle.closed) throw fsError('EBADF', syscall);
      return entry;
    }
    closeSync(fd) {
      const entry = this._fdEntry(fd, 'close');
      fdTable.delete(fd);
      entry.handle.closeSync();
    }
    fstatSync(fd, options) { return this._fdEntry(fd, 'fstat').handle.statSync(options); }
    readSync(fd, buffer, offsetOrOptions, length, position) {
      const h = this._fdEntry(fd, 'read').handle;
      let offset = offsetOrOptions;
      if (offsetOrOptions && typeof offsetOrOptions === 'object' && !ArrayBuffer.isView(offsetOrOptions)) {
        ({ offset = 0, length = buffer.byteLength - offset, position = null } = offsetOrOptions);
      }
      return h.readSync(buffer, offset === undefined ? 0 : offset, length, position);
    }
    writeSync(fd, data, offsetOrPosition, lengthOrEncoding, position) {
      const h = this._fdEntry(fd, 'write').handle;
      if (typeof data === 'string') {
        const buf = Buffer.from(data, typeof lengthOrEncoding === 'string' ? lengthOrEncoding : 'utf8');
        return h.writeSync(buf, 0, buf.length, typeof offsetOrPosition === 'number' ? offsetOrPosition : null);
      }
      let offset = 0, length, pos = position;
      if (offsetOrPosition && typeof offsetOrPosition === 'object') {
        ({ offset = 0, length, position: pos = null } = offsetOrPosition);
      } else {
        offset = offsetOrPosition === undefined || offsetOrPosition === null ? 0 : offsetOrPosition;
        length = lengthOrEncoding;
      }
      return h.writeSync(data, offset, length, pos);
    }
    readvSync(fd, buffers, position) {
      let total = 0;
      let pos = typeof position === 'number' ? position : null;
      for (const b of buffers) {
        const n = this.readSync(fd, b, 0, b.byteLength, pos);
        total += n;
        if (pos !== null) pos += n;
        if (n < b.byteLength) break;
      }
      return total;
    }
    writevSync(fd, buffers, position) {
      let total = 0;
      let pos = typeof position === 'number' ? position : null;
      for (const b of buffers) {
        const n = this.writeSync(fd, b, 0, b.byteLength, pos);
        total += n;
        if (pos !== null) pos += n;
      }
      return total;
    }
    ftruncateSync(fd, len) { this._fdEntry(fd, 'ftruncate').handle.truncateSync(len); }
    fchmodSync(fd, mode) { this._fdEntry(fd, 'fchmod').handle.chmodSync(mode); }
    fchownSync(fd, uid, gid) { this._fdEntry(fd, 'fchown').handle.chownSync(uid, gid); }
    fsyncSync(fd) { this._fdEntry(fd, 'fsync').handle.syncSync(); }
    fdatasyncSync(fd) { this._fdEntry(fd, 'fdatasync').handle.datasyncSync(); }
    futimesSync(fd, a, m) { this._fdEntry(fd, 'futime').handle.utimesSync(a, m); }

    opendirSync(p, options) {
      const entries = this.readdirSync(p, { ...(options && typeof options === 'object' ? options : {}), withFileTypes: true });
      return makeDir(requirePath(p), entries);
    }

    openAsBlobSync(p, options) {
      const sp = this._split(p);
      this._run(() => this._provider.statSync(sp.inner), { inner: sp.inner, display: sp.display });
      const data = this.readFileSync(p);
      const type = options && options.type ? options.type : '';
      return new Blob([data], { type });
    }
    openAsBlob(p, options) {
      try { return Promise.resolve(this.openAsBlobSync(p, options)); } catch (e) { return Promise.reject(e); }
    }

    createReadStream(p, options) {
      const opts = typeof options === 'string' ? { encoding: options } : (options || {});
      if (opts.start !== undefined && (typeof opts.start !== 'number' || opts.start < 0)) {
        throw outOfRange('start', '>= 0 && <= 9007199254740991', opts.start);
      }
      if (opts.end !== undefined && opts.end !== Infinity && (typeof opts.end !== 'number' || opts.end < 0)) {
        throw outOfRange('end', '>= 0 && <= 9007199254740991', opts.end);
      }
      if (opts.start !== undefined && opts.end !== undefined && opts.start > opts.end) {
        throw outOfRange('start', `<= "end" (here: ${opts.end})`, opts.start);
      }
      const self = this;
      const { Readable } = lazyStream();
      const start = opts.start || 0;
      const end = opts.end === undefined ? Infinity : opts.end + 1;
      const hwm = opts.highWaterMark || 64 * 1024;
      let fd = typeof opts.fd === 'number' ? opts.fd : (opts.fd && typeof opts.fd === 'object' ? opts.fd.fd : undefined);
      let pos = start;
      let opened = fd !== undefined;
      const rs = new Readable({
        autoDestroy: opts.autoClose !== false,
        highWaterMark: hwm,
        encoding: opts.encoding,
        signal: opts.signal,
        construct(cb) {
          if (opened) {
            rs.pending = false;
            process.nextTick(() => { rs.emit('open', fd); rs.emit('ready'); });
            cb();
            return;
          }
          try {
            fd = self.openSync(p, opts.flags || 'r');
            opened = true;
            rs.pending = false;
            process.nextTick(() => { rs.emit('open', fd); rs.emit('ready'); });
            cb();
          } catch (e) { cb(e); }
        },

        read() {
          for (;;) {
            const h = fdTable.get(fd);
            if (!h) { this.destroy(fsError('EBADF', 'read')); return; }
            const want = Math.min(hwm, end - pos);
            if (want <= 0) { this.push(null); return; }
            const buf = Buffer.alloc(want);
            let n;
            try { n = h.handle.readSync(buf, 0, want, pos); } catch (e) { this.destroy(e); return; }
            if (n === 0) { this.push(null); return; }
            pos += n;
            rs.bytesRead += n;
            this.push(n === want ? buf : buf.subarray(0, n));
          }
        },
        destroy(err, cb) {
          if (fd !== undefined && opts.autoClose !== false && fdTable.has(fd)) {
            try { self.closeSync(fd); } catch {}
          }
          cb(err);
        },
      });
      rs.path = typeof p === 'string' || Buffer.isBuffer(p) ? toPathString(p) : p === null ? undefined : toPathString(p);
      rs.fd = fd === undefined ? null : fd;
      rs.bytesRead = 0;
      rs.pending = fd === undefined;
      rs.start = opts.start;
      rs.end = opts.end === undefined ? Infinity : opts.end;
      rs.flags = opts.flags || 'r';
      rs.mode = opts.mode === undefined ? 0o666 : opts.mode;
      rs.autoClose = opts.autoClose !== false;
      rs.close = function (cb) { if (cb) this.once('close', cb); this.destroy(); };
      rs.once('open', (f) => { rs.fd = f; });
      return rs;
    }

    createWriteStream(p, options) {
      const opts = typeof options === 'string' ? { encoding: options } : (options || {});
      if (opts.start !== undefined && (typeof opts.start !== 'number' || opts.start < 0)) {
        throw outOfRange('start', '>= 0 && <= 9007199254740991', opts.start);
      }
      const self = this;
      const { Writable } = lazyStream();
      let fd = typeof opts.fd === 'number' ? opts.fd : (opts.fd && typeof opts.fd === 'object' ? opts.fd.fd : undefined);
      let pos = opts.start;
      const ws = new Writable({
        decodeStrings: true,
        signal: opts.signal,
        construct(cb) {
          if (fd !== undefined) { cb(); return; }
          try {
            fd = self.openSync(p, opts.flags || 'w', opts.mode);
            ws.pending = false;
            ws.fd = fd;
            process.nextTick(() => { ws.emit('open', fd); ws.emit('ready'); });
            cb();
          } catch (e) { cb(e); }
        },
        write(chunk, encoding, cb) {
          try {
            const entry = self._fdEntry(fd, 'write');
            const buf = toBuffer(chunk, encoding);
            const n = entry.handle.writeSync(buf, 0, buf.length, pos === undefined ? null : pos);
            if (pos !== undefined) pos += n;
            ws.bytesWritten += n;
            cb();
          } catch (e) { cb(e); }
        },
        final(cb) { cb(); },
        destroy(err, cb) {
          if (fd !== undefined && opts.autoClose !== false && fdTable.has(fd)) {
            try { self.closeSync(fd); } catch {}
          }
          cb(err);
        },
      });
      ws.path = toPathString(p);
      ws.fd = fd === undefined ? null : fd;
      ws.bytesWritten = 0;
      ws.pending = fd === undefined;
      ws.start = opts.start;
      ws.flags = opts.flags || 'w';
      ws.mode = opts.mode === undefined ? 0o666 : opts.mode;
      ws.autoClose = opts.autoClose !== false;
      ws.close = function (cb) { if (cb) this.once('close', cb); this.end(); };
      return ws;
    }

    watch(p, options, listener) {
      if (typeof options === 'function') { listener = options; options = {}; }
      if (typeof options === 'string') options = { encoding: options };
      options = options || {};
      const sp = this._split(p);
      const watcher = new EventEmitter();
      const self = this;
      const encode = (n) => (options.encoding === 'buffer' ? Buffer.from(n) : n);

      const snapshot = () => {
        const map = new Map();
        let st;
        try { st = self._provider.statSync(sp.inner); } catch { return { dir: false, map, self: 'missing' }; }
        if (!st.isDirectory()) return { dir: false, map, self: self._version(sp.inner) };
        const walk = (dirInner, rel) => {
          let names;
          try { names = self._provider.readdirSync(dirInner); } catch { return; }
          for (const n of names) {
            const childInner = posix.join(dirInner, n);
            const relName = rel ? rel + '/' + n : n;
            map.set(relName, self._version(childInner));
            if (options.recursive) {
              let cs;
              try { cs = self._provider.statSync(childInner); } catch { cs = undefined; }
              if (cs && cs.isDirectory()) walk(childInner, relName);
            }
          }
        };
        walk(sp.inner, '');
        return { dir: true, map, self: 'dir' };
      };
      let last = snapshot();
      let closed = false;
      const timer = setInterval(() => {
        const now = snapshot();
        if (!now.dir && !last.dir) {
          if (now.self !== last.self) {
            const kind = now.self === 'missing' || last.self === 'missing' ? 'rename' : 'change';
            watcher.emit('change', kind, encode(posix.basename(sp.inner)));
          }
        } else {
          for (const [n, v] of now.map) {
            if (!last.map.has(n)) watcher.emit('change', 'rename', encode(n));
            else if (last.map.get(n) !== v) watcher.emit('change', 'change', encode(n));
          }
          for (const n of last.map.keys()) if (!now.map.has(n)) watcher.emit('change', 'rename', encode(n));
        }
        last = now;
      }, options.interval || 50);
      if (options.persistent === false && timer.unref) timer.unref();
      if (listener) watcher.on('change', listener);
      watcher.close = () => {
        if (closed) return;
        closed = true;
        clearInterval(timer);
        self._watchers.delete(watcher);
        process.nextTick(() => watcher.emit('close'));
      };
      watcher.ref = () => { if (timer.ref) timer.ref(); return watcher; };
      watcher.unref = () => { if (timer.unref) timer.unref(); return watcher; };
      if (options.signal) {
        if (options.signal.aborted) process.nextTick(() => watcher.close());
        else options.signal.addEventListener('abort', () => watcher.close(), { once: true });
      }
      this._watchers.add(watcher);
      return watcher;
    }

    _version(inner) {
      return this._provider._version ? this._provider._version(inner) : 'missing';
    }

    watchFile(p, options, listener) {
      if (typeof options === 'function') { listener = options; options = {}; }
      options = options || {};
      const self = this;
      const key = requirePath(p);
      const bigint = !!options.bigint;
      const snap = () => self.statSync(p, { throwIfNoEntry: false, bigint }) || emptyStats(bigint);
      let entry = this._fileWatchers.get(key);
      if (!entry) {
        let prev = snap();
        const listeners = new Set();
        const timer = setInterval(() => {
          const cur = snap();
          if (cur.mtimeMs !== prev.mtimeMs || cur.size !== prev.size || cur.ino !== prev.ino) {
            const old = prev;
            prev = cur;
            for (const l of listeners) l(cur, old);
          }
        }, options.interval || 50);
        if (options.persistent === false && timer.unref) timer.unref();
        const watcher = new EventEmitter();
        watcher.ref = () => { if (timer.ref) timer.ref(); return watcher; };
        watcher.unref = () => { if (timer.unref) timer.unref(); return watcher; };
        entry = { timer, listeners, watcher };
        this._fileWatchers.set(key, entry);
      }
      if (listener) entry.listeners.add(listener);
      return entry.watcher;
    }

    unwatchFile(p, listener) {
      const key = requirePath(p);
      const entry = this._fileWatchers.get(key);
      if (!entry) return;
      if (listener) entry.listeners.delete(listener);
      else entry.listeners.clear();
      if (entry.listeners.size === 0) {
        clearInterval(entry.timer);
        this._fileWatchers.delete(key);
      }
    }
  }

  function makeDir(path, entries) {
    let index = 0;
    let closed = false;
    const closedError = () => nodeError(Error, 'ERR_DIR_CLOSED', 'Directory handle was closed');
    const dir = Object.create(fs.Dir ? fs.Dir.prototype : Object.prototype);
    Object.defineProperty(dir, 'path', { value: path, enumerable: true });
    Object.assign(dir, {
      readSync() {
        if (closed) throw closedError();
        return index < entries.length ? entries[index++] : null;
      },
      read(cb) {
        let value, err = null;
        try { value = dir.readSync(); } catch (e) { err = e; }
        if (typeof cb === 'function') { process.nextTick(cb, err, value); return undefined; }
        return err ? Promise.reject(err) : Promise.resolve(value);
      },
      closeSync() {
        if (closed) throw closedError();
        closed = true;
      },
      close(cb) {
        let err = null;
        try { dir.closeSync(); } catch (e) { err = e; }
        if (typeof cb === 'function') { process.nextTick(cb, err); return undefined; }
        return err ? Promise.reject(err) : Promise.resolve();
      },
      entries() {
        return (async function* () {
          if (closed) throw closedError();
          let e;
          while ((e = dir.readSync()) !== null) yield e;
          closed = true;
        })();
      },
      [Symbol.asyncIterator]() { return dir.entries(); },
      [Symbol.dispose]() { if (!closed) closed = true; },
      [Symbol.asyncDispose]() { if (!closed) closed = true; return Promise.resolve(); },
    });
    return dir;
  }

  for (const name of ['writeFileSync', 'appendFileSync', 'mkdirSync', 'mkdtempSync', 'rmSync', 'rmdirSync',
    'unlinkSync', 'renameSync', 'linkSync', 'symlinkSync', 'copyFileSync', 'truncateSync', 'ftruncateSync',
    'writeSync', 'writevSync', 'closeSync']) {
    const impl = VirtualFileSystem.prototype[name];
    VirtualFileSystem.prototype[name] = function (...args) {
      const result = impl.apply(this, args);
      if (this._mountPoint !== null && this._mountPoint !== VFS_ROOT) this._publish();
      return result;
    };
  }

  const SYNC_OPS = [
    'access', 'appendFile', 'chmod', 'chown', 'close', 'copyFile', 'fchmod', 'fchown',
    'fdatasync', 'fstat', 'fsync', 'ftruncate', 'futimes', 'lchmod', 'lchown', 'link',
    'lstat', 'lutimes', 'mkdir', 'mkdtemp', 'open', 'opendir', 'read', 'readFile',
    'readdir', 'readlink', 'realpath', 'rename', 'rm', 'rmdir', 'stat', 'statfs',
    'symlink', 'truncate', 'unlink', 'utimes', 'write', 'writeFile', 'readv', 'writev',
  ];
  for (const op of SYNC_OPS) {
    const sync = op + 'Sync';
    if (Object.prototype.hasOwnProperty.call(VirtualFileSystem.prototype, op)) continue;
    VirtualFileSystem.prototype[op] = function (...args) {
      const cb = args.length > 0 && typeof args[args.length - 1] === 'function' ? args.pop() : undefined;
      let result, err = null;
      try { result = this[sync](...args); } catch (e) { err = e; }
      if (!cb) return undefined;
      if (err) { process.nextTick(cb, err); return undefined; }
      if (op === 'read' || op === 'write' || op === 'readv' || op === 'writev') {
        process.nextTick(cb, null, result, args[1]);
      } else {
        process.nextTick(cb, null, result);
      }
      return undefined;
    };
  }
  VirtualFileSystem.prototype.exists = function (p, cb) {
    const v = this.existsSync(p);
    if (typeof cb === 'function') process.nextTick(cb, v);
  };

  class FileHandle extends EventEmitter {
    constructor(vfs, fd) {
      super();
      this._vfs = vfs;
      this._fd = fd;
    }
    get fd() { return this._fd; }
    _call(fn) {
      return new Promise((resolve, reject) => {
        try { resolve(fn()); } catch (e) { reject(e); }
      });
    }
    readFile(options) { return this._call(() => this._vfs.readFileSync(this._fd, options)); }
    writeFile(data, options) { return this._call(() => this._vfs.writeFileSync(this._fd, data, options)); }
    appendFile(data, options) { return this._call(() => this._vfs.writeFileSync(this._fd, data, options)); }
    stat(options) { return this._call(() => this._vfs.fstatSync(this._fd, options)); }
    truncate(len) { return this._call(() => this._vfs.ftruncateSync(this._fd, len)); }
    read(buffer, offset, length, position) {
      return this._call(() => {
        if (buffer === undefined || (buffer && !ArrayBuffer.isView(buffer) && typeof buffer === 'object')) {
          const o = buffer || {};
          buffer = o.buffer || Buffer.alloc(16384);
          offset = o.offset; length = o.length; position = o.position;
        }
        const bytesRead = this._vfs.readSync(this._fd, buffer, offset, length, position);
        return { bytesRead, buffer };
      });
    }
    write(data, ...rest) {
      return this._call(() => ({ bytesWritten: this._vfs.writeSync(this._fd, data, ...rest), buffer: data }));
    }
    readv(buffers, position) {
      return this._call(() => ({ bytesRead: this._vfs.readvSync(this._fd, buffers, position), buffers }));
    }
    writev(buffers, position) {
      return this._call(() => ({ bytesWritten: this._vfs.writevSync(this._fd, buffers, position), buffers }));
    }
    chmod(mode) { return this._call(() => this._vfs.fchmodSync(this._fd, mode)); }
    chown(uid, gid) { return this._call(() => this._vfs.fchownSync(this._fd, uid, gid)); }
    utimes(a, m) { return this._call(() => this._vfs.futimesSync(this._fd, a, m)); }
    sync() { return this._call(() => this._vfs.fsyncSync(this._fd)); }
    datasync() { return this._call(() => this._vfs.fdatasyncSync(this._fd)); }
    close() {
      return this._call(() => {
        if (this._fd !== -1 && fdTable.has(this._fd)) this._vfs.closeSync(this._fd);
        this._fd = -1;
        this.emit('close');
      });
    }
    readableWebStream() {
      const self = this;
      return new ReadableStream({
        async pull(controller) {
          const { bytesRead, buffer } = await self.read(Buffer.alloc(16384), 0, 16384, null);
          if (bytesRead === 0) controller.close();
          else controller.enqueue(new Uint8Array(buffer.buffer, buffer.byteOffset, bytesRead));
        },
      });
    }
    async *readLines() {
      const text = await this.readFile('utf8');
      for (const line of text.split(/\r?\n/)) yield line;
    }
    createReadStream(options) { return this._vfs.createReadStream(null, { ...(options || {}), fd: this._fd }); }
    createWriteStream(options) { return this._vfs.createWriteStream(null, { ...(options || {}), fd: this._fd }); }
    [Symbol.asyncDispose]() { return this.close(); }
  }

  function promiseApi(vfs) {
    const api = {};
    const lower = (fn) => (...args) => new Promise((resolve, reject) => {
      try {
        const r = fn(...args);
        setImmediate(resolve, r);
      } catch (e) {
        setImmediate(reject, e);
      }
    });
    for (const op of SYNC_OPS) {
      if (op === 'close' || op === 'fstat' || op === 'read' || op === 'write' || op === 'readv' ||
          op === 'writev' || op.startsWith('f')) continue;
      api[op] = lower((...args) => vfs[op + 'Sync'](...args));
    }
    api.open = lower((p, flags, mode) => vfs.openSync(p, flags, mode));
    api.opendir = lower((p, o) => vfs.opendirSync(p, o));
    api.watch = (p, options) => watchIterator(vfs, p, options);
    api.constants = C;
    return api;
  }

  function watchIterator(vfs, p, options) {
    options = options || {};
    const queue = [];
    const waiters = [];
    let done = false;
    let failure;
    const watcher = vfs.watch(p, { ...options, signal: undefined }, (eventType, filename) => {
      const ev = { eventType, filename };
      if (waiters.length) waiters.shift().resolve({ value: ev, done: false });
      else queue.push(ev);
    });
    const finish = (err) => {
      if (done) return;
      done = true;
      failure = err;
      watcher.close();
      while (waiters.length) {
        const w = waiters.shift();
        if (err) w.reject(err); else w.resolve({ value: undefined, done: true });
      }
    };
    if (options.signal) {
      const abortErr = () => {
        const e = new Error('The operation was aborted');
        e.name = 'AbortError';
        e.code = 'ABORT_ERR';
        e.cause = options.signal.reason;
        return e;
      };
      if (options.signal.aborted) finish();
      else options.signal.addEventListener('abort', () => finish(abortErr()), { once: true });
    }
    return {
      next() {
        if (queue.length) return Promise.resolve({ value: queue.shift(), done: false });
        if (done) return failure ? Promise.reject(failure) : Promise.resolve({ value: undefined, done: true });
        return new Promise((resolve, reject) => waiters.push({ resolve, reject }));
      },
      return() { finish(); return Promise.resolve({ value: undefined, done: true }); },
      throw() { finish(); return Promise.resolve({ value: undefined, done: true }); },
      [Symbol.asyncIterator]() { return this; },
    };
  }

  Object.defineProperty(VirtualFileSystem.prototype, 'promises', {
    get() {
      if (!this._promises) this._promises = promiseApi(this);
      return this._promises;
    },
    configurable: true,
  });

  const HOST = Symbol('cruft.vfs.host');
  fs[HOST] = {};

  function ownerOfPath(p) {
    if (liveMounts.size === 0) return undefined;
    const s = toPathString(p);
    if (typeof s !== 'string' || !s.startsWith(VFS_ROOT)) return undefined;

    if (s.includes('\u0000')) {
      throw nodeError(TypeError, 'ERR_INVALID_ARG_VALUE',
        `The argument 'path' must be a string, Uint8Array, or URL without null bytes. Received ${JSON.stringify(s)}`);
    }
    const norm = posix.resolve('/', s);
    for (const [mp, vfs] of liveMounts) {
      if (norm === mp || norm.startsWith(mp + '/')) return vfs;
    }

    if (norm === VFS_ROOT || norm.startsWith(VFS_ROOT + '/')) return mountRoot();
    return undefined;
  }

  let rootVfs;
  function mountRoot() {
    if (!rootVfs) {
      rootVfs = new VirtualFileSystem(new MountRootProvider(), { emitExperimentalWarning: false });
      rootVfs._mountPoint = VFS_ROOT;
    }
    return rootVfs;
  }

  function ownerOfFd(fd) {
    if (fd && typeof fd === 'object' && fd instanceof FileHandle) fd = fd.fd;
    if (typeof fd !== 'number' || fd < FD_BASE) return undefined;
    const entry = fdTable.get(fd);
    return entry ? entry.vfs : undefined;
  }

  const PATH_OPS = [
    'access', 'chmod', 'chown', 'copyFile', 'exists', 'lchmod', 'lchown',
    'link', 'lstat', 'lutimes', 'mkdir', 'mkdtemp', 'open', 'opendir', 'readdir',
    'readlink', 'realpath', 'rename', 'rm', 'rmdir', 'stat', 'statfs', 'unlink',
    'utimes', 'createReadStream', 'createWriteStream', 'watch', 'watchFile',
    'unwatchFile', 'openAsBlob',
  ];
  const FD_OR_PATH_OPS = ['readFile', 'writeFile', 'appendFile', 'truncate'];
  const FD_OPS = [
    'close', 'fchmod', 'fchown', 'fdatasync', 'fstat', 'fsync', 'ftruncate', 'futimes',
    'read', 'write', 'readv', 'writev',
  ];

  const EXDEV_OPS = new Set(['rename', 'link', 'copyFile']);

  function chooseTwoPath(op) {
    return (args) => {
      const a = ownerOfPath(args[0]);
      const b = ownerOfPath(args[1]);
      if (EXDEV_OPS.has(op) && (a || b) && a !== b) {
        throw fsError('EXDEV', op, toPathString(args[0]), toPathString(args[1]));
      }
      return a || b;
    };
  }

  function boundaryCheck(op, name, args, vfs) {
    if (op === 'utimes' || op === 'lutimes' || op === 'futimes') {
      toMs(args[1], 'atime');
      toMs(args[2], 'mtime');
    }
    if (name === 'watch' && !vfs.existsSync(args[0])) {
      throw fsError('ENOENT', 'watch', toPathString(args[0]));
    }
  }

  function wrap(target, name, choose) {
    const original = target[name];
    if (typeof original !== 'function') return;
    if (!fs[HOST][name]) fs[HOST][name] = original.bind(target);
    const op = name.replace(/Sync$/, '');
    const wrapped = function (...args) {
      let vfs;
      try {
        vfs = choose(args);
      } catch (e) {

        const cb = typeof args[args.length - 1] === 'function' && !name.endsWith('Sync') ? args[args.length - 1] : undefined;
        if (cb && e.code === 'EXDEV') { process.nextTick(cb, e); return undefined; }
        throw e;
      }
      if (vfs) {
        if (typeof vfs[name] !== 'function') return original.apply(this, args);
        boundaryCheck(op, name, args, vfs);
        return vfs[name](...args);
      }
      return original.apply(this, args);
    };
    Object.defineProperty(wrapped, 'name', { value: name });
    for (const key of Object.getOwnPropertySymbols(original)) {
      try { wrapped[key] = original[key]; } catch {}
    }
    if (original.native) wrapped.native = original.native;
    target[name] = wrapped;
  }

  function installDispatch() {
    const byPath = (args) => ownerOfPath(args[0]);
    const byFd = (args) => ownerOfFd(args[0]);
    const byFdOrPath = (args) => ownerOfFd(args[0]) || ownerOfPath(args[0]);
    const bySecond = (args) => ownerOfPath(args[1]);
    for (const op of PATH_OPS) {
      const choose = op === 'rename' || op === 'link' || op === 'copyFile' ? chooseTwoPath(op) : byPath;
      wrap(fs, op, choose);
      wrap(fs, op + 'Sync', choose);
    }
    for (const op of FD_OR_PATH_OPS) {
      wrap(fs, op, byFdOrPath);
      wrap(fs, op + 'Sync', byFdOrPath);
    }
    for (const op of FD_OPS) {
      wrap(fs, op, byFd);
      wrap(fs, op + 'Sync', byFd);
    }
    wrap(fs, 'symlink', bySecond);
    wrap(fs, 'symlinkSync', bySecond);
    wrap(fs, 'openAsBlobSync', byPath);
    if (fs.realpathSync && fs.realpathSync.native) {
      const nat = fs.realpathSync.native;
      fs.realpathSync.native = function (p, o) {
        const v = ownerOfPath(p);
        return v ? v.realpathSync(p, o) : nat.call(this, p, o);
      };
    }
    for (const target of [fsp, fs.promises].filter(Boolean)) {
      if (target.__cruft_vfs_wrapped) continue;
      Object.defineProperty(target, '__cruft_vfs_wrapped', { value: true });
      for (const op of [...SYNC_OPS, 'opendir', 'watch']) {
        const original = target[op];
        if (typeof original !== 'function') continue;
        const choose = op === 'symlink' ? bySecond
          : op === 'rename' || op === 'link' || op === 'copyFile' ? chooseTwoPath(op) : byPath;
        target[op] = function (...args) {
          let vfs;
          try { vfs = choose(args); } catch (e) { return Promise.reject(e); }
          if (vfs && op === 'watch') {
            const missing = !vfs.existsSync(args[0]);
            if (missing) return Promise.reject(fsError('ENOENT', 'watch', toPathString(args[0])));
          }
          if (vfs && typeof vfs.promises[op] === 'function') {
            const r = vfs.promises[op](...args);

            return op === 'open' ? r.then((fd) => new FileHandle(vfs, fd)) : r;
          }
          return original.apply(this, args);
        };
      }
    }
  }
  installDispatch();

  const providers = new Map();
  function create(provider, options) {
    return new VirtualFileSystem(provider, options);
  }

  function registerProvider(spec, maybeSpec) {
    if (typeof spec === 'string' && maybeSpec && typeof maybeSpec === 'object') spec = { name: spec, ...maybeSpec };
    if (spec === null || typeof spec !== 'object') throw invalidArgType('provider', 'of type object', spec);
    if (typeof spec.name !== 'string') throw invalidArgType('provider.name', 'of type string', spec.name);
    if (typeof spec.canHandle !== 'function') throw invalidArgType('provider.canHandle', 'of type function', spec.canHandle);
    if (typeof spec.create !== 'function') throw invalidArgType('provider.create', 'of type function', spec.create);
    providers.set(spec.name, spec);
  }

  function mountVfsLoadSource(source) {
    const host = hostFs();
    const stats = host.statSync(source);
    let provider;
    for (const spec of providers.values()) {
      if (spec.canHandle(source, stats)) { provider = spec.create(source); break; }
    }
    if (!provider && stats.isDirectory()) provider = new RealFSProvider(source);
    if (!provider && stats.isFile()) {
      const zlib = hostModule('node:zlib');
      if (zlib && zlib.ZipFile && typeof zlib.ZipFile.openSync === 'function') {
        try { provider = new ZipProvider(zlib.ZipFile.openSync(source)); } catch {}
      }
    }
    if (!provider) {
      throw nodeError(Error, 'ERR_INVALID_ARG_VALUE', `No VFS provider can load '${source}'`);
    }
    const vfs = new VirtualFileSystem(provider, { emitExperimentalWarning: false });
    return { vfs, mountPoint: vfs.mount() };
  }

  function runVfsLoad(source) {
    const { vfs, mountPoint } = mountVfsLoadSource(source);
    let main = 'index.js';
    try {
      const pkg = JSON.parse(vfs.readFileSync('/package.json', 'utf8'));
      if (pkg && typeof pkg.main === 'string' && pkg.main) main = pkg.main.replace(/^\.\//, '');
    } catch {}
    const entry = posix.join(mountPoint, main);
    const isEsm = /\.mjs$/.test(entry) || (/\.js$/.test(entry) && (() => {
      try { return JSON.parse(vfs.readFileSync('/package.json', 'utf8')).type === 'module'; } catch { return false; }
    })());
    const { pathToFileURL } = globalThis.__cruft_vfs_host_url;
    if (isEsm) return import(pathToFileURL(entry).href);
    return globalThis.__cruft_vfs_require(entry);
  }
  function vfsBase() { return VFS_ROOT; }

  const vfsNamespace = {
    ComposableProvider,
    MemoryProvider,
    RealFSProvider,
    VirtualFileSystem,
    VirtualProvider,
    ZipProvider,
    create,
    registerProvider,
    vfsBase,
  };
  Object.defineProperty(vfsNamespace, '__cruftRunVfsLoad', { value: runVfsLoad });
  Object.defineProperty(vfsNamespace, '__cruftMountVfsLoad', { value: mountVfsLoadSource });
  globalThis.__cruft_node_vfs = vfsNamespace;
})();
