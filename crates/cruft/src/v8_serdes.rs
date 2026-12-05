
use rusty_js_runtime::value::{InternalKind, ObjectRef, Value};
use rusty_js_runtime::{Runtime, RuntimeError};
use std::rc::Rc;
use std::time::Instant;

use crate::register::{make_callable, new_object};
use rusty_js_runtime::value::JsString;

const V8_SERDES_SOURCE: &str = r#"(function (native) {
'use strict';
const { brand, inspect, constructRequired } = native;
// Buffer is installed after node:v8; resolve it on first use.
let BufferCtor;
const B = () => (BufferCtor ??= native.buffer());
const tagOf = (v) => Object.prototype.toString.call(v);
const has = (fn, v) => { try { fn.call(v); return true; } catch { return false; } };
const getter = (C, name) => Object.getOwnPropertyDescriptor(C.prototype, name).get;
const abByteLength = getter(ArrayBuffer, 'byteLength');
const sabByteLength = typeof SharedArrayBuffer === 'function'
  ? getter(SharedArrayBuffer, 'byteLength') : null;
const VIEW_TAG = {
  '[object Int8Array]': 'b', '[object Uint8Array]': 'B', '[object Uint8ClampedArray]': 'C',
  '[object Int16Array]': 'w', '[object Uint16Array]': 'W', '[object Int32Array]': 'd',
  '[object Uint32Array]': 'D', '[object Float16Array]': 'h', '[object Float32Array]': 'f',
  '[object Float64Array]': 'F', '[object BigInt64Array]': 'q', '[object BigUint64Array]': 'Q',
  '[object DataView]': '?',
};
const VIEW_CTOR = {
  b: Int8Array, B: Uint8Array, C: Uint8ClampedArray, w: Int16Array, W: Uint16Array,
  d: Int32Array, D: Uint32Array, f: Float32Array, F: Float64Array, q: BigInt64Array,
  Q: BigUint64Array, '?': DataView,
};
if (typeof Float16Array === 'function') VIEW_CTOR.h = Float16Array;
const ERROR_PROTO_TAG = [
  [EvalError, 'E'], [RangeError, 'R'], [ReferenceError, 'F'], [SyntaxError, 'S'],
  [TypeError, 'T'], [URIError, 'U'],
];
const REGEXP_FLAGS = [['g', 1], ['i', 2], ['m', 4], ['y', 8], ['u', 16], ['s', 32],
  ['l', 64], ['d', 128], ['v', 256]];
const scratch = new DataView(new ArrayBuffer(8));
const C = (ch) => ch.charCodeAt(0);

