
(function () {
  'use strict';
  var native = globalThis.__cruft_mac_native;
  var crypto = globalThis.__cruft_mac_crypto;
  delete globalThis.__cruft_mac_native;
  delete globalThis.__cruft_mac_crypto;
  if (!native || !crypto) return;

  var MACS = ['blake2bmac', 'blake2smac', 'cmac', 'gmac', 'hmac', 'kmac-128',
    'kmac-256', 'kmac128', 'kmac256', 'poly1305', 'siphash'];
  var ALIASES = { 'kmac-128': 'kmac128', 'kmac-256': 'kmac256' };
  var ALLOWED = {
    hmac: ['digest'],
    cmac: ['cipher'],
    gmac: ['cipher', 'iv'],
    kmac128: ['outputLength', 'customization'],
    kmac256: ['outputLength', 'customization'],
    blake2bmac: ['outputLength', 'salt', 'customization'],
    blake2smac: ['outputLength', 'salt', 'customization'],
    siphash: ['outputLength'],
    poly1305: [],
  };
  var OPTION_NAMES = ['digest', 'cipher', 'iv', 'customization', 'salt', 'outputLength'];

  function codedError(Ctor, code, message) {
    var e = new Ctor(message);
    Object.defineProperty(e, 'code', { value: code, writable: true, configurable: true, enumerable: true });
    var name = Ctor.name;
    Object.defineProperty(e, 'name', { value: name + ' [' + code + ']', configurable: true, writable: true });
    void e.stack;
    delete e.name;
    return e;
  }

  function describe(value) {
    if (value === null) return ' Received null';
    if (value === undefined) return ' Received undefined';
    if (typeof value === 'function') return ' Received function ' + (value.name || '<anonymous>');
    if (typeof value === 'object') {
      var ctor = value.constructor && value.constructor.name;
      return ctor ? ' Received an instance of ' + ctor : ' Received [Object: null prototype]';
    }
    var shown = typeof value === 'string' ? "'" + value + "'" : String(value);
    if (typeof value === 'string' && value.length > 25) shown = "'" + value.slice(0, 25) + "...'";
    return ' Received type ' + typeof value + ' (' + shown + ')';
  }

  function invalidArgType(what, expected, value) {
    return codedError(TypeError, 'ERR_INVALID_ARG_TYPE', what + ' must be ' + expected + '.' + describe(value));
  }

  function isBufferSource(v) {
    return ArrayBuffer.isView(v) || v instanceof ArrayBuffer ||
      (typeof SharedArrayBuffer !== 'undefined' && v instanceof SharedArrayBuffer);
  }

  function toBytes(v) {
    if (v instanceof ArrayBuffer ||
        (typeof SharedArrayBuffer !== 'undefined' && v instanceof SharedArrayBuffer)) {
      return new Uint8Array(v);
    }
    return new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
  }

  function checkName(label, value) {
    if (value === '' || value.indexOf('\0') !== -1) {
      throw codedError(TypeError, 'ERR_INVALID_ARG_VALUE',
        label + ' must be non-empty and contain no NUL bytes. Received ' +
        JSON.stringify(value).replace(/^"|"$/g, "'").replace(/\\u0000/g, '\\x00'));
    }
  }

  function readOptions(options) {
    var out = {};
    for (var i = 0; i < OPTION_NAMES.length; i++) {
      var name = OPTION_NAMES[i];
      var value = options == null ? undefined : options[name];
      if (value === undefined) continue;
      var prop = 'The "options.' + name + '" property';
      if (name === 'digest' || name === 'cipher') {
        if (typeof value !== 'string') throw invalidArgType(prop, 'of type string', value);
        checkName("The property 'options." + name + "'", value);
      } else if (name === 'outputLength') {
        if (typeof value !== 'number') throw invalidArgType(prop, 'of type number', value);
        if (!Number.isInteger(value)) {
          throw codedError(RangeError, 'ERR_OUT_OF_RANGE',
            'The value of "options.outputLength" is out of range. It must be an integer. Received ' + value);
        }
        if (value < 0 || value > 4294967295) {
          throw codedError(RangeError, 'ERR_OUT_OF_RANGE',
            'The value of "options.outputLength" is out of range. It must be >= 0 && <= 4294967295. Received ' + value);
        }
      } else if (!isBufferSource(value)) {
        throw invalidArgType(prop, 'an instance of ArrayBuffer, Buffer, TypedArray, or DataView', value);
      }
      out[name] = value;
    }
    return out;
  }

  function macKeyBytes(key) {
    if (isBufferSource(key)) return toBytes(key);
    var KeyObject = crypto.KeyObject;
    if (KeyObject && key instanceof KeyObject && key.type === 'secret') {
      return toBytes(key.export());
    }
    throw invalidArgType('The "key" argument',
      'an instance of ArrayBuffer, Buffer, TypedArray, DataView, or KeyObject', key);
  }

  function finalizedError() {
    return codedError(Error, 'ERR_CRYPTO_MAC_FINALIZED', 'MAC already finalized');
  }

  var MacClass = null;
  function macClass() {
    if (MacClass) return MacClass;
    var stream = globalThis.process.getBuiltinModule('stream');
    var Transform = stream.Transform;
    function Mac(algorithm, key, params, streamOptions) {
      Transform.call(this, streamOptions);
      this._macAlgorithm = algorithm;
      this._macKey = key;
      this._macParams = params;
      this._macChunks = [];
      this._macFinalized = false;
    }
    Object.setPrototypeOf(Mac.prototype, Transform.prototype);
    Object.setPrototypeOf(Mac, Transform);
    Object.defineProperty(Mac.prototype, 'constructor', { value: Mac, writable: true, configurable: true });

    Mac.prototype.update = function update(data, inputEncoding) {
      if (this._macFinalized) throw finalizedError();
      if (typeof data === 'string') {
        if (inputEncoding !== undefined && inputEncoding !== null && typeof inputEncoding !== 'string') {
          throw invalidArgType('The "inputEncoding" argument', 'of type string', inputEncoding);
        }
        var enc = inputEncoding == null ? 'utf8' : inputEncoding;
        if (!Buffer.isEncoding(enc)) {
          throw codedError(TypeError, 'ERR_INVALID_ARG_VALUE',
            "The argument 'inputEncoding' is invalid. Received '" + enc + "'");
        }
        if (String(enc).toLowerCase() === 'hex' && data.length % 2 !== 0) {
          throw codedError(TypeError, 'ERR_INVALID_ARG_VALUE',
            "The argument 'encoding' is invalid for data of length " + data.length + ". Received 'hex'");
        }
        this._macChunks.push(Buffer.from(data, enc));
      } else if (ArrayBuffer.isView(data)) {
        if (inputEncoding !== undefined && inputEncoding !== null && typeof inputEncoding !== 'string') {
          throw invalidArgType('The "inputEncoding" argument', 'of type string', inputEncoding);
        }
        this._macChunks.push(Buffer.from(toBytes(data)));
      } else {
        throw invalidArgType('The "data" argument',
          'of type string or an instance of Buffer, TypedArray, or DataView', data);
      }
      return this;
    };

    Mac.prototype._macTag = function () {
      var p = this._macParams;
      this._macFinalized = true;
      var data = Buffer.concat(this._macChunks);
      this._macChunks = [];
      return native.run(this._macAlgorithm, this._macKey, data, p.digest, p.cipher,
        p.iv && toBytes(p.iv), p.customization && toBytes(p.customization),
        p.salt && toBytes(p.salt), p.outputLength);
    };

    Mac.prototype.final = function final(outputEncoding) {
      if (this._macFinalized) throw finalizedError();
      if (outputEncoding !== undefined && outputEncoding !== null && typeof outputEncoding !== 'string') {
        throw invalidArgType('The "outputEncoding" argument', 'of type string', outputEncoding);
      }
      var enc = outputEncoding == null ? 'buffer' : outputEncoding;
      if (enc !== 'buffer' && !Buffer.isEncoding(enc)) {
        throw codedError(TypeError, 'ERR_INVALID_ARG_VALUE',
          "The argument 'outputEncoding' is invalid. Received '" + enc + "'");
      }
      var tag = this._macTag();
      return enc === 'buffer' ? tag : tag.toString(enc);
    };

    Mac.prototype._transform = function (chunk, encoding, callback) {
      try {
        if (typeof chunk === 'string') this.update(chunk, encoding);
        else this.update(chunk);
        callback();
      } catch (err) {
        callback(err);
      }
    };

    Mac.prototype._flush = function (callback) {
      if (this._macFinalized) {
        this.destroy(finalizedError());
        return;
      }
      var tag;
      try {
        tag = this._macTag();
      } catch (err) {
        this.destroy(err);
        return;
      }
      if (tag.length > 0) this.push(tag);
      callback();
    };

    MacClass = Mac;
    return Mac;
  }

  function createMac(algorithm, key, options) {
    if (typeof algorithm !== 'string') {
      throw invalidArgType('The "algorithm" argument', 'of type string', algorithm);
    }
    checkName("The argument 'algorithm'", algorithm);
    var lower = algorithm.toLowerCase();
    var name = ALIASES[lower] || lower;
    if (!Object.prototype.hasOwnProperty.call(ALLOWED, name)) {
      throw codedError(TypeError, 'ERR_CRYPTO_INVALID_MAC', 'Invalid MAC: ' + algorithm);
    }
    var keyBytes = macKeyBytes(key);
    if (options !== undefined && (options === null || typeof options !== 'object')) {
      throw invalidArgType('The "options" argument', 'of type object', options);
    }
    var params = readOptions(options);
    var allowed = ALLOWED[name];
    for (var i = 0; i < OPTION_NAMES.length; i++) {
      var opt = OPTION_NAMES[i];
      if (params[opt] !== undefined && allowed.indexOf(opt) === -1) {
        throw codedError(TypeError, 'ERR_INVALID_ARG_VALUE',
          "The property 'options." + opt + "' is not supported by MAC " + name);
      }
    }
    var upper = name.toUpperCase();
    if (allowed.indexOf('digest') !== -1 && params.digest === undefined) {
      throw codedError(TypeError, 'ERR_INVALID_ARG_VALUE', "The property 'options.digest' is required for " + upper);
    }
    if (allowed.indexOf('cipher') !== -1 && params.cipher === undefined) {
      throw codedError(TypeError, 'ERR_INVALID_ARG_VALUE', "The property 'options.cipher' is required for " + upper);
    }
    if (name === 'gmac' && (params.iv === undefined || params.iv.byteLength === 0)) {
      throw codedError(TypeError, 'ERR_INVALID_ARG_VALUE', "The property 'options.iv' must be non-empty for GMAC");
    }

    var fixed = {};
    for (var j = 0; j < OPTION_NAMES.length; j++) {
      var o = OPTION_NAMES[j];
      var v = params[o];
      fixed[o] = (v !== undefined && typeof v === 'object') ? Buffer.from(toBytes(v)) : v;
    }
    var keyCopy = Buffer.from(keyBytes);
    native.run(name, keyCopy, undefined, fixed.digest, fixed.cipher, fixed.iv,
      fixed.customization, fixed.salt, fixed.outputLength);
    var streamOptions;
    if (options != null && options.highWaterMark !== undefined) {
      streamOptions = { highWaterMark: options.highWaterMark };
    }
    var Mac = macClass();
    return new Mac(name, keyCopy, fixed, streamOptions);
  }

  function getMacs() {
    return MACS.slice();
  }

  Object.defineProperty(createMac, 'name', { value: 'createMac' });
  Object.defineProperty(getMacs, 'name', { value: 'getMacs' });
  Object.defineProperty(crypto, 'createMac', { value: createMac, writable: true, configurable: true, enumerable: true });
  Object.defineProperty(crypto, 'getMacs', { value: getMacs, writable: true, configurable: true, enumerable: true });
})();
