
(() => {
  'use strict';
  const zlib = globalThis.zlib;
  if (!zlib || globalThis.__cruft_zlib_zip_impl) return;

  const describe = (v) => {
    if (v === undefined) return 'undefined';
    if (v === null) return 'null';
    if (typeof v === 'function') return `function ${v.name}`;
    if (typeof v === 'object') {
      const ctor = v.constructor && v.constructor.name;
      return ctor ? `an instance of ${ctor}` : 'an instance of Object';
    }
    let shown = typeof v === 'string' ? `'${v.length > 28 ? v.slice(0, 25) + '...' : v}'` : String(v);
    return `type ${typeof v} (${shown})`;
  };
  const coded = (Ctor, code, message) => {
    const error = new Ctor(message);
    Object.defineProperty(error, 'code', { value: code, writable: true, configurable: true, enumerable: true });
    return error;
  };
  const argType = (name, expected, value) =>
    coded(TypeError, 'ERR_INVALID_ARG_TYPE', `The ${name} ${expected}. Received ${describe(value)}`);
  const argValue = (name, value, reason) =>
    coded(TypeError, 'ERR_INVALID_ARG_VALUE', `The ${name} ${reason}. Received ${typeof value === 'string' ? `'${value}'` : describe(value)}`);
  const outOfRange = (name, range, value) =>
    coded(RangeError, 'ERR_OUT_OF_RANGE', `The value of "${name}" is out of range. It must be ${range}. Received ${value}`);
  const invalidArchive = (detail) => coded(Error, 'ERR_ZIP_INVALID_ARCHIVE', `invalid ZIP archive: ${detail}`);
  const unsupported = (detail) => coded(Error, 'ERR_ZIP_UNSUPPORTED_FEATURE', `unsupported ZIP feature: ${detail}`);
  const corrupt = (detail) => coded(Error, 'ERR_ZIP_ENTRY_CORRUPT', `ZIP entry is corrupt: ${detail}`);
  const entryTooLarge = (detail) => coded(RangeError, 'ERR_ZIP_ENTRY_TOO_LARGE', `ZIP entry exceeds the allowed size: ${detail}`);
  const archiveTooLarge = (detail) => coded(RangeError, 'ERR_ZIP_ARCHIVE_TOO_LARGE', `ZIP archive structure exceeds the allowed size: ${detail}`);
  const notFound = (name) => coded(Error, 'ERR_ZIP_ENTRY_NOT_FOUND', `no such entry "${name}" in the archive`);
  const invalidState = (detail) => coded(Error, 'ERR_INVALID_STATE', `Invalid state: ${detail}`);

  let warned = false;
  const warn = () => {
    if (warned) return;
    warned = true;
    if (globalThis.process && typeof process.emitWarning === 'function') {
      process.emitWarning('The zlib ZIP archive API is an experimental feature and might change at any time',
        'ExperimentalWarning');
    }
  };

  const BYTES_EXPECTED = 'must be an instance of Buffer, TypedArray, DataView, or ArrayBuffer';
  const toBytes = (value, name) => {
    if (value instanceof Uint8Array) return value;
    if (ArrayBuffer.isView(value)) return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
    if (value instanceof ArrayBuffer) return new Uint8Array(value);
    throw argType(`"${name}" argument`, BYTES_EXPECTED, value);
  };
  const asBuffer = (u8) => Buffer.from(u8.buffer, u8.byteOffset, u8.byteLength);
  const copyBuffer = (u8) => Buffer.from(u8);
  const utf8 = (s) => Buffer.from(s, 'utf8');
  const u16 = (b, o) => b[o] | (b[o + 1] << 8);
  const u32 = (b, o) => (b[o] | (b[o + 1] << 8) | (b[o + 2] << 16)) + b[o + 3] * 0x1000000;
  const u64 = (b, o) => {
    const lo = u32(b, o), hi = u32(b, o + 4);
    if (hi > 0x1fffff) return Infinity;
    return hi * 0x100000000 + lo;
  };
  const SAFE = Number.MAX_SAFE_INTEGER;
  class Writer {
    constructor(size) { this.buf = Buffer.alloc(size); this.o = 0; }
    u8(v) { this.buf[this.o++] = v; return this; }
    u16(v) { this.buf.writeUInt16LE(v & 0xffff, this.o); this.o += 2; return this; }
    u32(v) { this.buf.writeUInt32LE(v >>> 0, this.o); this.o += 4; return this; }
    u64(v) { this.buf.writeUInt32LE(v % 0x100000000, this.o); this.buf.writeUInt32LE(Math.floor(v / 0x100000000), this.o + 4); this.o += 8; return this; }
    bytes(b) { this.buf.set(b, this.o); this.o += b.length; return this; }
  }

  const CP437_HIGH = 'ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■ ';
  const isAscii = (b) => { for (let i = 0; i < b.length; i++) if (b[i] > 0x7f) return false; return true; };
  const cp437 = (b) => {
    if (isAscii(b)) return (b instanceof Buffer ? b : Buffer.from(b.buffer, b.byteOffset, b.byteLength)).toString('latin1');
    let s = '';
    for (const c of b) s += c < 0x80 ? String.fromCharCode(c) : CP437_HIGH[c - 0x80];
    return s;
  };
  const decodeText = (b, isUtf8) => {
    if (b.length === 0) return '';
    if (!isUtf8) return cp437(b);
    return (b instanceof Buffer ? b : Buffer.from(b.buffer, b.byteOffset, b.byteLength)).toString('utf8');
  };

  let maxContentSize = 256 * 1024 * 1024;
  const getMaxZipContentSize = () => { warn(); return maxContentSize; };
  const setMaxZipContentSize = (size) => {
    warn();
    if (typeof size !== 'number') throw argType('"size" argument', 'must be of type number', size);
    if (!Number.isInteger(size)) throw outOfRange('size', 'an integer', size);
    if (size < 0 || size > SAFE) throw outOfRange('size', `>= 0 && <= ${SAFE}`, size);
    maxContentSize = size;
  };

  const METHODS = { store: 0, deflate: 8, zstd: 93 };
  const compressWith = (method, data) => {
    if (method === 8) return zlib.deflateRawSync(data);
    if (method === 93) return zlib.zstdCompressSync(data);
    return data;
  };

  const DOS_MIN = new Date(1980, 0, 1, 0, 0, 0).getTime();
  const dosFields = (date) => {
    let d = date;
    if (d.getTime() < DOS_MIN) d = new Date(1980, 0, 1, 0, 0, 0);
    else if (d.getFullYear() > 2107) d = new Date(2107, 11, 31, 23, 59, 58);
    const time = (d.getHours() << 11) | (d.getMinutes() << 5) | (d.getSeconds() >> 1);
    const day = ((d.getFullYear() - 1980) << 9) | ((d.getMonth() + 1) << 5) | d.getDate();
    return { time, date: day };
  };
  const fromDos = (time, date) => {
    const month = (date >> 5) & 0xf, day = date & 0x1f;
    return new Date(1980 + (date >> 9), (month || 1) - 1, day || 1,
      time >> 11, (time >> 5) & 0x3f, (time & 0x1f) * 2);
  };

  const NO_EXTRAS = Object.freeze([]);

  const NO_BYTES = Buffer.alloc(0);
  const NO_WIDE = Object.freeze({});
  const parseExtras = (b) => {
    if (b.length === 0) return NO_EXTRAS;
    const out = [];
    let o = 0;
    while (o + 4 <= b.length) {
      const id = u16(b, o), size = u16(b, o + 2);
      if (o + 4 + size > b.length) { out.malformed = { id, at: o }; break; }
      out.push({ id, data: b.subarray(o + 4, o + 4 + size) });
      o += 4 + size;
    }
    return out;
  };
  const encodeExtras = (list) => {
    let total = 0;
    for (const x of list) total += 4 + x.data.length;
    if (total > 0xffff) throw entryTooLarge('the extra fields must not exceed 65535 bytes');
    const w = new Writer(total);
    for (const x of list) w.u16(x.id).u16(x.data.length).bytes(x.data);
    return w.buf;
  };
  const mtimeFromExtras = (lists) => {
    if (lists[0].length === 0 && lists[1].length === 0) return undefined;
    let ut, ux;
    for (const list of lists) {
      for (const x of list) {
        if (x.id === 0x000a && x.data.length >= 4) {

          let o = 4;
          while (o + 4 <= x.data.length) {
            const tag = u16(x.data, o), size = u16(x.data, o + 2);
            if (o + 4 + size > x.data.length) break;
            if (tag === 1 && size >= 8) {
              const lo = u32(x.data, o + 4), hi = u32(x.data, o + 8);
              const ticks = hi * 0x100000000 + lo;
              return new Date(Math.floor(ticks / 10000) - 11644473600000);
            }
            o += 4 + size;
          }
        } else if (x.id === 0x5455 && ut === undefined && x.data.length >= 5 && (x.data[0] & 1)) {
          ut = x.data.readInt32LE ? x.data.readInt32LE(1) : Buffer.from(x.data).readInt32LE(1);
        } else if (x.id === 0x5855 && ux === undefined && x.data.length >= 8) {
          ux = Buffer.from(x.data.buffer, x.data.byteOffset, x.data.length).readInt32LE(4);
        }
      }
    }
    if (ut !== undefined) return new Date(ut * 1000);
    if (ux !== undefined) return new Date(ux * 1000);
    return undefined;
  };

  const validateName = (filename) => {
    if (typeof filename !== 'string') throw argType('"filename" argument', 'must be of type string', filename);
    if (filename === '') throw argValue("argument 'filename'", filename, 'must not be empty');
    const bytes = utf8(filename);
    if (bytes.length > 0xffff) throw entryTooLarge('the entry name must not exceed 65535 bytes when encoded as UTF-8');
    return bytes;
  };
  const normalizeOptions = (options) => (options !== null && typeof options === 'object' ? options : {});
  const validateMode = (mode, fallback) => {
    if (mode === undefined) return fallback;
    if (typeof mode !== 'number') throw argType('"options.mode" property', 'must be of type number', mode);
    if (!Number.isInteger(mode)) throw outOfRange('options.mode', 'an integer', mode);
    if (mode < 0 || mode > 4294967295) throw outOfRange('options.mode', '>= 0 && <= 4294967295', mode);
    return mode & 0o7777;
  };
  const validateModified = (modified) => {

    if (modified === undefined) return new Date(Math.floor(Date.now() / 2000) * 2000);
    if (!(modified instanceof Date)) throw argType('"options.modified" property', 'must be an instance of Date', modified);
    return modified;
  };
  const validateComment = (comment, what, tooLarge) => {
    if (comment === undefined) return NO_BYTES;
    if (typeof comment !== 'string') throw argType(`"${what}" property`, 'must be of type string', comment);
    const bytes = utf8(comment);
    if (bytes.length > 0xffff) throw tooLarge();
    return bytes;
  };
  const validateMethod = (method) => {
    if (method === undefined) return 8;
    if (typeof method === 'string' && Object.prototype.hasOwnProperty.call(METHODS, method)) return METHODS[method];
    throw coded(TypeError, 'ERR_INVALID_ARG_VALUE',
      `The property 'options.method' must be 'deflate', 'store', or 'zstd'. Received ${typeof method === 'string' ? `'${method}'` : describe(method).replace(/^type \w+ \((.*)\)$/, '$1')}`);
  };

  const S_IFREG = 0o100000, S_IFDIR = 0o040000, S_IFLNK = 0o120000;
  const kToken = Symbol('kZipEntryToken');
  class ZipEntryImpl {
    constructor(token, fields) {
      if (token !== kToken) throw new TypeError('Illegal constructor');
      this._f = fields;
    }
    get compressed() { return this._f.method !== 0; }
    get rawContent() { return this._f.raw ? asBuffer(this._f.raw) : null; }
    get method() { return this._f.method; }
    get flags() { return this._f.flags; }
    get crc32() { this._ready(); return this._f.crc; }
    get name() { return this._f.name; }
    get nameBuffer() { return asBuffer(this._f.nameBytes); }
    get comment() { return this._f.comment; }
    get size() { this._ready(); return this._f.size; }
    get compressedSize() { this._ready(); return this._f.csize; }
    _ready() { if (this._f.pending) throw invalidState('this streaming entry has not finished serializing yet'); }
    _readable() {
      if (this._f.pending) throw invalidState('this streaming entry has not finished serializing yet');
      if (this._f.consumed) throw invalidState('the content of a streaming entry is not available for reading');
    }
    get modified() { return this._f.modified; }
    get mode() { return this._f.isUnix ? this._f.mode : 0; }
    get isDirectory() { return this._f.name.endsWith('/'); }
    get isSymlink() { return this._f.isUnix && ((this._f.ext >>> 16) & 0o170000) === S_IFLNK; }
    get isFile() { return !this.isDirectory && !this.isSymlink; }

    _decode(options, iterator) {
      this._readable();
      const f = this._f;
      const opts = normalizeOptions(options);
      const limit = opts.maxSize !== undefined ? Number(opts.maxSize) : (iterator ? Infinity : maxContentSize);
      const verify = opts.verify !== false;
      if (f.flags & 1) throw unsupported(`entry "${f.name}" is encrypted`);
      if (f.method !== 0 && f.method !== 8 && f.method !== 93) {
        throw unsupported(`entry "${f.name}" uses compression method ${f.method}`);
      }
      if (f.localError) throw f.localError;
      if (!(f.size <= limit)) {
        throw entryTooLarge(`entry "${f.name}" declares ${f.size} bytes, exceeding the ${limit} byte limit`);
      }
      let out;
      const raw = f.raw || f.src.readData(f);
      if (f.method === 0) {
        out = copyBuffer(raw);
      } else {
        try {
          out = f.method === 8 ? zlib.inflateRawSync(raw) : zlib.zstdDecompressSync(raw);
        } catch (error) {
          const detail = String(error && error.message || error).replace(/^node:zlib\.\w+ failed: /, '');
          throw corrupt(`entry "${f.name}" failed to ${f.method === 8 ? 'inflate' : 'decompress'}: ${detail}`);
        }
        if (out.length > f.size) {
          throw corrupt(`entry "${f.name}" ${f.method === 8 ? 'inflates' : 'decompresses'} beyond its declared size of ${f.size} bytes`);
        }
      }
      if (out.length !== f.size) {
        if (iterator && out.length < f.size) throw corrupt(`entry "${f.name}" is truncated: produced ${out.length} bytes, expected ${f.size}`);
        throw corrupt(`entry "${f.name}" produced ${out.length} bytes, expected ${f.size}`);
      }
      if (verify && (zlib.crc32(out) >>> 0) !== f.crc) throw corrupt(`entry "${f.name}" failed CRC-32 verification`);
      return out;
    }
    async content(options) { return this._decode(options, false); }
    contentSync(options) { return this._decode(options, false); }
    contentIterator(options) {
      if (this._f.pending || this._f.consumed) {
        throw invalidState('the content of a streaming entry is not available for reading');
      }
      const entry = this;
      return (async function* contentIterator() {
        const out = entry._decode(options, true);
        const src = entry._f.src;
        for (let o = 0; o < out.length; o += 65536) {
          if (o && src && src._closed) throw closedError();
          yield out.subarray(o, Math.min(out.length, o + 65536));
        }
      })();
    }
    *[Symbol.iterator]() {
      if (this._f.pending) throw invalidState('a streaming entry cannot be serialized synchronously');
      yield* localRecord(this);
    }
    async *[Symbol.asyncIterator]() {
      if (this._f.pending || this._f.consumed) {
        for (const chunk of await drainedRecord(this)) yield chunk;
        return;
      }
      yield* localRecord(this);
    }

    [Symbol.dispose]() { disposeSource(this); }
    async [Symbol.asyncDispose]() { disposeSource(this); }
  }
  Object.defineProperty(ZipEntryImpl, 'name', { value: 'ZipEntry' });
  const isEntry = (v) => v instanceof ZipEntryImpl;

  const buildEntry = (filename, data, options, sync) => {
    const nameBytes = validateName(filename);
    const bytes = toBytes(data, 'data');
    const opts = normalizeOptions(options);
    let method = validateMethod(opts.method);
    const isDir = filename.endsWith('/');
    const mode = validateMode(opts.mode, isDir ? 0o755 : 0o644);
    const modified = validateModified(opts.modified);
    const commentBytes = validateComment(opts.comment, 'options.comment',
      () => entryTooLarge('the entry comment must not exceed 65535 bytes when encoded as UTF-8'));
    if (isDir && bytes.length !== 0) {
      throw coded(TypeError, 'ERR_INVALID_ARG_VALUE',
        `The argument 'data' must be empty for a directory entry. Received ${require_inspect(bytes)}`);
    }
    let raw = bytes;
    if (method !== 0) {
      const packed = bytes.length === 0 ? null : compressWith(method, bytes);
      if (packed && packed.length < bytes.length) raw = packed;
      else method = 0;
    }
    return new ZipEntryImpl(kToken, {
      name: filename, nameBytes, method, flags: 0x0800, crc: bytes.length ? zlib.crc32(bytes) >>> 0 : 0,
      size: bytes.length, csize: raw.length, raw: method !== 0 ? raw : (bytes.length ? copyBuffer(bytes) : EMPTY),
      modified, mode, isUnix: true, comment: opts.comment === undefined ? '' : opts.comment,
      commentBytes, ext: (((isDir ? S_IFDIR : S_IFREG) | mode) * 0x10000 + (isDir ? 0x10 : 0)) >>> 0,
      host: 3, extras: NO_EXTRAS,
    });
  };
  const require_inspect = (bytes) => {
    const shown = Array.from(bytes.subarray(0, 50), (b) => b.toString(16).padStart(2, '0')).join(' ');
    return `<Buffer ${shown}${bytes.length > 50 ? ` ... ${bytes.length - 50} more bytes` : ''}>`;
  };

  const createSymlink = (name, target, options) => {
    const nameBytes = validateName(name);
    if (typeof target !== 'string') throw argType('"target" argument', 'must be of type string', target);
    const opts = normalizeOptions(options);
    const mode = validateMode(opts.mode, 0o777);
    const modified = validateModified(opts.modified);
    const commentBytes = validateComment(opts.comment, 'options.comment',
      () => entryTooLarge('the entry comment must not exceed 65535 bytes when encoded as UTF-8'));
    const bytes = utf8(target);
    return new ZipEntryImpl(kToken, {
      name, nameBytes, method: 0, flags: 0x0800, crc: zlib.crc32(bytes) >>> 0,
      size: bytes.length, csize: bytes.length, raw: bytes, modified, mode, isUnix: true,
      comment: opts.comment === undefined ? '' : opts.comment, commentBytes,
      ext: ((S_IFLNK | mode) * 0x10000) >>> 0, host: 3, extras: NO_EXTRAS,
    });
  };

  const SIG_LOCAL = 0x04034b50, SIG_CENTRAL = 0x02014b50, SIG_EOCD = 0x06054b50;
  const SIG_Z64_EOCD = 0x06064b50, SIG_Z64_LOC = 0x07064b50;

  const plausibleEocd = (b, p) => {
    const clen = b.readUInt16LE(p + 20);
    if (p + 22 + clen > b.length) return false;
    const total = b.readUInt16LE(p + 10), cdSize = b.readUInt32LE(p + 12), cdOffset = b.readUInt32LE(p + 16);
    if (total === 0xffff || cdSize === 0xffffffff || cdOffset === 0xffffffff) {
      return p >= 20 && b.readUInt32LE(p - 20) === SIG_Z64_LOC;
    }
    if (total === 0) return cdSize === 0;
    if (cdSize > p) return false;
    return b.readUInt32LE(p - cdSize) === SIG_CENTRAL;
  };

  const findEocd = (b) => {
    const candidates = [];
    const floor = Math.max(0, b.length - 22 - 0xffff - 0x10000);
    for (let p = b.length - 22; p >= floor; p--) {
      if (b[p] === 0x50 && b[p + 1] === 0x4b && b[p + 2] === 5 && b[p + 3] === 6) {
        if (p + 22 + b.readUInt16LE(p + 20) <= b.length) candidates.push(p);
      }
    }
    if (candidates.length === 0) throw invalidArchive('no end of central directory record found');
    if (candidates.length === 1) return candidates[0];
    const plausible = candidates.filter((p) => plausibleEocd(b, p));
    if (plausible.length > 1) throw invalidArchive('ambiguous end of central directory records');
    return plausible.length === 1 ? plausible[0] : candidates[0];
  };

  const readZip64Record = (b, p, required) => {
    if (p < 20 || b.readUInt32LE(p - 20) !== SIG_Z64_LOC) {
      if (required) throw invalidArchive('Zip64 end of central directory record not found');
      return null;
    }
    const loc = p - 20;
    const recordDisk = b.readUInt32LE(loc + 4), totalDisks = b.readUInt32LE(loc + 16);
    const declared = u64(b, loc + 8);
    if (totalDisks !== 1 || recordDisk !== 0) throw unsupported('multi-disk archives are not supported');
    let r = -1;
    if (declared + 56 <= loc && b.readUInt32LE(declared) === SIG_Z64_EOCD) r = declared;
    else {
      for (let q = loc - 56; q >= Math.max(0, loc - 56 - 0x10000); q--) {
        if (b.readUInt32LE(q) === SIG_Z64_EOCD && q + 12 + u64(b, q + 4) === loc) { r = q; break; }
      }
    }
    if (r < 0) {
      if (required) throw invalidArchive('Zip64 end of central directory record not found');
      return null;
    }
    const rec = {
      at: r, disk: b.readUInt32LE(r + 16), cdDisk: b.readUInt32LE(r + 20), diskRecords: u64(b, r + 24),
      total: u64(b, r + 32), cdSize: u64(b, r + 40), cdOffset: u64(b, r + 48),
    };
    if (rec.disk !== 0 || rec.cdDisk !== 0 || rec.diskRecords !== rec.total) {
      throw unsupported('multi-disk archives are not supported');
    }
    for (const k of ['total', 'cdSize', 'cdOffset']) {
      if (rec[k] > SAFE) throw invalidArchive(`Zip64 ${k} exceeds the safe integer range`);
    }
    return rec;
  };

  const zip64Extra = (extras, need) => {
    const x = extras.find((e) => e.id === 0x0001);
    const anyNeeded = need.size || need.csize || need.offset || need.disk;
    if (!x) {
      if (anyNeeded) throw invalidArchive('a field is 0xFFFFFFFF but the Zip64 extended information extra field is missing');
      return {};
    }
    const out = {};
    const full = x.data.length >= 28;
    let o = 0;
    const take = (field, width, needed) => {
      if (!needed && !full) return;
      if (o + width > x.data.length) {
        if (needed) throw invalidArchive('Zip64 extended information extra field is truncated');
        return;
      }
      const v = width === 8 ? u64(x.data, o) : x.data.readUInt32LE(o);
      if (needed) {
        if (v > SAFE) throw invalidArchive(`Zip64 ${field} exceeds the safe integer range`);
        out[field] = v;
      }
      o += width;
    };
    take('size', 8, need.size);
    take('csize', 8, need.csize);
    take('offset', 8, need.offset);
    take('disk', 4, need.disk);
    return out;
  };

  const parseArchive = (b, base, fileSize, readAt, fileMode) => {
    const p = findEocd(b);
    const disk = b.readUInt16LE(p + 4), cdDisk = b.readUInt16LE(p + 6);
    let diskRecords = b.readUInt16LE(p + 8), total = b.readUInt16LE(p + 10);
    let cdSize = b.readUInt32LE(p + 12), cdOffset = b.readUInt32LE(p + 16);
    const clen = b.readUInt16LE(p + 20);
    const comment = cp437(b.subarray(p + 22, p + 22 + clen));
    const required = total === 0xffff || diskRecords === 0xffff || cdSize === 0xffffffff || cdOffset === 0xffffffff;
    const z64 = readZip64Record(b, p, required);
    let tail = p;
    if (z64) {
      const check = (classic, sentinel, wide) => {
        if (classic !== sentinel && classic !== wide) throw invalidArchive('classic and Zip64 end of central directory records disagree');
      };
      check(total, 0xffff, z64.total);
      check(cdSize, 0xffffffff, z64.cdSize);
      check(cdOffset, 0xffffffff, z64.cdOffset);
      total = z64.total; diskRecords = z64.diskRecords; cdSize = z64.cdSize; cdOffset = z64.cdOffset;
      tail = z64.at;
    } else if (disk !== 0 || cdDisk !== 0 || diskRecords !== total) {
      throw unsupported('multi-disk archives are not supported');
    }
    const cdStartAbs = base + tail - cdSize;
    if (cdStartAbs < 0) throw invalidArchive('central directory does not fit inside the archive');
    if (tail - cdSize < 0) return { reread: cdStartAbs };
    const cdStart = tail - cdSize;
    const shift = cdStartAbs - cdOffset;
    if (shift < 0) throw invalidArchive('central directory does not fit inside the archive');
    if (total * 46 > cdSize || (total === 0 && cdSize > 0)) {
      throw invalidArchive('central directory record count is inconsistent with its size');
    }
    const records = [];
    let o = cdStart;
    for (let i = 0; i < total; i++) {
      if (o + 46 > tail) throw invalidArchive('central directory header is truncated');
      if (b.readUInt32LE(o) !== SIG_CENTRAL) throw invalidArchive('central directory header signature is invalid');
      const madeBy = b.readUInt16LE(o + 4), needed = b.readUInt16LE(o + 6), flags = b.readUInt16LE(o + 8), method = b.readUInt16LE(o + 10);
      const time = b.readUInt16LE(o + 12), date = b.readUInt16LE(o + 14), crc = b.readUInt32LE(o + 16);
      let csize = b.readUInt32LE(o + 20), size = b.readUInt32LE(o + 24);
      const nlen = b.readUInt16LE(o + 28), elen = b.readUInt16LE(o + 30), klen = b.readUInt16LE(o + 32);
      let diskStart = b.readUInt16LE(o + 34);
      const ext = b.readUInt32LE(o + 38);
      let offset = b.readUInt32LE(o + 42);
      if (o + 46 + nlen + elen + klen > tail) throw invalidArchive('central directory header is truncated');
      const nameBytes = b.subarray(o + 46, o + 46 + nlen);
      const extraBytes = elen ? b.subarray(o + 46 + nlen, o + 46 + nlen + elen) : EMPTY;
      const commentBytes = klen ? b.subarray(o + 46 + nlen + elen, o + 46 + nlen + elen + klen) : EMPTY;
      const extras = parseExtras(extraBytes);
      const z64x = elen ? extras.find((e) => e.id === 0x0001) : undefined;
      if (z64x && extras.malformed === undefined && z64x.data.length === 0 &&
          (size === 0xffffffff || csize === 0xffffffff || offset === 0xffffffff)) {
        throw invalidArchive('Zip64 extended information extra field is truncated');
      }
      if (extras.malformed && extras.malformed.id === 0x0001) throw invalidArchive('extra field is malformed');
      const wide = !elen && size !== 0xffffffff && csize !== 0xffffffff && offset !== 0xffffffff && diskStart !== 0xffff ? NO_WIDE : zip64Extra(extras, {
        size: size === 0xffffffff, csize: csize === 0xffffffff,
        offset: offset === 0xffffffff, disk: diskStart === 0xffff,
      });
      if (wide.size !== undefined) size = wide.size;
      if (wide.csize !== undefined) csize = wide.csize;
      if (wide.offset !== undefined) offset = wide.offset;
      if (wide.disk !== undefined) diskStart = wide.disk;
      if (diskStart !== 0) throw unsupported('multi-disk archives are not supported');
      const isUtf8 = (flags & 0x0800) !== 0;
      let name = decodeText(nameBytes, isUtf8);
      const up = elen ? extras.find((e) => e.id === 0x7075) : undefined;
      if (up && up.data.length >= 5 && up.data[0] === 1 && up.data.readUInt32LE(1) === (zlib.crc32(nameBytes) >>> 0)) {
        name = decodeText(up.data.subarray(5), true);
      }
      records.push({
        madeBy, needed, flags, method, time, date, crc, csize, size, ext, offset: offset + shift,
        nameBytes, name, extras, commentBytes, comment: decodeText(commentBytes, isUtf8),
      });
      o += 46 + nlen + elen + klen;
    }
    if (o !== tail) throw invalidArchive('central directory record count is inconsistent with its size');

    for (const r of records) {
      const lo = r.offset;
      const h = readAt(lo, 30);
      if (h.length < 30 || h.readUInt32LE(0) !== SIG_LOCAL) { r.localError = invalidArchive('local file header signature is invalid'); continue; }
      const lflags = h.readUInt16LE(6), lmethod = h.readUInt16LE(8);
      const lcrc = h.readUInt32LE(14), lcsize = h.readUInt32LE(18), lsize = h.readUInt32LE(22);
      const lnlen = h.readUInt16LE(26), lelen = h.readUInt16LE(28);
      r.dataStart = lo + 30 + lnlen + lelen;
      if (lelen === 0) r.localExtras = NO_EXTRAS;
      else {
        const lx = readAt(lo + 30 + lnlen, lelen);
        r.localExtras = lx.length === lelen ? parseExtras(lx) : NO_EXTRAS;
      }
      if (lmethod !== r.method) { r.localError = invalidArchive('local and central compression methods disagree'); continue; }
      if ((lflags & 1) !== (r.flags & 1)) { r.localError = invalidArchive('local and central encryption flags disagree'); continue; }
      if (!(r.flags & 0x0008) && !(lflags & 0x0008)) {
        const sizesOk = (lcsize === r.csize || lcsize === 0xffffffff) && (lsize === r.size || lsize === 0xffffffff);
        if (lcrc !== r.crc || !sizesOk) { r.localError = invalidArchive('local and central header crc-32 or sizes disagree'); continue; }
      }
    }
    const ordered = records.filter((r) => r.dataStart !== undefined).sort((x, y) => x.offset - y.offset);
    for (let i = 0; i < ordered.length; i++) {
      const r = ordered[i];
      const end = r.dataStart + r.csize;
      const next = i + 1 < ordered.length ? ordered[i + 1].offset : cdStartAbs;
      if (end > fileSize) throw invalidArchive(`entry "${r.name}" data is out of bounds`);
      if (end > next || (i + 1 < ordered.length && ordered[i + 1].offset === r.offset)) {
        throw invalidArchive(`entry "${r.name}" overlaps the next entry or the central directory (possible zip bomb)`);
      }
    }
    if (!fileMode) for (const r of records) if (r.localError) throw r.localError;
    const entries = records.map((r) => {
      const isUnix = (r.madeBy >> 8) === 3;
      return new ZipEntryImpl(kToken, {
        name: r.name, nameBytes: r.nameBytes, method: r.method, flags: r.flags, crc: r.crc,
        size: r.size, csize: r.csize,
        raw: fileMode || r.dataStart === undefined ? null : readAt(r.dataStart, r.csize),
        dataStart: r.dataStart, localError: r.localError, offset: r.offset,
        dosTime: r.time, dosDate: r.date,
        modified: mtimeFromExtras([r.extras, r.localExtras || NO_EXTRAS]) || fromDos(r.time, r.date),
        mode: (r.ext >>> 16) & 0o7777, isUnix, comment: r.comment, commentBytes: r.commentBytes,
        ext: r.ext, host: r.madeBy >> 8, madeByVersion: r.madeBy & 0xff,
        extras: r.extras.length ? r.extras.filter((e) => e.id !== 0x0001) : NO_EXTRAS,
      });
    });
    return { entries, comment, cdStartAbs, shift, commentBytes: b.subarray(p + 22, p + 22 + clen) };
  };
  const readArchive = (input) => {
    const b = asBuffer(toBytes(input, 'buffer'));
    return parseArchive(b, 0, b.length, (pos, len) => b.subarray(pos, pos + len), false);
  };

  function* readEntries(buffer) {
    const { entries } = readArchive(buffer);
    yield* entries;
  }

  const utExtra = (date) => {
    const data = Buffer.alloc(5);
    data[0] = 1;
    data.writeInt32LE(Math.floor(date.getTime() / 1000), 1);
    return { id: 0x5455, data };
  };

  const disposeSource = (entry) => {
    const f = entry._f;
    if (!f.source) return;
    const source = f.source;
    if (f.pending) f.source = null;
    if (typeof source.destroy === 'function' && !source.destroyed) source.destroy();
  };
  const createStream = (filename, source, options) => {
    const nameBytes = validateName(filename);
    if (filename.endsWith('/')) {
      throw coded(TypeError, 'ERR_INVALID_ARG_VALUE',
        `The argument 'filename' a directory entry cannot be streamed. Received '${filename}'`);
    }
    const opts = normalizeOptions(options);
    const method = validateMethod(opts.method);
    const mode = validateMode(opts.mode, 0o644);
    const modified = validateModified(opts.modified);
    const commentBytes = validateComment(opts.comment, 'options.comment',
      () => entryTooLarge('the entry comment must not exceed 65535 bytes when encoded as UTF-8'));
    return new ZipEntryImpl(kToken, {
      name: filename, nameBytes, method, flags: 0x0808, crc: 0, size: 0, csize: 0, raw: null,
      modified, mode, isUnix: true, comment: opts.comment === undefined ? '' : opts.comment,
      commentBytes, ext: ((S_IFREG | mode) * 0x10000) >>> 0, host: 3, madeByVersion: 45,
      extras: NO_EXTRAS, pending: true, source,
    });
  };

  const drain = async (entry) => {
    const f = entry._f;
    if (!f.pending) throw invalidState('a streaming entry can only be serialized once');
    const source = f.source;
    if (source === null || source === undefined ||
        (typeof source[Symbol.asyncIterator] !== 'function' && typeof source[Symbol.iterator] !== 'function')) {
      f.pending = false; f.consumed = true;
      throw new TypeError('source is not async iterable');
    }
    const parts = [];
    try {
      for await (const chunk of source) {
        if (!(chunk instanceof Uint8Array)) {
          throw argType('"chunk" argument', 'must be an instance of Uint8Array', chunk);
        }
        if (chunk.length) parts.push(chunk);
      }
    } catch (error) {
      f.pending = false; f.consumed = true;
      disposeSource(entry);
      throw error;
    }
    const data = Buffer.concat(parts);
    const raw = compressWith(f.method, data);
    f.crc = data.length ? zlib.crc32(data) >>> 0 : 0;
    f.size = data.length;
    f.csize = raw.length;
    f.pending = false;
    f.consumed = true;
    f.streamed = true;
    return raw;
  };
  const descriptor = (f) => {
    const d = Buffer.alloc(24);
    d.writeUInt32LE(0x08074b50, 0); d.writeUInt32LE(f.crc >>> 0, 4);
    put64(d, 8, f.csize); put64(d, 16, f.size);
    return d;
  };

  const drainedRecord = async (entry) => {
    const raw = await drain(entry);
    const rec = recordFor(entry);
    const header = Buffer.alloc(localLength(rec));
    writeLocal(header, 0, rec);
    return raw.length ? [header, raw, descriptor(entry._f)] : [header, descriptor(entry._f)];
  };
  const ZIP64_PLACEHOLDER = Buffer.from([0x01, 0x00, 0x10, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);

  const EMPTY = Buffer.alloc(0);

  const put16 = (b, o, v) => { b.writeUInt16LE(v & 0xffff, o); };
  const put32 = (b, o, v) => { b.writeUInt32LE(v >>> 0, o); };
  const put64 = (b, o, v) => { put32(b, o, v % 0x100000000); put32(b, o + 4, Math.floor(v / 0x100000000)); };
  const recordFor = (entry) => {
    const f = entry._f;
    const ms = f.modified.getTime();
    if (ms !== ms) {
      throw coded(TypeError, 'ERR_INVALID_ARG_VALUE', `The property 'options.modified' must be a valid Date. Received Invalid Date`);
    }
    const dos = f.dosTime !== undefined ? { time: f.dosTime, date: f.dosDate } : dosFields(f.modified);
    const needsUt = (Math.floor(ms / 1000) % 2 !== 0) || (ms % 1000 !== 0);
    let extras = f.extras;
    if (needsUt && !extras.some((e) => e.id === 0x5455)) extras = extras.concat([utExtra(f.modified)]);
    const encoded = extras.length ? encodeExtras(extras) : EMPTY;
    if (f.streamed) {

      return {
        f, time: dos.time, date: dos.date, extras, version: 45, streamed: true, keepFlags: true,
        localExtra: Buffer.concat([ZIP64_PLACEHOLDER, encoded]), centralExtra: encoded,
      };
    }
    return {
      f, time: dos.time, date: dos.date, extras, version: f.method === 93 ? 63 : 20,
      localExtra: encoded, centralExtra: encoded,
    };
  };
  const writeLocal = (b, o, rec) => {
    const { f } = rec;
    const extra = rec.localExtra, n = f.nameBytes.length;
    const st = rec.streamed === true;
    b.writeUInt32LE((SIG_LOCAL) >>> 0, o); b.writeUInt16LE((rec.version) & 0xffff, o + 4); b.writeUInt16LE((st ? f.flags : f.flags & ~0x0008) & 0xffff, o + 6);
    b.writeUInt16LE((f.method) & 0xffff, o + 8); b.writeUInt16LE((rec.time) & 0xffff, o + 10); b.writeUInt16LE((rec.date) & 0xffff, o + 12);
    b.writeUInt32LE((st ? 0 : f.crc) >>> 0, o + 14); b.writeUInt32LE((st ? 0xffffffff : f.csize) >>> 0, o + 18); b.writeUInt32LE((st ? 0xffffffff : f.size) >>> 0, o + 22);
    b.writeUInt16LE((n) & 0xffff, o + 26); b.writeUInt16LE((extra.length) & 0xffff, o + 28);
    b.set(f.nameBytes, o + 30);
    if (extra.length) b.set(extra, o + 30 + n);
    return 30 + n + extra.length;
  };
  const localLength = (rec) => 30 + rec.f.nameBytes.length + rec.localExtra.length;
  const centralExtraFor = (rec, offset) => {
    if (offset < 0xffffffff) return rec.centralExtra;
    const data = Buffer.alloc(8);
    put64(data, 0, offset);
    return encodeExtras(rec.extras.concat([{ id: 0x0001, data }]));
  };
  const writeCentral = (b, o, rec, offset, extra) => {
    const { f } = rec;
    const n = f.nameBytes.length, k = f.commentBytes.length;
    const wide = offset >= 0xffffffff;
    const madeByVersion = f.madeByVersion !== undefined ? f.madeByVersion : (f.method === 93 ? 63 : 20);
    b.writeUInt32LE((SIG_CENTRAL) >>> 0, o); b[o + 4] = madeByVersion; b[o + 5] = f.host;
    b.writeUInt16LE((wide ? Math.max(rec.version, 45) : rec.version) & 0xffff, o + 6); b.writeUInt16LE((rec.keepFlags ? f.flags : f.flags & ~0x0008) & 0xffff, o + 8);
    b.writeUInt16LE((f.method) & 0xffff, o + 10); b.writeUInt16LE((rec.time) & 0xffff, o + 12); b.writeUInt16LE((rec.date) & 0xffff, o + 14);
    b.writeUInt32LE((f.crc) >>> 0, o + 16); b.writeUInt32LE((f.csize) >>> 0, o + 20); b.writeUInt32LE((f.size) >>> 0, o + 24);
    b.writeUInt16LE((n) & 0xffff, o + 28); b.writeUInt16LE((extra.length) & 0xffff, o + 30); b.writeUInt16LE((k) & 0xffff, o + 32);
    b.writeUInt16LE((0) & 0xffff, o + 34); b.writeUInt16LE((0) & 0xffff, o + 36); b.writeUInt32LE((f.ext) >>> 0, o + 38); b.writeUInt32LE((wide ? 0xffffffff : offset) >>> 0, o + 42);
    b.set(f.nameBytes, o + 46);
    if (extra.length) b.set(extra, o + 46 + n);
    if (k) b.set(f.commentBytes, o + 46 + n + extra.length);
    return 46 + n + extra.length + k;
  };
  const writeTrailer = (b, o, count, cdSize, cdOffset, commentBytes) => {
    const z64 = count >= 0xffff || cdSize >= 0xffffffff || cdOffset >= 0xffffffff;
    const start = o;
    if (z64) {
      const recAt = cdOffset + cdSize;
      b.writeUInt32LE((SIG_Z64_EOCD) >>> 0, o); put64(b, o + 4, 44); b.writeUInt16LE((0x032d) & 0xffff, o + 12); b.writeUInt16LE((45) & 0xffff, o + 14);
      b.writeUInt32LE((0) >>> 0, o + 16); b.writeUInt32LE((0) >>> 0, o + 20); put64(b, o + 24, count); put64(b, o + 32, count);
      put64(b, o + 40, cdSize); put64(b, o + 48, cdOffset);
      o += 56;
      b.writeUInt32LE((SIG_Z64_LOC) >>> 0, o); b.writeUInt32LE((0) >>> 0, o + 4); put64(b, o + 8, recAt); b.writeUInt32LE((1) >>> 0, o + 16);
      o += 20;
    }
    const sentinelCount = z64 && count >= 0xffff;
    b.writeUInt32LE((SIG_EOCD) >>> 0, o); b.writeUInt16LE((0) & 0xffff, o + 4); b.writeUInt16LE((0) & 0xffff, o + 6);
    b.writeUInt16LE((sentinelCount ? 0xffff : count) & 0xffff, o + 8); b.writeUInt16LE((sentinelCount ? 0xffff : count) & 0xffff, o + 10);
    b.writeUInt32LE((cdSize >= 0xffffffff ? 0xffffffff : cdSize) >>> 0, o + 12);
    b.writeUInt32LE((cdOffset >= 0xffffffff ? 0xffffffff : cdOffset) >>> 0, o + 16);
    b.writeUInt16LE((commentBytes.length) & 0xffff, o + 20);
    if (commentBytes.length) b.set(commentBytes, o + 22);
    return { z64, length: o + 22 + commentBytes.length - start };
  };
  const trailerLength = (count, cdSize, cdOffset, commentBytes) =>
    ((count >= 0xffff || cdSize >= 0xffffffff || cdOffset >= 0xffffffff) ? 76 : 0) + 22 + commentBytes.length;
  function* localRecord(entry) {
    const rec = recordFor(entry);
    const header = Buffer.alloc(localLength(rec));
    writeLocal(header, 0, rec);
    yield header;
    if (entry._f.raw && entry._f.raw.length) yield copyBuffer(entry._f.raw);
  }
  const archiveOptions = (commentOrOptions) => {
    if (commentOrOptions === undefined) return { commentBytes: Buffer.alloc(0), baseOffset: 0 };
    const tooLarge = () => archiveTooLarge('the archive comment must not exceed 65535 bytes when encoded as UTF-8');
    if (typeof commentOrOptions === 'string') {
      const commentBytes = utf8(commentOrOptions);
      if (commentBytes.length > 0xffff) throw tooLarge();
      return { commentBytes, baseOffset: 0 };
    }
    if (commentOrOptions === null || typeof commentOrOptions !== 'object') {
      throw argType('"options" argument', 'must be of type object', commentOrOptions);
    }
    const commentBytes = validateComment(commentOrOptions.comment, 'options.comment', tooLarge);
    let baseOffset = 0;
    if (commentOrOptions.baseOffset !== undefined) {
      baseOffset = commentOrOptions.baseOffset;
      if (typeof baseOffset !== 'number') throw argType('"options.baseOffset" property', 'must be of type number', baseOffset);
      if (!Number.isInteger(baseOffset)) throw outOfRange('options.baseOffset', 'an integer', baseOffset);
      if (baseOffset < 0 || baseOffset > SAFE) throw outOfRange('options.baseOffset', `>= 0 && <= ${SAFE}`, baseOffset);
    }
    return { commentBytes, baseOffset };
  };
  function* serialize(entries, commentOrOptions) {
    const { commentBytes, baseOffset } = archiveOptions(commentOrOptions);
    const recs = [];
    const list = [];
    for (const entry of entries) {
      if (!isEntry(entry)) throw new TypeError('current[kFinalize] is not a function');
      list.push(entry);
    }
    for (const entry of list) {
      if (entry._f.pending || entry._f.consumed) {
        for (const other of list) disposeSource(other);
        throw invalidState(entry._f.pending ? 'a streaming entry cannot be serialized synchronously'
          : 'a streaming entry can only be serialized once');
      }
      recs.push(recordFor(entry));
    }

    let offset = baseOffset, total = 0;
    const offsets = new Array(recs.length), centralExtras = new Array(recs.length);
    for (let i = 0; i < recs.length; i++) {
      const rec = recs[i];
      offsets[i] = offset;
      const len = localLength(rec) + rec.f.csize;
      offset += len; total += len;
    }
    const cdOffset = offset;
    let cdSize = 0;
    for (let i = 0; i < recs.length; i++) {
      const rec = recs[i];
      centralExtras[i] = centralExtraFor(rec, offsets[i]);
      cdSize += 46 + rec.f.nameBytes.length + centralExtras[i].length + rec.f.commentBytes.length;
    }
    const out = Buffer.allocUnsafe(total + cdSize + trailerLength(recs.length, cdSize, cdOffset, commentBytes));

    let o = 0;
    for (let i = 0; i < recs.length; i++) {
      const rec = recs[i];
      const h = writeLocal(out, o, rec);
      yield out.subarray(o, o + h);
      o += h;
      const raw = rec.f.raw || (rec.f.src ? rec.f.src.readData(rec.f) : null);
      if (raw && raw.length) { out.set(raw, o); yield out.subarray(o, o + raw.length); o += raw.length; }
    }
    for (let i = 0; i < recs.length; i++) {
      const c = writeCentral(out, o, recs[i], offsets[i], centralExtras[i]);
      yield out.subarray(o, o + c);
      o += c;
    }
    const t = writeTrailer(out, o, recs.length, cdSize, cdOffset, commentBytes);
    if (t.z64) { yield out.subarray(o, o + 56); yield out.subarray(o + 56, o + 76); o += 76; yield out.subarray(o, o + t.length - 76); }
    else yield out.subarray(o, o + t.length);
  }
  function createZipArchiveSync(entries, commentOrOptions) {
    warn();
    return (function* () { yield* serialize(entries, commentOrOptions); })();
  }
  const readableFrom = (iterable) => {
    const Readable = globalThis.stream && globalThis.stream.Readable;
    return Readable ? Readable.from(iterable, { objectMode: false }) : iterable;
  };

  const COALESCE = 256 * 1024;
  async function* serializeAsync(entries, commentOrOptions, seen) {
    const { commentBytes, baseOffset } = archiveOptions(commentOrOptions);
    const recs = [], offsets = [];
    let offset = baseOffset;
    let batch = [], batchLen = 0;
    const flush = () => {
      const out = batch.length === 1 ? batch[0] : Buffer.concat(batch, batchLen);
      batch = []; batchLen = 0;
      return out;
    };
    const step = async function* (entry) {
      if (!isEntry(entry)) throw new TypeError('entry is not async iterable');
      seen.push(entry);
      if (entry._f.pending || entry._f.consumed) {
        if (batchLen) yield flush();
        const chunks = await drainedRecord(entry);
        recs.push(recordFor(entry)); offsets.push(offset);
        for (const c of chunks) { yield c; offset += c.length; }
        return;
      }
      const rec = recordFor(entry);
      recs.push(rec); offsets.push(offset);
      const header = Buffer.allocUnsafe(localLength(rec));
      writeLocal(header, 0, rec);
      batch.push(header); batchLen += header.length; offset += header.length;
      const raw = entry._f.raw || (entry._f.src ? entry._f.src.readData(entry._f) : null);
      if (raw && raw.length) { batch.push(raw); batchLen += raw.length; offset += raw.length; }
      if (batchLen >= COALESCE) yield flush();
    };
    if (Array.isArray(entries)) { for (const entry of entries) yield* step(entry); }
    else { for await (const entry of entries) yield* step(entry); }
    const cdOffset = offset;
    const extras = recs.map((rec, i) => centralExtraFor(rec, offsets[i]));
    let cdSize = 0;
    for (let i = 0; i < recs.length; i++) cdSize += 46 + recs[i].f.nameBytes.length + extras[i].length + recs[i].f.commentBytes.length;
    const tail = Buffer.allocUnsafe(cdSize + trailerLength(recs.length, cdSize, cdOffset, commentBytes));
    let o = 0;
    for (let i = 0; i < recs.length; i++) o += writeCentral(tail, o, recs[i], offsets[i], extras[i]);
    writeTrailer(tail, o, recs.length, cdSize, cdOffset, commentBytes);
    batch.push(tail); batchLen += tail.length;
    yield flush();
  }
  const archiveReadable = (entries, commentOrOptions) => {
    const seen = [];
    const known = Array.isArray(entries) ? entries : [];
    const iterator = serializeAsync(entries, commentOrOptions, seen);
    const disposeAll = () => {
      for (const e of known) if (isEntry(e)) disposeSource(e);
      for (const e of seen) disposeSource(e);
    };
    const Readable = globalThis.stream && globalThis.stream.Readable;
    if (!Readable) return iterator;
    let reading = false;
    return new Readable({
      read() {
        if (reading) return;
        reading = true;
        const pump = () => {
          iterator.next().then(({ value, done }) => {
            if (done) { this.push(null); return; }

            if (this.push(value) || this.readableLength === 0) pump();
            else reading = false;
          }, (error) => { disposeAll(); this.destroy(error); });
        };
        pump();
      },
      destroy(error, callback) {
        disposeAll();
        Promise.resolve(iterator.return && iterator.return()).then(() => callback(error), () => callback(error));
      },
    });
  };
  function createZipArchive(entries, commentOrOptions) {
    warn();
    return archiveReadable(entries, commentOrOptions);
  }

  const zipFiles = (files, options) => {
    warn();
    const opts = normalizeOptions(options);
    const follow = opts.followSymlinks === undefined ? true : opts.followSymlinks;
    if (typeof follow !== 'boolean') throw argType('"options.followSymlinks" property', 'must be of type boolean', follow);
    const fsp = globalThis.fs.promises;
    async function* entries() {
      for await (const pair of files) {
        const [path, name] = pair;
        if (typeof name !== 'string') throw argType('"name" argument', 'must be of type string', name);
        const st = follow ? await fsp.stat(path) : await fsp.lstat(path);
        const meta = { mode: st.mode & 0o7777, modified: st.mtime };
        if (st.isDirectory()) {
          yield buildEntry(name.endsWith('/') ? name : `${name}/`, EMPTY, meta);
        } else if (st.isSymbolicLink()) {
          yield createSymlink(name, await fsp.readlink(path), meta);
        } else if (st.isFile()) {
          yield createStream(name, globalThis.fs.createReadStream(path), meta);
        } else {
          throw unsupported(`"${path}" is not a regular file, directory, or symbolic link`);
        }
      }
    }
    return archiveReadable(entries(), opts.comment === undefined ? undefined : { comment: opts.comment });
  };

  const validateLookupName = (name) => {
    if (typeof name !== 'string') throw argType('"name" argument', 'must be of type string', name);
  };
  class ZipBuffer {
    constructor(buffer) {
      const { entries, comment } = readArchive(buffer);
      this._map = new Map();
      for (const e of entries) { this._map.delete(e.name); this._map.set(e.name, e); }
      this._comment = comment;
    }
    get writable() { return true; }
    get comment() { return this._comment; }
    get size() { return this._map.size; }
    get [Symbol.toStringTag]() { return 'ZipBuffer'; }
    has(name) { validateLookupName(name); return this._map.has(name); }
    get(name) {
      validateLookupName(name);
      const e = this._map.get(name);
      if (!e) throw notFound(name);
      return e;
    }
    delete(name) { validateLookupName(name); return this._map.delete(name); }
    clear() { this._map.clear(); }
    keys() { return this._map.keys(); }
    *values() { yield* this._map.values(); }
    *entries() { yield* this._map.entries(); }
    *[Symbol.iterator]() { yield* this._map.entries(); }
    forEach(callback, thisArg) {
      if (typeof callback !== 'function') throw argType('"callback" argument', 'must be of type function', callback);
      for (const [name, entry] of this._map) callback.call(thisArg, entry, name, this);
    }
    _put(entry) {
      if (this._map.has(entry.name)) this._map.set(entry.name, entry);
      else this._map.set(entry.name, entry);
      return entry;
    }
    addEntry(entry) {
      if (!isEntry(entry)) throw argType('"entry" argument', 'must be an instance of ZipEntry', entry);
      return this._put(entry);
    }
    async add(name, data, options) { return this._put(buildEntry(name, data, options)); }
    addSync(name, data, options) { return this._put(buildEntry(name, data, options)); }
    _commentArg(commentOrOptions) {
      if (commentOrOptions === undefined) return this._comment;
      if (typeof commentOrOptions === 'object' && commentOrOptions !== null && commentOrOptions.comment === undefined) {
        return { ...commentOrOptions, comment: this._comment };
      }
      return commentOrOptions;
    }
    async toBuffer(commentOrOptions) {
      const chunks = [];
      for await (const c of serializeAsync([...this._map.values()], this._commentArg(commentOrOptions), [])) chunks.push(c);
      return Buffer.concat(chunks);
    }
    toBufferSync(commentOrOptions) { return Buffer.concat([...serialize([...this._map.values()], this._commentArg(commentOrOptions))]); }
    [Symbol.dispose]() { this._map.clear(); }
  }
  class ExperimentalZipBuffer extends ZipBuffer {
    constructor(buffer) { warn(); super(buffer); }
  }

  const fsx = () => globalThis.fs;
  const TAIL_WINDOW = 22 + 0xffff + 0x10000 + 76;
  const closedError = () => invalidState('the ZipFile has been closed');
  const busyError = () => invalidState('an asynchronous operation on this ZipFile has not settled yet');
  const notWritable = () => coded(TypeError, 'ERR_ZIP_NOT_WRITABLE', 'this archive was not opened for writing');
  const kFileToken = Symbol('kZipFileToken');

  class ZipFileImpl {
    constructor(token, fd, writable) {
      if (token !== kFileToken) throw new TypeError('Illegal constructor');
      this._fd = fd;
      this._writable = writable;
      this._closed = false;
      this._pending = 0;
      this._queue = Promise.resolve();
      this._map = new Map();
      this._loc = new Map();
      this._load();
    }
    _readAt(pos, len) {
      const out = Buffer.alloc(len);
      let got = 0;
      while (got < len) {
        const n = fsx().readSync(this._fd, out, got, len - got, pos + got);
        if (!n) break;
        got += n;
      }
      return got < len ? out.subarray(0, got) : out;
    }
    _load() {
      const size = fsx().fstatSync(this._fd).size;
      const readAt = (pos, len) => this._readAt(pos, len);
      const tailLen = Math.min(size, TAIL_WINDOW);
      let res = parseArchive(this._readAt(size - tailLen, tailLen), size - tailLen, size, readAt, true);
      if (res.reread !== undefined) {
        res = parseArchive(this._readAt(res.reread, size - res.reread), res.reread, size, readAt, true);
      }
      for (const e of res.entries) {
        e._f.src = this;
        this._map.delete(e.name);
        this._map.set(e.name, e);
        this._loc.set(e, { offset: e._f.offset, keepFlags: true });
      }
      this._comment = res.comment;
      this._commentBytes = Buffer.from(res.commentBytes);
      this._cdStart = res.cdStartAbs;
      this._shift = res.shift;
      this._size = size;
    }
    readData(f) {
      if (this._closed) throw closedError();

      if (f.localError) throw f.localError;
      const raw = this._readAt(f.dataStart, f.csize);
      if (raw.length < f.csize) throw invalidArchive('unexpected end of file');
      return raw;
    }
    _open() { if (this._closed) throw closedError(); }
    _sync() { this._open(); if (this._pending) throw busyError(); }
    _mutable() { if (!this._writable) throw notWritable(); this._open(); }
    _enqueue(work) {
      this._pending++;
      const run = this._queue.then(() => { this._open(); return work(); });
      this._queue = run.then(() => {}, () => {});
      return run.then((v) => { this._pending--; return v; }, (e) => { this._pending--; throw e; });
    }
    get writable() { return this._writable; }
    get comment() { return this._comment; }
    get size() { this._open(); return this._map.size; }
    get [Symbol.toStringTag]() { return 'ZipFile'; }
    has(name) { this._open(); validateLookupName(name); return this._map.has(name); }
    _lookup(name) {
      validateLookupName(name);
      const e = this._map.get(name);
      if (!e) throw notFound(name);
      return e;
    }
    async get(name) { this._open(); return this._lookup(name); }
    getSync(name) { this._sync(); return this._lookup(name); }
    async stream(name, options) {
      this._open();
      const entry = this._lookup(name);
      return readableFrom(entry.contentIterator(options));
    }
    keys() { this._open(); return this._map.keys(); }
    *values() { this._open(); for (const e of this._map.values()) yield Promise.resolve(e); }
    *entries() { this._open(); for (const [n, e] of this._map) yield [n, Promise.resolve(e)]; }
    *valuesSync() { this._sync(); yield* this._map.values(); }
    *entriesSync() { this._sync(); yield* this._map.entries(); }
    *[Symbol.iterator]() { this._open(); for (const [n, e] of this._map) yield [n, Promise.resolve(e)]; }
    async *[Symbol.asyncIterator]() { this._open(); for (const e of this._map.values()) yield e; }
    forEach(callback, thisArg) {
      this._open();
      if (typeof callback !== 'function') throw argType('"callback" argument', 'must be of type function', callback);
      for (const [n, e] of this._map) callback.call(thisArg, Promise.resolve(e), n, this);
    }
    forEachSync(callback, thisArg) {
      this._sync();
      if (typeof callback !== 'function') throw argType('"callback" argument', 'must be of type function', callback);
      for (const [n, e] of this._map) callback.call(thisArg, e, n, this);
    }

    _writeDirectory(cdAt) {
      const list = [...this._map.values()];
      const recs = list.map((e) => {
        const rec = recordFor(e);
        rec.keepFlags = this._loc.get(e).keepFlags;
        return rec;
      });
      const rels = list.map((e) => this._loc.get(e).offset - this._shift);
      const extras = recs.map((rec, i) => centralExtraFor(rec, rels[i]));
      let cdSize = 0;
      for (let i = 0; i < recs.length; i++) cdSize += 46 + recs[i].f.nameBytes.length + extras[i].length + recs[i].f.commentBytes.length;
      const cdOffset = cdAt - this._shift;
      const buf = Buffer.alloc(cdSize + trailerLength(recs.length, cdSize, cdOffset, this._commentBytes));
      let o = 0;
      for (let i = 0; i < recs.length; i++) o += writeCentral(buf, o, recs[i], rels[i], extras[i]);
      writeTrailer(buf, o, recs.length, cdSize, cdOffset, this._commentBytes);
      fsx().writeSync(this._fd, buf, 0, buf.length, cdAt);
      fsx().ftruncateSync(this._fd, cdAt + buf.length);
      this._cdStart = cdAt;
      this._size = cdAt + buf.length;
    }

    _transact(mutate) {
      const savedTail = this._readAt(this._cdStart, this._size - this._cdStart);
      const saved = { map: new Map(this._map), loc: new Map(this._loc), cd: this._cdStart, size: this._size };
      try {
        return mutate();
      } catch (error) {
        this._map = saved.map; this._loc = saved.loc; this._cdStart = saved.cd; this._size = saved.size;
        try {
          fsx().writeSync(this._fd, savedTail, 0, savedTail.length, saved.cd);
          fsx().ftruncateSync(this._fd, saved.size);
        } catch {}
        throw error;
      }
    }
    _add(entry) {
      if (entry._f.pending || entry._f.consumed) throw invalidState('a streaming entry cannot be serialized synchronously');
      return this._transact(() => {
        const rec = recordFor(entry);
        const header = Buffer.alloc(localLength(rec));
        writeLocal(header, 0, rec);
        const raw = entry._f.raw || (entry._f.src ? entry._f.src.readData(entry._f) : EMPTY);
        const at = this._cdStart;
        fsx().writeSync(this._fd, header, 0, header.length, at);
        if (raw.length) fsx().writeSync(this._fd, raw, 0, raw.length, at + header.length);
        const prior = this._map.get(entry.name);
        if (prior) this._loc.delete(prior);
        this._map.set(entry.name, entry);
        this._loc.set(entry, { offset: at, keepFlags: false });
        this._writeDirectory(at + header.length + raw.length);
        return entry;
      });
    }
    _delete(name) {
      validateLookupName(name);
      if (!this._map.has(name)) return false;
      return this._transact(() => {
        const e = this._map.get(name);
        this._map.delete(name);
        this._loc.delete(e);
        this._writeDirectory(this._cdStart);
        return true;
      });
    }
    async add(name, data, options) {
      this._mutable();
      const entry = buildEntry(name, data, options);
      return this._enqueue(() => this._add(entry));
    }
    addSync(name, data, options) { this._mutable(); this._sync(); return this._add(buildEntry(name, data, options)); }
    async addEntry(entry) {
      this._mutable();
      if (!isEntry(entry)) throw argType('"entry" argument', 'must be an instance of ZipEntry', entry);
      if (entry._f.pending || entry._f.consumed) {
        return this._enqueue(async () => this._addStreamed(entry, await drain(entry)));
      }
      return this._enqueue(() => this._add(entry));
    }

    _addStreamed(entry, raw) {
      return this._transact(() => {
        const f = entry._f;
        const rec = recordFor(entry);
        const header = Buffer.alloc(localLength(rec));
        writeLocal(header, 0, rec);
        const desc = descriptor(f);
        const at = this._cdStart;
        fsx().writeSync(this._fd, header, 0, header.length, at);
        if (raw.length) fsx().writeSync(this._fd, raw, 0, raw.length, at + header.length);
        fsx().writeSync(this._fd, desc, 0, desc.length, at + header.length + raw.length);
        const prior = this._map.get(entry.name);
        if (prior) this._loc.delete(prior);
        f.streamed = false; f.consumed = false; f.source = null;
        f.src = this; f.dataStart = at + header.length; f.raw = null;
        this._map.set(entry.name, entry);
        this._loc.set(entry, { offset: at, keepFlags: true });
        this._writeDirectory(at + header.length + raw.length + desc.length);
        return entry;
      });
    }
    addEntrySync(entry) {
      this._mutable();
      this._sync();
      if (!isEntry(entry)) throw argType('"entry" argument', 'must be an instance of ZipEntry', entry);
      return this._add(entry);
    }
    async delete(name) { this._mutable(); return this._enqueue(() => this._delete(name)); }
    deleteSync(name) { this._mutable(); this._sync(); return this._delete(name); }
    compactSync() {
      this._sync();
      return Buffer.concat([...serialize([...this._map.values()], { comment: this._comment })]);
    }
    compact() {
      this._open();
      const list = [...this._map.values()];
      const comment = this._comment;
      return readableFrom((function* () { yield* serialize(list, { comment }); })());
    }
    async close() {
      if (this._closed) return;
      await this._queue;
      this._closeNow();
    }
    closeSync() {
      if (this._closed) return;
      if (this._pending) throw busyError();
      this._closeNow();
    }
    _closeNow() {
      if (this._closed) return;
      this._closed = true;
      fsx().closeSync(this._fd);
    }
    async [Symbol.asyncDispose]() { await this.close(); }
    [Symbol.dispose]() { this.closeSync(); }
  }
  Object.defineProperty(ZipFileImpl, 'name', { value: 'ZipFile' });

  const openOptions = (path, options) => {
    if (typeof path !== 'string') throw argType('"filename" argument', 'must be of type string', path);
    const opts = normalizeOptions(options);
    if (opts.writable !== undefined && typeof opts.writable !== 'boolean') {
      throw argType('"options.writable" property', 'must be of type boolean', opts.writable);
    }
    return opts.writable === true;
  };
  const openZipFile = (path, writable) => {
    const fd = fsx().openSync(path, writable ? 'r+' : 'r');
    try {
      return new ZipFileImpl(kFileToken, fd, writable);
    } catch (error) {
      try { fsx().closeSync(fd); } catch {}
      throw error;
    }
  };

  function ZipEntry() { return Object.create(ZipEntryImpl.prototype); }
  Object.defineProperty(ZipEntry, Symbol.hasInstance, { value: (v) => v instanceof ZipEntryImpl });
  const defineStatic = (target, name, fn, length) => {
    Object.defineProperty(fn, 'length', { value: length });
    Object.defineProperty(fn, 'name', { value: name });
    Object.defineProperty(target, name, { value: fn, writable: true, configurable: true });
  };
  defineStatic(ZipEntry, 'read', function read(buffer) { warn(); return readEntries(buffer); }, 1);
  defineStatic(ZipEntry, 'create', async function create(filename, data, options) { warn(); return buildEntry(filename, data, options); }, 3);
  defineStatic(ZipEntry, 'createSync', function createSync(filename, data, options) { warn(); return buildEntry(filename, data, options); }, 3);
  defineStatic(ZipEntry, 'createStream', function createStream_(filename, source, options) { warn(); return createStream(filename, source, options); }, 3);
  defineStatic(ZipEntry, 'createSymlink', function createSymlink_(name, target, options) { warn(); return createSymlink(name, target, options); }, 3);
  function ZipFile() { return Object.create(ZipFileImpl.prototype); }
  Object.defineProperty(ZipFile, Symbol.hasInstance, { value: (v) => v instanceof ZipFileImpl });
  defineStatic(ZipFile, 'open', async function open(path, options) { warn(); return openZipFile(path, openOptions(path, options)); }, 2);
  defineStatic(ZipFile, 'openSync', function openSync(path, options) { warn(); return openZipFile(path, openOptions(path, options)); }, 2);
  Object.defineProperty(ExperimentalZipBuffer, Symbol.hasInstance, { value: (v) => v instanceof ZipBuffer });

  Object.defineProperty(globalThis, '__cruft_zlib_zip_impl', {
    configurable: true, enumerable: false, writable: false,
    value: Object.freeze({
      ZipEntry, ZipBuffer: ExperimentalZipBuffer, ZipFile,
      createZipArchive, createZipArchiveSync, zipFiles, getMaxZipContentSize, setMaxZipContentSize,
      isEntry: (v) => v instanceof ZipEntryImpl,
      isBuffer: (v) => v instanceof ZipBuffer,
      isFile: (v) => v instanceof ZipFileImpl,
    }),
  });
})();