// ---------------------------------------------------------------- writer
const SER = new WeakMap();
function serState(self) {
  const s = SER.get(self);
  if (s === undefined) throw new TypeError('Illegal invocation');
  return s;
}
function reserve(s, n) {
  if (s.len + n <= s.buf.length) return;
  let size = s.buf.length * 2;
  while (size < s.len + n) size *= 2;
  const next = new Uint8Array(size);
  next.set(s.buf.subarray(0, s.len));
  s.buf = next;
}
function byte(s, b) { reserve(s, 1); s.buf[s.len++] = b; }
function varint(s, n) {
  while (n >= 128) { byte(s, (n % 128) | 128); n = Math.floor(n / 128); }
  byte(s, n);
}
function varintSize(n) { let k = 1; while (n >= 128) { n = Math.floor(n / 128); k++; } return k; }
function double(s, v) {
  scratch.setFloat64(0, v, true);
  for (let i = 0; i < 8; i++) byte(s, scratch.getUint8(i));
}
function raw(s, bytes) {
  reserve(s, bytes.length);
  s.buf.set(bytes, s.len);
  s.len += bytes.length;
}
function cloneError(self, message) {
  return self._getDataCloneError.call(self, message);
}
function writeBigIntDigits(s, v) {
  const negative = v < 0n;
  let magnitude = negative ? -v : v;
  const words = [];
  while (magnitude > 0n) { words.push(magnitude & 0xffffffffffffffffn); magnitude >>= 64n; }
  varint(s, words.length * 16 + (negative ? 1 : 0));
  for (const word of words) {
    let w = word;
    for (let i = 0; i < 8; i++) { byte(s, Number(w & 0xffn)); w >>= 8n; }
  }
}
function writeString(s, v) {
  let oneByte = true;
  for (let i = 0; i < v.length; i++) if (v.charCodeAt(i) > 0xff) { oneByte = false; break; }
  if (oneByte) {
    byte(s, C('"'));
    varint(s, v.length);
    for (let i = 0; i < v.length; i++) byte(s, v.charCodeAt(i));
    return;
  }
  const byteLength = v.length * 2;
  if ((s.len + 1 + varintSize(byteLength)) & 1) byte(s, 0);
  byte(s, C('c'));
  varint(s, byteLength);
  for (let i = 0; i < v.length; i++) {
    const code = v.charCodeAt(i);
    byte(s, code & 0xff);
    byte(s, code >> 8);
  }
}
function writeNumber(s, v) {
  if (Number.isInteger(v) && v >= -2147483648 && v <= 2147483647 && !Object.is(v, -0)) {
    byte(s, C('I'));
    varint(s, ((v << 1) ^ (v >> 31)) >>> 0);
  } else {
    byte(s, C('N'));
    double(s, v);
  }
}
const isArrayIndex = (key) => {
  const n = Number(key);
  return String(n >>> 0) === key && n !== 4294967295;
};
function writeKey(self, s, key) {
  if (isArrayIndex(key)) writeNumber(s, Number(key));
  else writeString(s, key);
}
function writeProperties(self, s, v, keys) {
  let count = 0;
  for (const key of keys) {
    if (!Object.prototype.propertyIsEnumerable.call(v, key)) continue;
    writeKey(self, s, key);
    writeValue(self, s, v[key]);
    count++;
  }
  return count;
}
function writeHost(self, s, v) {
  byte(s, C('\\'));
  if (typeof self._writeHostObject !== 'function') {
    throw cloneError(self, `Unserializable host object: ${inspect(v)}`);
  }
  self._writeHostObject(v);
}
function writeValue(self, s, v) {
  switch (typeof v) {
    case 'undefined': byte(s, C('_')); return;
    case 'boolean': byte(s, C(v ? 'T' : 'F')); return;
    case 'number': writeNumber(s, v); return;
    case 'bigint': byte(s, C('Z')); writeBigIntDigits(s, v); return;
    case 'string': writeString(s, v); return;
    case 'symbol': throw cloneError(self, `${String(v)} could not be cloned.`);
    case 'function':
      throw cloneError(self, `${Function.prototype.toString.call(v)} could not be cloned.`);
  }
  if (v === null) { byte(s, C('0')); return; }
  const kind = brand(v);
  if (kind === 'proxy') throw cloneError(self, '#<Object> could not be cloned.');
  const isView = ArrayBuffer.isView(v);
  // A view's backing buffer is written (and numbered) before the view.
  if (isView && !s.viewsAsHost && !s.ids.has(v)) writeValue(self, s, v.buffer);
  const seen = s.ids.get(v);
  if (seen !== undefined) { byte(s, C('^')); varint(s, seen); return; }
  s.ids.set(v, s.next++);
  if (isView) {
    if (s.viewsAsHost) return writeHost(self, s, v);
    byte(s, C('V'));
    byte(s, C(VIEW_TAG[tagOf(v)] || '?'));
    varint(s, v.byteOffset);
    varint(s, v.byteLength);
    varint(s, 0);
    return;
  }
  if (kind === 'host') return writeHost(self, s, v);
  if (Array.isArray(v)) {
    const length = v.length;
    const keys = Object.keys(v);
    let dense = true;
    for (let i = 0; i < length; i++) if (!Object.prototype.hasOwnProperty.call(v, i)) { dense = false; break; }
    if (dense) {
      byte(s, C('A'));
      varint(s, length);
      for (let i = 0; i < length; i++) writeValue(self, s, v[i]);
      const count = writeProperties(self, s, v, keys.filter((key) => !isArrayIndex(key)));
      byte(s, C('$')); varint(s, count); varint(s, length);
    } else {
      byte(s, C('a'));
      varint(s, length);
      const count = writeProperties(self, s, v, keys);
      byte(s, C('@')); varint(s, count); varint(s, length);
    }
    return;
  }
  switch (kind) {
    case 'number': byte(s, C('n')); double(s, Number.prototype.valueOf.call(v)); return;
    case 'string': byte(s, C('s')); writeString(s, String.prototype.valueOf.call(v)); return;
    case 'boolean': byte(s, C(Boolean.prototype.valueOf.call(v) ? 'y' : 'x')); return;
    case 'bigint': byte(s, C('z')); writeBigIntDigits(s, BigInt.prototype.valueOf.call(v)); return;
    case 'regexp': {
      byte(s, C('R'));
      writeString(s, v.source);
      let flags = 0;
      for (const [ch, bit] of REGEXP_FLAGS) if (v.flags.includes(ch)) flags |= bit;
      varint(s, flags);
      return;
    }
    case 'error': {
      byte(s, C('r'));
      for (const [Ctor, tag] of ERROR_PROTO_TAG) {
        if (Object.getPrototypeOf(v) === Ctor.prototype) { byte(s, C(tag)); break; }
      }
      const message = Object.getOwnPropertyDescriptor(v, 'message');
      if (message !== undefined && 'value' in message) {
        byte(s, C('m'));
        writeString(s, String(message.value));
      }
      const stack = v.stack;
      if (typeof stack === 'string') { byte(s, C('s')); writeString(s, stack); }
      const cause = Object.getOwnPropertyDescriptor(v, 'cause');
      if (cause !== undefined && 'value' in cause) {
        byte(s, C('c'));
        writeValue(self, s, cause.value);
      }
      byte(s, C('.'));
      return;
    }
    case 'other': break;
    default: throw cloneError(self, `#<${constructorName(v)}> could not be cloned.`);
  }
  if (has(Date.prototype.getTime, v)) { byte(s, C('D')); double(s, Date.prototype.getTime.call(v)); return; }
  if (has(Map.prototype.has, v)) {
    byte(s, C(';'));
    let count = 0;
    for (const [key, value] of Map.prototype.entries.call(v)) {
      writeValue(self, s, key); writeValue(self, s, value); count += 2;
    }
    byte(s, C(':')); varint(s, count);
    return;
  }
  if (has(Set.prototype.has, v)) {
    byte(s, C('\''));
    let count = 0;
    for (const value of Set.prototype.values.call(v)) { writeValue(self, s, value); count++; }
    byte(s, C(',')); varint(s, count);
    return;
  }
  if (has(abByteLength, v)) {
    const length = abByteLength.call(v);
    byte(s, C('B'));
    varint(s, length);
    raw(s, new Uint8Array(v, 0, length));
    return;
  }
  if (sabByteLength !== null && has(sabByteLength, v)) {
    throw cloneError(self, '#<SharedArrayBuffer> could not be cloned.');
  }
  for (const probe of [WeakMap.prototype.has, WeakSet.prototype.has]) {
    if (has(probe, v)) throw cloneError(self, `#<${constructorName(v)}> could not be cloned.`);
  }
  byte(s, C('o'));
  const count = writeProperties(self, s, v, Object.keys(v));
  byte(s, C('{')); varint(s, count);
}
function constructorName(v) {
  const tag = tagOf(v).slice(8, -1);
  try {
    const ctor = v.constructor;
    if (typeof ctor === 'function' && typeof ctor.name === 'string' && ctor.name) return ctor.name;
  } catch {}
  return tag;
}

