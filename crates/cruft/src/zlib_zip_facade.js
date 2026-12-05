
(function () {
  'use strict';
  const zlib = globalThis.zlib;
  if (!zlib || zlib.ZipEntry) return;
  const load = () => {
    let impl = globalThis.__cruft_zlib_zip_impl;
    if (!impl) {
      (0, eval)(globalThis.__cruft_zlib_zip_source);
      impl = globalThis.__cruft_zlib_zip_impl;
    }
    return impl;
  };
  const loaded = () => globalThis.__cruft_zlib_zip_impl;
  const brand = (check, publicPrototype) => (v) => {
    if (v !== null && (typeof v === 'object' || typeof v === 'function')) {
      for (let prototype = Object.getPrototypeOf(v); prototype; prototype = Object.getPrototypeOf(prototype)) {
        if (prototype === publicPrototype) return true;
      }
    }
    const impl = loaded();
    return impl ? impl[check](v) : false;
  };
  const define = (target, name, fn) => {
    Object.defineProperty(fn, 'name', { value: '' });
    Object.defineProperty(fn, 'length', { value: 0 });
    Object.defineProperty(target, name, { value: fn, writable: true, configurable: true });
  };

  const ZipEntry = class ExperimentalZipEntry {};
  Object.defineProperty(ZipEntry, 'name', { value: 'ZipEntry' });
  Object.defineProperty(ZipEntry, Symbol.hasInstance, { value: brand('isEntry', ZipEntry.prototype) });

  for (const name of ['read', 'create', 'createSync', 'createStream', 'createSymlink']) {
    define(ZipEntry, name, function (a, b, c) { return load().ZipEntry[name](a, b, c); });
  }

  const ZipFile = class ExperimentalZipFile {
    constructor(fd, centralHeaders, prefix, centralDirectoryOffset, comment, writable) {

      if (centralHeaders === undefined) centralHeaders.length;
      return new (load().ZipFile)(fd, centralHeaders, prefix, centralDirectoryOffset, comment, writable);
    }
  };
  Object.defineProperty(ZipFile, 'name', { value: 'ZipFile' });
  Object.defineProperty(ZipFile, 'length', { value: 0 });
  Object.defineProperty(ZipFile, Symbol.hasInstance, { value: brand('isFile', ZipFile.prototype) });
  for (const name of ['open', 'openSync']) {
    define(ZipFile, name, function (...args) { return load().ZipFile[name](...args); });
  }

  class ZipBuffer {
    constructor(buffer) { return new (load().ZipBuffer)(buffer); }
  }
  Object.defineProperty(ZipBuffer, Symbol.hasInstance, { value: brand('isBuffer', ZipBuffer.prototype) });

  const exportsList = { ZipEntry, ZipBuffer, ZipFile };
  for (const name of ['createZipArchive', 'createZipArchiveSync', 'zipFiles', 'getMaxZipContentSize', 'setMaxZipContentSize']) {
    const fn = function (...args) { return load()[name](...args); };
    Object.defineProperty(fn, 'name', { value: '' });
    Object.defineProperty(fn, 'length', { value: 0 });
    exportsList[name] = fn;
  }
  for (const [name, value] of Object.entries(exportsList)) {
    Object.defineProperty(zlib, name, { value, enumerable: true, writable: false, configurable: true });
  }
})