function Serializer() {
  if (new.target === undefined) throw constructRequired('Serializer');
  SER.set(this, { buf: new Uint8Array(64), len: 0, ids: new Map(), next: 0, viewsAsHost: false });
}
Object.defineProperties(Serializer.prototype, Object.getOwnPropertyDescriptors({
  writeHeader() { const s = serState(this); byte(s, 0xff); varint(s, 15); },
  writeValue(value) { writeValue(this, serState(this), value); return true; },
  releaseBuffer() {
    const s = serState(this);
    const out = B().from(s.buf.subarray(0, s.len));
    s.buf = new Uint8Array(64); s.len = 0;
    return out;
  },
  transferArrayBuffer(id, arrayBuffer) { serState(this); },
  writeUint32(value) { varint(serState(this), value >>> 0); },
  writeUint64(hi, lo) { varint(serState(this), (hi >>> 0) * 4294967296 + (lo >>> 0)); },
  writeDouble(value) { double(serState(this), Number(value)); },
  writeRawBytes(source) {
    if (!ArrayBuffer.isView(source)) throw new TypeError('source must be a TypedArray or a DataView');
    raw(serState(this), new Uint8Array(source.buffer, source.byteOffset, source.byteLength));
  },
  _setTreatArrayBufferViewsAsHostObjects(flag) { serState(this).viewsAsHost = !!flag; },
}));
for (const key of Object.getOwnPropertyNames(Serializer.prototype)) {
  if (key !== 'constructor') Object.defineProperty(Serializer.prototype, key, { enumerable: false });
}
Object.defineProperty(Serializer.prototype, '_getDataCloneError',
  { value: Error, writable: true, configurable: true, enumerable: false });

// ---------------------------------------------------------------- reader
const DES = new WeakMap();
native.bootstrapWeakCollections = [SER, DES];
function desState(self) {
  const d = DES.get(self);
  if (d === undefined) throw new TypeError('Illegal invocation');
  return d;
}
function failure(what) { return new Error(`${what}() failed`); }
function readByte(d) {
  if (d.pos >= d.bytes.length) throw new Error('Unable to deserialize cloned data.');
  return d.bytes[d.pos++];
}
function peekByte(d) { return d.pos < d.bytes.length ? d.bytes[d.pos] : -1; }
function readVarint(d) {
  let result = 0, scale = 1, b;
  do {
    b = readByte(d);
    result += (b & 0x7f) * scale;
    scale *= 128;
  } while (b & 0x80);
  return result;
}
function readDouble(d) {
  if (d.pos + 8 > d.bytes.length) throw new Error('Unable to deserialize cloned data.');
  for (let i = 0; i < 8; i++) scratch.setUint8(i, d.bytes[d.pos + i]);
  d.pos += 8;
  return scratch.getFloat64(0, true);
}
function readRaw(d, length) {
  if (d.pos + length > d.bytes.length) throw new Error('Unable to deserialize cloned data.');
  const out = d.bytes.subarray(d.pos, d.pos + length);
  d.pos += length;
  return out;
}
function readBigIntDigits(d) {
  const bitfield = readVarint(d);
  const byteLength = Math.floor(bitfield / 2);
  const bytes = readRaw(d, byteLength);
  let value = 0n;
  for (let i = byteLength - 1; i >= 0; i--) value = (value << 8n) | BigInt(bytes[i]);
  return bitfield & 1 ? -value : value;
}
function readTag(d) {
  let tag;
  do { tag = readByte(d); } while (tag === 0);
  return tag;
}
function readStringValue(self, d) {
  const value = readValue(self, d);
  if (typeof value !== 'string') throw new Error('Unable to deserialize cloned data.');
  return value;
}
function latin1(bytes) {
  let out = '';
  for (let i = 0; i < bytes.length; i++) out += String.fromCharCode(bytes[i]);
  return out;
}
function readProperties(self, d, target, endTag) {
  let count = 0;
  while (peekAfterPadding(d) !== endTag) {
    const key = readValue(self, d);
    const value = readValue(self, d);
    Object.defineProperty(target, String(key),
      { value, writable: true, enumerable: true, configurable: true });
    count++;
  }
  readTag(d);
  return count;
}
function peekAfterPadding(d) {
  while (peekByte(d) === 0) d.pos++;
  return peekByte(d);
}
function addId(d, value) { d.objects.push(value); return value; }
function readValue(self, d) {
  const tag = String.fromCharCode(readTag(d));
  switch (tag) {
    case '?': readVarint(d); return readValue(self, d);
    case '_': return undefined;
    case '0': return null;
    case 'T': return true;
    case 'F': return false;
    case 'I': { const z = readVarint(d); return (z % 2 ? -(z + 1) / 2 : z / 2); }
    case 'U': return readVarint(d);
    case 'N': return readDouble(d);
    case 'Z': return readBigIntDigits(d);
    case '"': return latin1(readRaw(d, readVarint(d)));
    case 'S': return new TextDecoder().decode(readRaw(d, readVarint(d)));
    case 'c': {
      const bytes = readRaw(d, readVarint(d));
      let out = '';
      for (let i = 0; i + 1 < bytes.length; i += 2) out += String.fromCharCode(bytes[i] | (bytes[i + 1] << 8));
      return out;
    }
    case '^': {
      const id = readVarint(d);
      if (id >= d.objects.length) throw new Error('Unable to deserialize cloned data.');
      return d.objects[id];
    }
    case 'o': {
      const object = addId(d, {});
      const count = readProperties(self, d, object, C('{'));
      if (readVarint(d) !== count) throw new Error('Unable to deserialize cloned data.');
      return object;
    }
    case 'A': {
      const length = readVarint(d);
      const array = addId(d, new Array(length));
      for (let i = 0; i < length; i++) {
        if (peekAfterPadding(d) === C('-')) { d.pos++; continue; }
        array[i] = readValue(self, d);
      }
      readProperties(self, d, array, C('$'));
      readVarint(d); readVarint(d);
      return array;
    }
    case 'a': {
      const length = readVarint(d);
      const array = addId(d, new Array(length));
      readProperties(self, d, array, C('@'));
      readVarint(d); readVarint(d);
      return array;
    }
    case 'D': return addId(d, new Date(readDouble(d)));
    case 'y': return addId(d, Object(true));
    case 'x': return addId(d, Object(false));
    case 'n': return addId(d, Object(readDouble(d)));
    case 'z': return addId(d, Object(readBigIntDigits(d)));
    case 's': { const id = d.objects.length; d.objects.push(undefined);
      const value = Object(readStringValue(self, d)); d.objects[id] = value; return value; }
    case 'R': {
      const id = d.objects.length; d.objects.push(undefined);
      const source = readStringValue(self, d);
      const bits = readVarint(d);
      let flags = '';
      for (const [ch, bit] of REGEXP_FLAGS) if (bits & bit) flags += ch;
      const value = new RegExp(source, flags.replace('l', ''));
      d.objects[id] = value;
      return value;
    }
    case ';': {
      const map = addId(d, new Map());
      let count = 0;
      while (peekAfterPadding(d) !== C(':')) {
        const key = readValue(self, d);
        map.set(key, readValue(self, d));
        count += 2;
      }
      readTag(d);
      if (readVarint(d) !== count) throw new Error('Unable to deserialize cloned data.');
      return map;
    }
    case '\'': {
      const set = addId(d, new Set());
      let count = 0;
      while (peekAfterPadding(d) !== C(',')) { set.add(readValue(self, d)); count++; }
      readTag(d);
      if (readVarint(d) !== count) throw new Error('Unable to deserialize cloned data.');
      return set;
    }
    case 'B': {
      const length = readVarint(d);
      const buffer = new ArrayBuffer(length);
      new Uint8Array(buffer).set(readRaw(d, length));
      addId(d, buffer);
      if (peekAfterPadding(d) === C('V')) { d.pos++; return readView(d, buffer); }
      return buffer;
    }
    case 't': {
      const id = readVarint(d);
      const buffer = d.transfers.get(id);
      if (buffer === undefined) throw new Error('Unable to deserialize cloned data.');
      addId(d, buffer);
      if (peekAfterPadding(d) === C('V')) { d.pos++; return readView(d, buffer); }
      return buffer;
    }
    case 'r': {
      const id = d.objects.length; d.objects.push(undefined);
      let Ctor = Error, message, stack, hasCause = false, cause;
      for (;;) {
        const sub = String.fromCharCode(readTag(d));
        if (sub === '.') break;
        const proto = ERROR_PROTO_TAG.find(([, t]) => t === sub);
        if (proto) { Ctor = proto[0]; continue; }
        if (sub === 'm') message = readStringValue(self, d);
        else if (sub === 's') stack = readStringValue(self, d);
        else if (sub === 'c') { hasCause = true; cause = readValue(self, d); }
        else throw new Error('Unable to deserialize cloned data.');
      }
      const error = Object.create(Ctor.prototype);
      if (message !== undefined) {
        Object.defineProperty(error, 'message', { value: message, writable: true, configurable: true });
      }
      Object.defineProperty(error, 'stack', { value: stack, writable: true, configurable: true });
      if (hasCause) {
        Object.defineProperty(error, 'cause', { value: cause, writable: true, configurable: true });
      }
      d.objects[id] = error;
      return error;
    }
    case '\\': {
      const id = d.objects.length; d.objects.push(undefined);
      if (typeof self._readHostObject !== 'function') {
        throw new Error('Unable to deserialize cloned data.');
      }
      const value = self._readHostObject();
      if (value === null || (typeof value !== 'object' && typeof value !== 'function')) {
        throw new Error('Unable to deserialize cloned data.');
      }
      d.objects[id] = value;
      return value;
    }
    default:
      throw new Error('Unable to deserialize cloned data.');
  }
}
function readView(d, buffer) {
  const sub = String.fromCharCode(readByte(d));
  const byteOffset = readVarint(d);
  const byteLength = readVarint(d);
  if (d.version >= 14) readVarint(d);
  const Ctor = VIEW_CTOR[sub];
  if (Ctor === undefined) throw new Error('Unable to deserialize cloned data.');
  const view = Ctor === DataView
    ? new DataView(buffer, byteOffset, byteLength)
    : new Ctor(buffer, byteOffset, byteLength / Ctor.BYTES_PER_ELEMENT);
  return addId(d, view);
}

function Deserializer(buffer) {
  if (new.target === undefined) throw constructRequired('Deserializer');
  if (!ArrayBuffer.isView(buffer)) throw new TypeError('buffer must be a TypedArray or a DataView');
  Object.defineProperty(this, 'buffer',
    { value: buffer, writable: true, enumerable: true, configurable: true });
  DES.set(this, {
    bytes: new Uint8Array(buffer.buffer, buffer.byteOffset, buffer.byteLength),
    pos: 0, version: 0, objects: [], transfers: new Map(),
  });
}
Object.defineProperties(Deserializer.prototype, Object.getOwnPropertyDescriptors({
  readHeader() {
    const d = desState(this);
    if (peekByte(d) === 0xff) {
      d.pos++;
      d.version = readVarint(d);
      if (d.version > 15) throw new Error('Unable to deserialize cloned data due to invalid or unsupported version.');
    }
    return true;
  },
  readValue() { return readValue(this, desState(this)); },
  getWireFormatVersion() { return desState(this).version; },
  transferArrayBuffer(id, arrayBuffer) { desState(this).transfers.set(id >>> 0, arrayBuffer); },
  readUint32() {
    const d = desState(this);
    try { return readVarint(d) >>> 0; } catch { throw failure('ReadUint32'); }
  },
  readUint64() {
    const d = desState(this);
    let value;
    try { value = readVarint(d); } catch { throw failure('ReadUint64'); }
    return [Math.floor(value / 4294967296) >>> 0, value % 4294967296];
  },
  readDouble() {
    const d = desState(this);
    try { return readDouble(d); } catch { throw failure('ReadDouble'); }
  },
  _readRawBytes(length) {
    const d = desState(this);
    const offset = d.pos;
    try { readRaw(d, length); } catch { throw failure('ReadRawBytes'); }
    return offset;
  },
  readRawBytes(length) {
    const offset = this._readRawBytes(length);
    return B().from(this.buffer.buffer, this.buffer.byteOffset + offset, length);
  },
}));
for (const key of Object.getOwnPropertyNames(Deserializer.prototype)) {
  if (key !== 'constructor') Object.defineProperty(Deserializer.prototype, key, { enumerable: false });
}

// ------------------------------------------------- Node's default layer
function viewTypeToIndex(view) {
  switch (tagOf(view)) {
    case '[object Int8Array]': return 0;
    case '[object Uint8Array]': return 1;
    case '[object Uint8ClampedArray]': return 2;
    case '[object Int16Array]': return 3;
    case '[object Uint16Array]': return 4;
    case '[object Int32Array]': return 5;
    case '[object Uint32Array]': return 6;
    case '[object Float32Array]': return 7;
    case '[object Float64Array]': return 8;
    case '[object DataView]': return 9;
    case '[object BigInt64Array]': return 11;
    case '[object BigUint64Array]': return 12;
    case '[object Float16Array]': return 13;
  }
  return -1;
}
const INDEX_TO_VIEW = [Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array,
  Int32Array, Uint32Array, Float32Array, Float64Array, DataView, null, BigInt64Array,
  BigUint64Array, typeof Float16Array === 'function' ? Float16Array : undefined];

class DefaultSerializer extends Serializer {
  constructor() {
    super();
    this._setTreatArrayBufferViewsAsHostObjects(true);
  }
  _writeHostObject(view) {
    let index = 10;
    if (view.constructor !== B()) {
      index = viewTypeToIndex(view);
      if (index === -1) {
        throw new this._getDataCloneError(`Unserializable host object: ${inspect(view)}`);
      }
    }
    this.writeUint32(index);
    this.writeUint32(view.byteLength);
    this.writeRawBytes(new Uint8Array(view.buffer, view.byteOffset, view.byteLength));
  }
}

class DefaultDeserializer extends Deserializer {
  _readHostObject() {
    const index = this.readUint32();
    const Ctor = index === 10 ? B() : INDEX_TO_VIEW[index];
    if (Ctor === undefined) throw new Error('Unable to deserialize cloned data.');
    const byteLength = this.readUint32();
    const byteOffset = this._readRawBytes(byteLength);
    const BYTES_PER_ELEMENT = Ctor.BYTES_PER_ELEMENT || 1;
    const offset = this.buffer.byteOffset + byteOffset;
    if (offset % BYTES_PER_ELEMENT === 0) {
      return Ctor === B()
        ? B().from(this.buffer.buffer, offset, byteLength)
        : new Ctor(this.buffer.buffer, offset, byteLength / BYTES_PER_ELEMENT);
    }
    const copy = new Uint8Array(byteLength);
    copy.set(new Uint8Array(this.buffer.buffer, offset, byteLength));
    return new Ctor(copy.buffer, 0, byteLength / BYTES_PER_ELEMENT);
  }
}

function serialize(value) {
  const ser = new DefaultSerializer();
  ser.writeHeader();
  ser.writeValue(value);
  return ser.releaseBuffer();
}
function deserialize(buffer) {
  const des = new DefaultDeserializer(buffer);
  des.readHeader();
  return des.readValue();
}
return { Serializer, Deserializer, DefaultSerializer, DefaultDeserializer, serialize, deserialize };
})"#;

pub(crate) const STARTUP_SNAPSHOT_V8_SERDES_ARTIFACT: &str = "node:v8-serdes-factory";

const STARTUP_SNAPSHOT_V8_SERDES_WEAK_COLLECTIONS: &str =
    "__cruft_v8_serdes_bootstrap_weak_collections";

pub(crate) fn startup_snapshot_v8_serdes_bootstrap_weak_collections(
    rt: &Runtime,
) -> Option<Vec<ObjectRef>> {
    let global = rt.global_object?;
    let Value::Object(namespace) = rt.object_get(global, "v8") else {
        return None;
    };
    let Value::Object(collections) =
        rt.object_get(namespace, STARTUP_SNAPSHOT_V8_SERDES_WEAK_COLLECTIONS)
    else {
        return None;
    };
    let length = match rt.object_get(collections, "length") {
        Value::Number(length) if length.is_finite() && length >= 0.0 => length as usize,
        _ => return None,
    };
    let mut result = Vec::with_capacity(length);
    for index in 0..length {
        let Value::Object(collection) = rt.object_get(collections, &index.to_string()) else {
            return None;
        };
        result.push(collection);
    }
    Some(result)
}

pub(crate) fn startup_snapshot_v8_serdes_factory_record() -> Result<Vec<u8>, String> {
    rusty_js_bytecode::compiler::set_template_source_salt(Some(
        "startup-snapshot:v8-serdes-factory".to_owned(),
    ));
    rusty_js_bytecode::compiler::set_eval_expression_completion_return(true);
    let compiled = rusty_js_bytecode::compile_script_goal_with_url(
        V8_SERDES_SOURCE,
        "node:internal/v8/serdes",
    );
    rusty_js_bytecode::compiler::set_eval_expression_completion_return(false);
    rusty_js_bytecode::compiler::set_template_source_salt(None);
    let compiled = compiled.map_err(|error| error.message)?;
    rusty_js_bytecode::StartupSnapshotScriptFactoryRecord::capture(&compiled)
        .and_then(|record| record.encode())
        .map_err(|error| format!("{error:?}"))
}

fn v8_serdes_brand(rt: &Runtime, value: &Value) -> &'static str {
    let Value::Object(id) = value else {
        return "other";
    };
    if matches!(
        rt.object_get(*id, "__cruft_noncloneable_native__"),
        Value::Boolean(true)
    ) {
        return "host";
    }
    match &rt.obj(*id).internal_kind {
        InternalKind::Proxy(_) => "proxy",
        InternalKind::Error => "error",
        InternalKind::RegExp(_) => "regexp",
        InternalKind::NumberWrapper(_) => "number",
        InternalKind::StringWrapper(_) => "string",
        InternalKind::BooleanWrapper(_) => "boolean",
        InternalKind::BigIntWrapper(_) => "bigint",
        InternalKind::Promise(_) => "promise",
        InternalKind::Generator(_) => "generator",
        _ => "other",
    }
}

pub fn install_v8_serdes(
    rt: &mut Runtime,
    ns: rusty_js_runtime::value::ObjectRef,
) -> Result<(), RuntimeError> {
    let mut phase_start = Instant::now();
    let native = new_object(rt);

    let _installer_roots =
        rt.push_temporary_value_roots(&[Value::Object(ns), Value::Object(native)]);
    let brand = make_callable(rt, "brand", |rt, args| {
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        Ok(Value::String(Rc::new(JsString::from(v8_serdes_brand(
            rt, &value,
        )))))
    });
    rt.object_set(native, "brand".into(), Value::Object(brand));
    let inspect = make_callable(rt, "inspect", |rt, args| {
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        Ok(Value::String(Rc::new(JsString::from(
            crate::util::inspect_default(rt, &value),
        ))))
    });
    rt.object_set(native, "inspect".into(), Value::Object(inspect));
    let construct_required = make_callable(rt, "constructRequired", |rt, args| {
        let name = match args.first() {
            Some(Value::String(name)) => name.as_str().to_string(),
            _ => String::new(),
        };
        Ok(
            match crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_CONSTRUCT_CALL_REQUIRED",
                &format!("Class constructor {name} cannot be invoked without 'new'"),
            ) {
                RuntimeError::Thrown(error) => error,
                _ => Value::Undefined,
            },
        )
    });
    rt.object_set(
        native,
        "constructRequired".into(),
        Value::Object(construct_required),
    );
    let factory = match rt
        .startup_snapshot_take_bootstrap_factory_artifact(STARTUP_SNAPSHOT_V8_SERDES_ARTIFACT)
    {
        Some(record) => {
            let module = record.materialize().map_err(|error| {
                RuntimeError::TypeError(format!("invalid startup V8 serializer factory: {error:?}"))
            })?;
            trace_v8_serdes_phase("v8.serdes.materialize", &mut phase_start);
            rt.run_compiled_script(&module, "node:internal/v8/serdes")?
        }
        None => match rt
            .startup_snapshot_take_bootstrap_artifact(STARTUP_SNAPSHOT_V8_SERDES_ARTIFACT)
        {
            Some(record) => {
                let record = rusty_js_bytecode::StartupSnapshotScriptFactoryRecord::decode(&record)
                    .map_err(|error| {
                        RuntimeError::TypeError(format!(
                            "invalid startup V8 serializer factory: {error:?}"
                        ))
                    })?;
                trace_v8_serdes_phase("v8.serdes.decode", &mut phase_start);
                let module = record.materialize().map_err(|error| {
                    RuntimeError::TypeError(format!(
                        "invalid startup V8 serializer factory: {error:?}"
                    ))
                })?;
                trace_v8_serdes_phase("v8.serdes.materialize", &mut phase_start);
                rt.run_compiled_script(&module, "node:internal/v8/serdes")?
            }
            None => {
                let evaluate = rt.global_get("eval");
                rt.call_function(
                    evaluate,
                    Value::Undefined,
                    vec![Value::String(Rc::new(JsString::from(V8_SERDES_SOURCE)))],
                )?
            }
        },
    };
    trace_v8_serdes_phase("v8.serdes.factory", &mut phase_start);
    let buffer = make_callable(rt, "buffer", |rt, _args| {
        let buffer = rt.global_get("Buffer");
        if !matches!(buffer, Value::Undefined) {
            return Ok(buffer);
        }
        let require = rt.global_get("require");
        let module = rt.call_function(
            require,
            Value::Undefined,
            vec![Value::String(Rc::new(JsString::from("buffer")))],
        )?;
        match module {
            Value::Object(module) => Ok(rt.object_get(module, "Buffer")),
            _ => Ok(Value::Undefined),
        }
    });
    rt.object_set(native, "buffer".into(), Value::Object(buffer));
    let exports = rt.call_function(factory, Value::Undefined, vec![Value::Object(native)])?;
    trace_v8_serdes_phase("v8.serdes.execute", &mut phase_start);
    if let Value::Object(collections) = rt.object_get(native, "bootstrapWeakCollections") {
        rt.set_engine_sentinel(
            ns,
            STARTUP_SNAPSHOT_V8_SERDES_WEAK_COLLECTIONS,
            Value::Object(collections),
        );
    } else {
        return Err(RuntimeError::TypeError(
            "invalid startup V8 serializer weak collection provenance".into(),
        ));
    }
    let Value::Object(exports) = exports else {
        return Ok(());
    };
    for name in [
        "Serializer",
        "Deserializer",
        "DefaultSerializer",
        "DefaultDeserializer",
        "deserialize",
    ] {
        let value = rt.object_get(exports, name);
        rt.object_set(ns, name.into(), value);
    }

    let walker = rt.object_get(exports, "serialize");
    rt.engine_helpers
        .insert("__cruft_v8_serialize_walker".into(), walker);
    let serialize = make_callable(rt, "serialize", |rt, args| {
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        if let Some(bytes) = encode_primitive(&value) {
            return Ok(crate::node_stubs::intrinsic_buffer_from_bytes(rt, &bytes));
        }
        let walker = rt
            .engine_helpers
            .get("__cruft_v8_serialize_walker")
            .cloned()
            .unwrap_or(Value::Undefined);
        rt.call_function(walker, Value::Undefined, vec![value])
    });
    rt.object_set(ns, "serialize".into(), Value::Object(serialize));
    trace_v8_serdes_phase("v8.serdes.publish", &mut phase_start);
    Ok(())
}

fn trace_v8_serdes_phase(phase: &str, phase_start: &mut Instant) {
    if matches!(
        std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
        Ok("1")
    ) {
        eprintln!(
            "CRUFT_STARTUP_SNAPSHOT_TRACE phase={phase} elapsed_ns={}",
            phase_start.elapsed().as_nanos()
        );
        *phase_start = Instant::now();
    }
}

fn push_varint(out: &mut Vec<u8>, mut n: u64) {
    while n >= 0x80 {
        out.push((n as u8 & 0x7f) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn encode_primitive(value: &Value) -> Option<Vec<u8>> {
    let mut out = vec![0xff, 15];
    match value {
        Value::Undefined => out.push(b'_'),
        Value::Null => out.push(b'0'),
        Value::Boolean(true) => out.push(b'T'),
        Value::Boolean(false) => out.push(b'F'),
        Value::Number(n) => {
            let n = *n;
            if n.fract() == 0.0
                && n >= i32::MIN as f64
                && n <= i32::MAX as f64
                && !(n == 0.0 && n.is_sign_negative())
            {
                let v = n as i32;
                out.push(b'I');
                push_varint(&mut out, ((v << 1) ^ (v >> 31)) as u32 as u64);
            } else {
                out.push(b'N');
                out.extend_from_slice(&n.to_le_bytes());
            }
        }
        Value::String(text) => {
            let text = text.as_str();
            let mut latin1 = Vec::with_capacity(text.len());
            for c in text.chars() {
                if (c as u32) > 0xff {
                    return None;
                }
                latin1.push(c as u32 as u8);
            }
            out.push(b'"');
            push_varint(&mut out, latin1.len() as u64);
            out.extend_from_slice(&latin1);
        }
        _ => return None,
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::encode_primitive;
    use rusty_js_runtime::value::{JsString, Value};
    use std::rc::Rc;

    fn hex(value: Value) -> String {
        encode_primitive(&value)
            .unwrap()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn primitive_bytes_match_v8() {
        assert_eq!(hex(Value::Undefined), "ff0f5f");
        assert_eq!(hex(Value::Number(42.0)), "ff0f4954");
        assert_eq!(hex(Value::Number(-1.0)), "ff0f4901");
        assert_eq!(hex(Value::Number(-0.0)), "ff0f4e0000000000000080");
        assert_eq!(hex(Value::Number(2f64.powi(31))), "ff0f4e000000000000e041");
        assert_eq!(
            hex(Value::String(Rc::new(JsString::from("foo")))),
            "ff0f2203666f6f"
        );
        assert_eq!(
            hex(Value::String(Rc::new(JsString::from("é")))),
            "ff0f2201e9"
        );
        assert!(encode_primitive(&Value::String(Rc::new(JsString::from("€")))).is_none());
    }
}
