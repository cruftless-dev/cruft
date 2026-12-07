
(function () {
  'use strict';

  var native = globalThis.__cruft_dtls_native;
  var getBuiltin = function (id) {
    return globalThis.process.getBuiltinModule(id);
  };

  var dgram = {
    createSocket: function (type) { return getBuiltin('node:dgram').createSocket(type); },
  };
  var crypto = {
    randomBytes: function (n) { return getBuiltin('node:crypto').randomBytes(n); },
  };
  var BufferCtor = globalThis.Buffer;

  function codedError(Ctor, code, message) {
    var e = new Ctor(message);
    e.code = code;
    return e;
  }
  function invalidArgType(name, expected, actual) {
    var got = actual === null ? 'null' : typeof actual;
    return codedError(TypeError, 'ERR_INVALID_ARG_TYPE',
      'The "' + name + '" argument must be ' + expected + '. Received ' + got);
  }
  function outOfRange(name, range, actual) {
    return codedError(RangeError, 'ERR_OUT_OF_RANGE',
      'The value of "' + name + '" is out of range. It must be ' + range + '. Received ' + String(actual));
  }

  function pemText(value, name) {
    if (typeof value === 'string') return value;
    if (value && typeof value === 'object' && typeof value.length === 'number') {
      return BufferCtor.from(value).toString('latin1');
    }
    throw invalidArgType(name, 'of type string or an instance of Buffer', value);
  }

  function normalizeAlpn(alpn, name) {
    if (alpn === undefined) return [];
    var out = [];
    if (Array.isArray(alpn)) {
      for (var i = 0; i < alpn.length; i++) {
        var p = alpn[i];
        if (typeof p !== 'string') throw invalidArgType(name + '[' + i + ']', 'of type string', p);
        var len = BufferCtor.byteLength(p);
        if (len < 1 || len > 255) throw outOfRange(name + '[' + i + ']', '>= 1 && <= 255 bytes', len);
        out.push(p);
      }
      return out;
    }
    if (alpn && typeof alpn === 'object' && typeof alpn.length === 'number') {
      var b = BufferCtor.from(alpn);
      var at = 0;
      while (at < b.length) {
        var n = b[at];
        if (n === 0 || at + 1 + n > b.length) {
          throw codedError(TypeError, 'ERR_INVALID_ARG_VALUE', 'The argument \'' + name + '\' is invalid wire-format ALPN data.');
        }
        out.push(b.toString('latin1', at + 1, at + 1 + n));
        at += 1 + n;
      }
      return out;
    }
    throw invalidArgType(name, 'an instance of Array or Buffer', alpn);
  }

  function closeSocket(socket, cb) {
    try {
      socket.unref();
    } catch (_) {}
    socket.close(cb);
  }

  function toBytes(data) {
    if (typeof data === 'string') return BufferCtor.from(data);
    return BufferCtor.from(data);
  }

  function now() {
    return globalThis.process.hrtime.bigint();
  }
  function makeCounters(names) {
    var c = {};
    for (var i = 0; i < names.length; i++) c[names[i]] = 0n;
    return c;
  }
  var SESSION_COUNTERS = ['createdAt', 'handshakeCompletedAt', 'closingAt', 'destroyedAt',
    'bytesSent', 'bytesReceived', 'messagesSent', 'messagesReceived',
    'packetsSent', 'packetsReceived', 'retransmitCount'];
  var ENDPOINT_COUNTERS = ['createdAt', 'destroyedAt', 'bytesSent', 'bytesReceived',
    'packetsSent', 'packetsReceived', 'clientSessions', 'serverSessions',
    'serverBusyCount', 'serverRejectedCount', 'serverRefusedCount'];
  function StatsView(owner, names) {
    var counters = owner._counters;
    for (var i = 0; i < names.length; i++) {
      (function (name) {
        Object.defineProperty(this, name, {
          enumerable: true,
          get: function () { return counters[name]; },
        });
      }).call(this, names[i]);
    }
    Object.defineProperty(this, 'isConnected', {
      enumerable: true,
      get: function () { return owner._statsConnected(); },
    });
  }

  StatsView.prototype.toJSON = function () {
    var out = {};
    var keys = Object.keys(this);
    for (var i = 0; i < keys.length; i++) {
      var v = this[keys[i]];
      if (keys[i] === 'isConnected') continue;
      out[keys[i]] = typeof v === 'bigint' ? v.toString() : v;
    }
    out.connected = this.isConnected;
    return out;
  };
  StatsView.prototype.toString = function () {
    return JSON.stringify(this.toJSON());
  };

  function DTLSSession(id, transmit, isServer) {
    this._id = id;
    this._counters = makeCounters(SESSION_COUNTERS);
    this._counters.createdAt = now();
    var counters = this._counters;
    this._transmit = function (d) {
      counters.packetsSent++;
      transmit(d);
    };
    this._timer = null;
    this._closed = false;
    this._connected = false;
    this._info = null;
    this._peerX509 = undefined;
    this.destroyed = false;
    this.isServer = !!isServer;
    this.onmessage = undefined;
    this.onhandshake = undefined;
    this.onerror = undefined;
    this.onkeylog = undefined;
    this.alpnProtocol = undefined;
    this.protocol = undefined;
    var self = this;
    this.opened = new Promise(function (resolve, reject) {
      self._resolveOpened = resolve;
      self._rejectOpened = reject;
    });
    this.opened.catch(function () {});
    this.closed = new Promise(function (resolve, reject) {
      self._resolveClosed = resolve;
      self._rejectClosed = reject;
    });
    this.closed.catch(function () {});
  }

  DTLSSession.prototype._statsConnected = function () {
    return !this._closed;
  };
  Object.defineProperty(DTLSSession.prototype, 'stats', {
    get: function () {
      if (!this._statsView) this._statsView = new StatsView(this, SESSION_COUNTERS);
      return this._statsView;
    },
  });

  Object.defineProperty(DTLSSession.prototype, 'authorized', {
    get: function () { return this._info && !this._closed ? this._info.authorized : false; },
  });

  Object.defineProperty(DTLSSession.prototype, 'authorizationError', {
    get: function () {
      if (this._closed) return undefined;
      return this._info ? this._info.authorizationError : 'HANDSHAKE_INCOMPLETE';
    },
  });
  Object.defineProperty(DTLSSession.prototype, 'cipher', {
    get: function () {
      if (!this._info) return undefined;
      return {
        name: this._info.cipher,
        standardName: this._info.cipherStandard,
        version: 'DTLSv1.2',
      };
    },
  });

  var sessionIdentities = new Map();
  function blobKey(buf) {
    return BufferCtor.from(buf.buffer, buf.byteOffset, buf.byteLength).toString('base64');
  }
  Object.defineProperty(DTLSSession.prototype, 'srtpProfile', {
    get: function () { return this._info ? this._info.srtpProfile : undefined; },
  });
  Object.defineProperty(DTLSSession.prototype, 'reused', {
    get: function () { return this._info ? this._info.resumed : false; },
  });
  Object.defineProperty(DTLSSession.prototype, 'session', {
    get: function () {
      if (this.isServer) return undefined;
      if (this._id !== 0 && this._connected) {
        var fresh = native.info(this._id);
        if (fresh && fresh.session) this._sessionBlob = BufferCtor.from(fresh.session);
      }
      var blob = this._sessionBlob;
      if (blob) sessionIdentities.set(blobKey(blob), this._identity);
      return blob;
    },
  });

  Object.defineProperty(DTLSSession.prototype, 'servername', {
    get: function () {
      if (this.isServer) return this._info ? this._info.servername : undefined;
      return this._servername;
    },
  });
  Object.defineProperty(DTLSSession.prototype, 'peerCertificate', {
    get: function () {
      var der = this._info && this._info.peerCertificateDer;
      if (!der) return undefined;
      var b64 = BufferCtor.from(der).toString('base64').replace(/(.{64})/g, '$1\n');
      return '-----BEGIN CERTIFICATE-----\n' + b64.replace(/\n$/, '') + '\n-----END CERTIFICATE-----\n';
    },
  });
  Object.defineProperty(DTLSSession.prototype, 'peerX509Certificate', {
    get: function () {
      var der = this._info && this._info.peerCertificateDer;
      if (!der) return undefined;
      if (this._peerX509 === undefined) {

        var X509Certificate = getBuiltin('node:crypto').X509Certificate;
        var ders = (this._info.peerCertificateChainDer || []).length ? this._info.peerCertificateChainDer : [der];
        var certs = ders.map(function (d) { return new X509Certificate(BufferCtor.from(d)); });
        for (var i = 0; i + 1 < certs.length; i++) {
          Object.defineProperty(certs[i], 'issuerCertificate', { value: certs[i + 1], configurable: true, enumerable: false, writable: false });
        }
        this._peerX509 = certs[0];
      }
      return this._peerX509;
    },
  });

  DTLSSession.prototype._startHandshakeTimer = function (ms) {
    if (typeof ms !== 'number' || !(ms > 0) || !isFinite(ms)) return;
    var self = this;
    this._handshakeTimer = setTimeout(function () {
      self._handshakeTimer = null;
      if (self._connected || self._closed) return;
      self._finish(codedError(Error, 'ERR_INVALID_STATE', 'DTLS handshake timeout'));
    }, ms);
  };

  DTLSSession.prototype._pump = function () {
    if (this._id === 0) return;
    var r = native.drain(this._id);
    if (!r) return;
    for (var i = 0; i < r.out.length; i++) this._transmit(r.out[i]);
    if (r.alpn !== undefined) this.alpnProtocol = r.alpn;
    for (var j = 0; j < r.events.length && this._id !== 0; j++) this._dispatch(r.events[j]);
    if (this._id === 0) return;
    this._arm(r.timeoutMs);
    if (r.closed && !this._closed) this._finish(null);
  };

  DTLSSession.prototype._dispatch = function (ev) {
    if (ev.type === 'handshake') {
      this._connected = true;
      this._counters.handshakeCompletedAt = now();
      if (this._handshakeTimer) {
        clearTimeout(this._handshakeTimer);
        this._handshakeTimer = null;
      }
      this.protocol = ev.protocol;
      if (ev.alpn !== undefined) this.alpnProtocol = ev.alpn;
      this._info = native.info(this._id) || null;
      if (this._info && this._info.session) this._sessionBlob = BufferCtor.from(this._info.session);
      if (typeof this.onhandshake === 'function') this.onhandshake(ev.protocol);
      this._resolveOpened({ protocol: ev.protocol, cipher: ev.cipher, alpnProtocol: this.alpnProtocol });
    } else if (ev.type === 'keylog') {

      if (typeof this.onkeylog === 'function') {
        try {
          this.onkeylog(ev.line);
        } catch (e) {
          if (typeof this.onerror === 'function') this.onerror(e);
          this._finish(e);
          if (this._id !== 0) {
            native.destroy(this._id);
            this._id = 0;
          }
        }
      }
    } else if (ev.type === 'psk') {
      this._answerPsk(ev.identity);
    } else if (ev.type === 'data') {
      this._counters.messagesReceived++;
      this._counters.bytesReceived += BigInt(ev.data.length);
      if (typeof this.onmessage === 'function') this.onmessage(ev.data);
    } else if (ev.type === 'peerclose') {
      this._finish(null);
    } else if (ev.type === 'error') {
      var code = /Peer certificate verification failed/.test(ev.message) ? 'ERR_INVALID_STATE' : 'ERR_DTLS_SESSION';

      var err = this._identityError || codedError(Error, code, ev.message);
      if (typeof this.onerror === 'function') this.onerror(err);
      this._finish(err);
    }
  };

  var PSK_MAX_IDENTITY = 128;
  var PSK_MAX_KEY = 256;
  function pskResultError(message) {
    return codedError(TypeError, 'ERR_INVALID_RETURN_VALUE', message);
  }
  DTLSSession.prototype._answerPsk = function (peerText) {
    var spec = this._pskSpec;
    var self = this;
    var id = this._id;
    if (this.isServer) {
      var key;
      try {
        if (spec && spec.map) key = spec.map.get(peerText);
        else if (spec && spec.fn) {
          var r = spec.fn(peerText);
          if (r === undefined || r === null) key = undefined;
          else if (ArrayBuffer.isView(r)) key = BufferCtor.from(r.buffer, r.byteOffset, r.byteLength);
          else if (typeof r === 'object' && ArrayBuffer.isView(r.key)) key = BufferCtor.from(r.key.buffer, r.key.byteOffset, r.key.byteLength);
          else throw pskResultError('The psk callback must return a Buffer, TypedArray, or DataView key');
        }
      } catch (e) {
        self._identityError = e;
        key = undefined;
      }
      native.providePsk(id, key);
      queueMicrotask(function () { self._pump(); });
      return;
    }
    var identity;
    var keyBytes;
    try {
      var out = spec && spec.fn ? spec.fn(peerText) : undefined;
      if (out === null || typeof out !== 'object') {
        throw pskResultError("The psk callback must return an object with a string 'identity' and a Buffer, TypedArray, or DataView 'key'");
      }
      var gotIdentity = out.identity;
      var gotKey = out.key;
      if (typeof gotIdentity !== 'string' || !ArrayBuffer.isView(gotKey)) {
        throw pskResultError("The psk callback must return an object with a string 'identity' and a Buffer, TypedArray, or DataView 'key'");
      }
      if (BufferCtor.byteLength(gotIdentity) > PSK_MAX_IDENTITY) throw pskResultError('The psk identity is too long');
      if (gotKey.byteLength > PSK_MAX_KEY) throw pskResultError('The psk key is too long');
      identity = gotIdentity;
      keyBytes = BufferCtor.from(gotKey.buffer, gotKey.byteOffset, gotKey.byteLength);
    } catch (e) {
      self._identityError = e;
      identity = undefined;
    }
    native.provideClientPsk(id, identity, keyBytes);
    queueMicrotask(function () { self._pump(); });
  };

  DTLSSession.prototype._arm = function (ms) {
    if (this._timer) {
      clearTimeout(this._timer);
      this._timer = null;
    }
    if (ms === null || ms === undefined || this._closed) return;
    var self = this;
    this._timer = setTimeout(function () {
      self._timer = null;
      if (self._id === 0) return;
      native.timeout(self._id);
      self._counters.retransmitCount++;
      self._pump();
    }, Math.max(1, ms));
  };

  DTLSSession.prototype._input = function (datagram) {
    if (this._id === 0) return;
    this._counters.packetsReceived++;
    native.input(this._id, datagram);
    this._pump();
  };

  DTLSSession.prototype._finish = function (error, rejectClosed) {
    if (this._closed) return;
    this._closed = true;
    this._counters.destroyedAt = now();
    if (this._timer) {
      clearTimeout(this._timer);
      this._timer = null;
    }
    if (this._handshakeTimer) {
      clearTimeout(this._handshakeTimer);
      this._handshakeTimer = null;
    }
    if (!this._connected) {
      this._rejectOpened(error || codedError(Error, 'ERR_INVALID_STATE', 'DTLS session closed before the handshake completed'));
    }
    if (this._id !== 0) {
      native.destroy(this._id);
      this._id = 0;
    }
    if (this._onfinish) this._onfinish();

    if (error && rejectClosed) this._rejectClosed(error);
    else this._resolveClosed();
  };

  var MAX_RECORD = 16384;

  DTLSSession.prototype.send = function (data) {
    if (this.destroyed) throw codedError(Error, 'ERR_INVALID_STATE', 'DTLS session is destroyed');
    if (this._closed || this._id === 0) {
      throw codedError(Error, 'ERR_INVALID_STATE', 'DTLS session is closed');
    }
    var bytes;
    if (typeof data === 'string') bytes = BufferCtor.from(data);
    else if (ArrayBuffer.isView(data)) bytes = BufferCtor.from(data.buffer, data.byteOffset, data.byteLength);
    else throw invalidArgType('data', 'of type string or an instance of Buffer, TypedArray, or DataView', data);
    if (!this._connected) {
      throw codedError(Error, 'ERR_INVALID_STATE', 'DTLS session cannot send before the handshake completes');
    }
    if (bytes.length > MAX_RECORD) {
      throw codedError(RangeError, 'ERR_OUT_OF_RANGE',
        'The message is ' + bytes.length + ' bytes, above the ' + MAX_RECORD + ' byte maximum for one DTLS record');
    }
    native.send(this._id, bytes);
    this._counters.messagesSent++;
    this._counters.bytesSent += BigInt(bytes.length);
    this._pump();
    return bytes.length;
  };

  DTLSSession.prototype.close = function () {
    if (!this._closed && this._id !== 0) {
      this._counters.closingAt = now();
      native.close(this._id);
      var r = native.drain(this._id);
      if (r) for (var i = 0; i < r.out.length; i++) this._transmit(r.out[i]);
      this._finish(null);
    }
    return this.closed;
  };

  DTLSSession.prototype.destroy = function (error) {
    if (!this.destroyed) {
      this.destroyed = true;
      this._finish(error instanceof Error ? error : null, true);
    }
    return this.closed;
  };

  DTLSSession.prototype.exportKeyingMaterial = function (length, label, context) {
    if (typeof length !== 'number') throw invalidArgType('length', 'of type number', length);
    if (!Number.isInteger(length) || length < 1 || length > 65536) {
      throw outOfRange('length', '>= 1 && <= 65536', length);
    }
    if (typeof label !== 'string') throw invalidArgType('label', 'of type string', label);
    if (context !== undefined && !(context && typeof context === 'object' && ArrayBuffer.isView(context))) {
      throw invalidArgType('context', 'an instance of Buffer, TypedArray, or DataView', context);
    }
    if (!this._connected || this._closed || this._id === 0) {
      throw codedError(Error, 'ERR_INVALID_STATE', 'DTLS session is not established');
    }
    return native.exportKeyingMaterial(this._id, length, label, context === undefined ? undefined : BufferCtor.from(context.buffer, context.byteOffset, context.byteLength));
  };

  if (typeof Symbol.asyncDispose === 'symbol') {
    DTLSSession.prototype[Symbol.asyncDispose] = function () {
      return this.close();
    };
  }

  function DTLSEndpoint(socket, configId, onsession) {
    this._counters = makeCounters(ENDPOINT_COUNTERS);
    this._counters.createdAt = now();
    this._socket = socket;
    this._configId = configId;
    this._onsession = onsession;
    this._sessions = new Map();
    this.busy = false;
    this.onerror = undefined;
    this._secret = crypto.randomBytes(32);
    this._closed = false;
    this.destroyed = false;
    var self = this;
    this.closed = new Promise(function (resolve, reject) {
      self._resolveClosed = resolve;
      self._rejectClosed = reject;
    });
    this.closed.catch(function () {});
    socket.on('message', function (msg, rinfo) {
      self._receive(msg, rinfo);
    });
  }

  Object.defineProperty(DTLSEndpoint.prototype, 'address', {
    get: function () {
      try {
        return this._socket.address();
      } catch (_) {
        return undefined;
      }
    },
  });

  DTLSEndpoint.prototype._statsConnected = function () {
    return !this._closed;
  };
  Object.defineProperty(DTLSEndpoint.prototype, 'stats', {
    get: function () {
      if (!this._statsView) this._statsView = new StatsView(this, ENDPOINT_COUNTERS);
      return this._statsView;
    },
  });

  DTLSEndpoint.prototype._resolveIdentity = function (servername) {
    var sni = this._sni;
    if (!sni) return { configId: this._configId, owned: false };
    var identity;
    var error;
    if (sni.map) {
      identity = (servername !== undefined && sni.map.get(servername.toLowerCase())) || sni.map.get('*');
    } else {
      try {
        var returned = sni.fn(servername);
        if (returned !== undefined) identity = normalizeIdentity(returned, 'sni callback result');
      } catch (e) {
        error = e;
      }
    }
    var spec = error
      ? { refuse: 'handshake failure: the SNI callback failed' }
      : identity
        ? { cert: identity.cert, key: identity.key, ca: identity.ca }
        : { refuse: 'unrecognized name: no identity is served for this server name' };
    return { configId: native.identityConfig(this._configId, spec), owned: true, error: error };
  };

  DTLSEndpoint.prototype._receive = function (msg, rinfo) {
    if (this._closed) return;
    this._counters.packetsReceived++;
    this._counters.bytesReceived += BigInt(msg.length);
    var key = rinfo.address + ':' + rinfo.port;
    var session = this._sessions.get(key);
    if (session) {
      session._input(msg);
      return;
    }

    if (msg.length === 0) return;

    var verdict = native.listenCheck(this._secret, key, msg);
    if (verdict === 'drop') {
      this._counters.serverRejectedCount++;
      return;
    }
    if (verdict !== 'accept') {
      this._counters.packetsSent++;
      this._counters.bytesSent += BigInt(verdict.length);
      this._socket.send(verdict, rinfo.port, rinfo.address);
      return;
    }

    if (this.busy === true) {
      this._counters.serverBusyCount++;
      return;
    }
    if (this._maxSessions !== undefined && this._sessions.size >= this._maxSessions) {
      this._counters.serverRefusedCount++;
      return;
    }
    if (this._maxSessionsPerHost !== undefined) {
      var fromHost = 0;
      this._sessions.forEach(function (s) {
        if (s.remoteAddress && s.remoteAddress.address === rinfo.address) fromHost++;
      });
      if (fromHost >= this._maxSessionsPerHost) {
        this._counters.serverRefusedCount++;
        return;
      }
    }
    this._counters.serverSessions++;

    var resolved = this._resolveIdentity(native.clientHelloServerName(msg));
    var id = native.newServer(resolved.configId);
    var socket = this._socket;
    var epCounters = this._counters;
    session = new DTLSSession(id, function (d) {
      epCounters.packetsSent++;
      epCounters.bytesSent += BigInt(d.length);
      socket.send(d, rinfo.port, rinfo.address);
    }, true);
    session.endpoint = this;

    session._pskSpec = this._psk;
    session._startHandshakeTimer(this._handshakeTimeout);
    session.remoteAddress = { address: rinfo.address, family: rinfo.family, port: rinfo.port };
    session.remotePort = rinfo.port;
    if (resolved.error) session._identityError = resolved.error;
    var sessions = this._sessions;
    session._onfinish = function () {
      sessions.delete(key);
      if (resolved.owned) native.destroy(resolved.configId);
    };
    sessions.set(key, session);
    if (typeof this._onsession === 'function') this._onsession(session);
    session._input(msg);
  };

  DTLSEndpoint.prototype.destroy = function (error) {
    if (this._closed) return this.closed;
    this._closed = true;
    this.destroyed = true;
    this._counters.destroyedAt = now();
    var err = error instanceof Error ? error : null;
    var self = this;
    Array.from(this._sessions.values()).forEach(function (s) {
      s.destroy(err || undefined);
    });
    if (this._configId && !this._sharedConfig) {
      native.destroy(this._configId);
    }
    this._configId = 0;
    closeSocket(this._socket, function () {
      if (err) self._rejectClosed(err);
      else self._resolveClosed();
    });
    return this.closed;
  };

  if (typeof Symbol.asyncDispose === 'symbol') {
    DTLSEndpoint.prototype[Symbol.asyncDispose] = function () {
      return this.close();
    };
  }

  function validateCiphers(ciphers, name) {
    if (ciphers === undefined) return;
    if (typeof ciphers !== 'string') throw invalidArgType(name, 'of type string', ciphers);
    if (!native.cipherListAdmits(ciphers)) {
      throw codedError(Error, 'ERR_CRYPTO_OPERATION_FAILED', 'Failed to set ciphers');
    }
  }

  DTLSEndpoint.prototype.close = function () {
    if (!this._closed) {
      this._closed = true;
      this._counters.destroyedAt = now();
      var self = this;
      Array.from(this._sessions.values()).forEach(function (s) {
        s.close();
      });
      if (this._configId && !this._sharedConfig) {
        native.destroy(this._configId);
      }
      this._configId = 0;
      closeSocket(this._socket, function () {
        self._resolveClosed();
      });
    }
    return this.closed;
  };

  function DTLSClientEndpoint(socket, session) {
    this._counters = makeCounters(ENDPOINT_COUNTERS);
    this._counters.createdAt = now();
    this._counters.clientSessions = 1n;
    this._socket = socket;
    this._session = session;
    this._done = false;
    this.destroyed = false;
    var self = this;
    this.closed = new Promise(function (resolve) {
      self._resolveClosed = resolve;
    });
  }
  Object.defineProperty(DTLSClientEndpoint.prototype, 'address', {
    get: function () {
      try {
        return this._socket.address();
      } catch (_) {
        return undefined;
      }
    },
  });
  DTLSClientEndpoint.prototype._statsConnected = function () {
    return !this._done;
  };
  Object.defineProperty(DTLSClientEndpoint.prototype, 'stats', {
    get: function () {
      if (!this._statsView) this._statsView = new StatsView(this, ENDPOINT_COUNTERS);
      return this._statsView;
    },
  });
  DTLSClientEndpoint.prototype._socketDone = function () {
    if (this._done) return;
    this._done = true;
    this._counters.destroyedAt = now();
    var self = this;
    closeSocket(this._socket, function () {
      self._resolveClosed();
    });
  };
  DTLSClientEndpoint.prototype.close = function () {
    this._session.close();
    return this.closed;
  };
  DTLSClientEndpoint.prototype.destroy = function (error) {
    this.destroyed = true;
    this._session.destroy(error);
    return this.closed;
  };

  function validateMtu(mtu, name) {
    if (mtu === undefined) return undefined;
    if (typeof mtu !== 'number') throw invalidArgType(name, 'of type number', mtu);
    if (!Number.isInteger(mtu) || mtu < 256 || mtu > 65535) throw outOfRange(name, '>= 256 && <= 65535', mtu);
    return mtu;
  }
  function validateSessionLimit(value, name) {
    if (value === undefined) return undefined;
    if (typeof value !== 'number') throw invalidArgType(name, 'of type number', value);
    if (!Number.isInteger(value) || value < 0) throw outOfRange(name, 'an integer >= 0', value);
    return value;
  }
  function validateBoolean(value, name) {
    if (value !== undefined && typeof value !== 'boolean') throw invalidArgType(name, 'of type boolean', value);
    return value;
  }
  function validatePort(port, name, required) {
    if (port === undefined && !required) return undefined;
    if (typeof port !== 'number') throw invalidArgType(name, 'of type number', port);
    if (!Number.isInteger(port) || port < 0 || port > 65535) throw outOfRange(name, '>= 0 && <= 65535', port);
    return port;
  }
  function validateIntRange(value, name, min, max) {
    if (value === undefined) return undefined;
    if (typeof value !== 'number') throw invalidArgType(name, 'of type number', value);
    if (!Number.isInteger(value) || value < min || value > max) {
      throw outOfRange(name, '>= ' + min + ' && <= ' + max, value);
    }
    return value;
  }
  function invalidArgValue(name, reason) {
    return codedError(TypeError, 'ERR_INVALID_ARG_VALUE', "The property '" + name + "' " + reason);
  }

  var CONTEXT_TOKEN = {};
  var SERVER_ONLY = ['pskIdentityHint', 'requestCert', 'sessionIdContext', 'sni', 'ticketKeys'];

  function DTLSSecureContext(token, fields) {
    if (token !== CONTEXT_TOKEN) {
      throw codedError(TypeError, 'ERR_ILLEGAL_CONSTRUCTOR', 'Illegal constructor');
    }
    this._fields = fields;
    this._configId = 0;
  }
  Object.defineProperty(DTLSSecureContext.prototype, 'isServer', {
    get: function () { return this._fields.isServer; },
  });

  DTLSSecureContext.prototype._serverConfigId = function () {
    if (this._configId) return this._configId;
    var f = this._fields;
    this._configId = native.serverConfig(f.cert, f.key, f.alpn, f.mtu, {
      ecdhCurve: f.ecdhCurve,
      ticketKeys: f.ticketKeys,
      srtp: f.srtp,
      psk: !!f.psk,
      pskIdentityHint: f.pskIdentityHint,
      ciphers: f.ciphers,
      requestCert: f.requestCert === true,
      rejectUnauthorized: f.rejectUnauthorized !== false,
      ca: f.ca,
    });
    return this._configId;
  };

  function decryptKey(key, passphrase) {
    if (key === undefined || key.indexOf('ENCRYPTED') === -1) return key;
    try {
      var keyObject = getBuiltin('node:crypto').createPrivateKey({
        key: key,
        format: 'pem',
        passphrase: passphrase === undefined || passphrase === null ? '' : passphrase,
      });
      return keyObject.export({ type: 'pkcs8', format: 'pem' });
    } catch (_) {
      throw codedError(Error, 'ERR_OSSL_BAD_DECRYPT', 'error:1C800064:Provider routines::bad decrypt');
    }
  }

  function normalizeIdentity(v, where) {
    if (v instanceof DTLSSecureContext) {
      if (!v.isServer) throw invalidArgValue(where, 'must be a server context');
      return { cert: v._fields.cert, key: v._fields.key, ca: v._fields.ca };
    }
    if (v === null || typeof v !== 'object' || Array.isArray(v)) throw invalidArgType(where, 'of type object', v);
    return {
      cert: pemText(v.cert, where + '.cert'),
      key: decryptKey(pemText(v.key, where + '.key'), v.passphrase),
      ca: v.ca === undefined ? [] : [].concat(v.ca).map(function (c, i) {
        return pemText(c, where + '.ca[' + i + ']');
      }),
    };
  }

  function createSecureContext(options) {
    options = options === undefined ? {} : options;
    if (options === null || typeof options !== 'object') throw invalidArgType('options', 'of type object', options);
    var isServer = validateBoolean(options.isServer, 'options.isServer') === true;
    if (!isServer) {
      for (var i = 0; i < SERVER_ONLY.length; i++) {
        if (options[SERVER_ONLY[i]] !== undefined) {
          throw invalidArgValue('options.' + SERVER_ONLY[i], 'is only valid for a server context');
        }
      }
    }
    var passphrase = options.passphrase;
    if (passphrase !== undefined && passphrase !== null && typeof passphrase !== 'string') {
      throw invalidArgType('options.passphrase', 'of type string', passphrase);
    }
    var fields = {
      isServer: isServer,
      cert: options.cert === undefined ? undefined : pemText(options.cert, 'options.cert'),
      key: options.key === undefined ? undefined : decryptKey(pemText(options.key, 'options.key'), passphrase),
      ca: options.ca === undefined ? [] : [].concat(options.ca).map(function (c, i) {
        return pemText(c, 'options.ca[' + i + ']');
      }),

      defaultCa: options.ca === undefined,
      alpn: normalizeAlpn(options.alpn, 'options.alpn'),
      mtu: validateMtu(options.mtu, 'options.mtu'),
      requestCert: validateBoolean(options.requestCert, 'options.requestCert'),
      rejectUnauthorized: validateBoolean(options.rejectUnauthorized, 'options.rejectUnauthorized'),
      ecdhCurve: options.ecdhCurve,
      srtp: options.srtp,
      ciphers: options.ciphers,
      pskIdentityHint: options.pskIdentityHint,
      ticketKeys: options.ticketKeys === undefined ? undefined : BufferCtor.from(options.ticketKeys.buffer, options.ticketKeys.byteOffset, options.ticketKeys.byteLength),
    };
    validateCiphers(options.ciphers, 'options.ciphers');
    if (options.ecdhCurve !== undefined) {
      if (typeof options.ecdhCurve !== 'string') throw invalidArgType('options.ecdhCurve', 'of type string', options.ecdhCurve);
      if (!native.curveListAdmits(options.ecdhCurve)) {
        throw codedError(Error, 'ERR_CRYPTO_OPERATION_FAILED', 'Failed to set ECDH curve');
      }
    }
    if (options.srtp !== undefined) {
      if (typeof options.srtp !== 'string') throw invalidArgType('options.srtp', 'of type string', options.srtp);
      if (!native.srtpListAdmits(options.srtp)) {
        throw codedError(Error, 'ERR_CRYPTO_OPERATION_FAILED', 'Failed to set SRTP protection profiles');
      }
    }

    var pskSpec;
    if (options.psk !== undefined) {
      var psk = options.psk;
      if (typeof psk === 'function') {
        pskSpec = { fn: psk };
      } else if (psk === null || typeof psk !== 'object' || Array.isArray(psk)) {
        throw invalidArgType('options.psk', 'of type object or function', psk);
      } else if (isServer) {
        var ids = Object.keys(psk);
        if (ids.length === 0) throw invalidArgValue('options.psk', 'must name at least one identity');
        var keys = new Map();
        for (var pi = 0; pi < ids.length; pi++) {
          var where = 'options.psk[' + JSON.stringify(ids[pi]) + ']';
          var value = psk[ids[pi]];
          if (!ArrayBuffer.isView(value)) throw invalidArgType(where, 'an instance of Buffer, TypedArray, or DataView', value);
          if (value.byteLength === 0) throw invalidArgValue(where, 'must not be empty');
          keys.set(ids[pi], BufferCtor.from(value.buffer, value.byteOffset, value.byteLength));
        }
        pskSpec = { map: keys };
      } else {
        if (typeof psk.identity !== 'string') throw invalidArgType('options.psk.identity', 'of type string', psk.identity);
        if (!ArrayBuffer.isView(psk.key)) throw invalidArgType('options.psk.key', 'an instance of Buffer, TypedArray, or DataView', psk.key);
        if (psk.key.byteLength === 0) throw invalidArgValue('options.psk.key', 'must not be empty');
        pskSpec = { identity: psk.identity, key: BufferCtor.from(psk.key.buffer, psk.key.byteOffset, psk.key.byteLength) };
      }
    }
    fields.psk = pskSpec;
    if (options.pskIdentityHint !== undefined) {
      if (typeof options.pskIdentityHint !== 'string') {
        throw invalidArgType('options.pskIdentityHint', 'of type string', options.pskIdentityHint);
      }
      if (options.psk === undefined) {
        throw invalidArgValue('options.pskIdentityHint', 'is only meaningful together with options.psk');
      }
    }

    if (options.sni !== undefined) {
      if (typeof options.sni === 'function') {
        fields.sni = { fn: options.sni };
      } else if (options.sni !== null && typeof options.sni === 'object' && !Array.isArray(options.sni)) {
        var names = Object.keys(options.sni);
        if (names.length === 0) throw invalidArgValue('options.sni', 'must name at least one identity');
        var map = new Map();
        for (var ni = 0; ni < names.length; ni++) {
          map.set(names[ni].toLowerCase(),
                  normalizeIdentity(options.sni[names[ni]], 'options.sni[' + JSON.stringify(names[ni]) + ']'));
        }
        fields.sni = { map: map };
      } else {
        throw invalidArgType('options.sni', 'of type object or function', options.sni);
      }
    }
    if (options.ticketKeys !== undefined) {
      if (!ArrayBuffer.isView(options.ticketKeys)) {
        throw invalidArgType('options.ticketKeys', 'an instance of Buffer, TypedArray, or DataView', options.ticketKeys);
      }
      if (options.ticketKeys.byteLength !== 80) {
        throw invalidArgValue('options.ticketKeys', 'must be exactly 80 bytes. Received ' + options.ticketKeys.byteLength);
      }
    }
    if (options.sessionIdContext !== undefined) {
      var sic = options.sessionIdContext;
      var sicLen;
      if (typeof sic === 'string') sicLen = BufferCtor.byteLength(sic);
      else if (ArrayBuffer.isView(sic)) sicLen = sic.byteLength;
      else throw invalidArgType('options.sessionIdContext', 'of type string or an instance of Buffer, TypedArray, or DataView', sic);
      if (sicLen > 32) throw outOfRange('options.sessionIdContext', '<= 32 bytes', sicLen);
      fields.sessionIdContext = sic;
    }
    if ((fields.cert === undefined) !== (fields.key === undefined) && isServer) {
      throw codedError(TypeError, 'ERR_MISSING_ARGS', 'The "cert" and "key" arguments must be specified together');
    }

    var ctx = new DTLSSecureContext(CONTEXT_TOKEN, fields);
    if (isServer && fields.cert !== undefined) ctx._serverConfigId();
    if (!isServer && fields.cert !== undefined && fields.key !== undefined) {
      native.serverConfig(fields.cert, fields.key, [], undefined, {});
    }
    return ctx;
  }

  function PublicDTLSEndpoint(options) {
    if (!(this instanceof PublicDTLSEndpoint)) {
      throw codedError(TypeError, 'ERR_CONSTRUCT_CALL_REQUIRED', 'Class constructor DTLSEndpoint cannot be invoked without \'new\'');
    }
    options = options === undefined ? {} : options;
    if (options === null || typeof options !== 'object') throw invalidArgType('options', 'of type object', options);
    this.mtu = validateMtu(options.mtu, 'options.mtu');
    this.destroyed = false;
    this.closed = Promise.resolve();
  }
  PublicDTLSEndpoint.prototype.close = function () {
    this.destroyed = true;
    return this.closed;
  };
  PublicDTLSEndpoint.prototype.destroy = function () {
    this.destroyed = true;
    return this.closed;
  };

  var CONTEXT_OPTIONS = ['cert', 'key', 'passphrase', 'srtp', 'ca', 'ciphers', 'alpn', 'requestCert', 'rejectUnauthorized',
    'sessionIdContext', 'psk', 'pskIdentityHint', 'sni', 'ticketKeys', 'ecdhCurve'];
  function contextFrom(options, isServer) {
    if (options.secureContext !== undefined) {
      for (var i = 0; i < CONTEXT_OPTIONS.length; i++) {
        if (options[CONTEXT_OPTIONS[i]] !== undefined) {
          throw invalidArgValue('options.' + CONTEXT_OPTIONS[i], 'cannot be combined with options.secureContext');
        }
      }
      if (!(options.secureContext instanceof DTLSSecureContext)) {
        throw invalidArgType('options.secureContext', 'an instance of DTLSSecureContext', options.secureContext);
      }
      if (options.secureContext.isServer !== isServer) {
        throw invalidArgValue('options.secureContext', 'must be a ' + (isServer ? 'server' : 'client') + ' context');
      }
      return options.secureContext;
    }
    var o = Object.assign({}, options, { isServer: isServer });
    delete o.secureContext;

    delete o.host; delete o.port; delete o.servername; delete o.handshakeTimeout;
    delete o.bindHost; delete o.bindPort; delete o.ipv6Only; delete o.session; delete o.reusePort;
    delete o.udpReceiveBufferSize; delete o.udpSendBufferSize; delete o.udpTTL;
    return createSecureContext(o);
  }

  function assertNetPermission() {
    var perm = globalThis.process && process.permission;
    if (perm && typeof perm.has === 'function' && !perm.has('net')) {
      var denied = codedError(Error, 'ERR_ACCESS_DENIED', 'Access to this API has been restricted. Use --allow-net to manage permissions.');
      denied.permission = 'Net';
      throw denied;
    }
  }
  function listen(onsession, options) {
    if (typeof onsession !== 'function') throw invalidArgType('onsession', 'of type function', onsession);
    if (options === null || typeof options !== 'object') throw invalidArgType('options', 'of type object', options);

    if (options.secureContext === undefined && options.psk === undefined) {
      if (options.cert === undefined) throw codedError(TypeError, 'ERR_MISSING_ARGS', 'The "options.cert" argument must be specified');
      if (options.key === undefined) throw codedError(TypeError, 'ERR_MISSING_ARGS', 'The "options.key" argument must be specified');
    }
    if (options.port === undefined) throw codedError(TypeError, 'ERR_MISSING_ARGS', 'The "options.port" argument must be specified');
    var port = validatePort(options.port, 'options.port', true);
    var ipv6Only = validateBoolean(options.ipv6Only, 'options.ipv6Only');
    var reusePort = validateBoolean(options.reusePort, 'options.reusePort');
    var recvBuf = validateIntRange(options.udpReceiveBufferSize, 'options.udpReceiveBufferSize', 1, 0x7fffffff);
    var sendBuf = validateIntRange(options.udpSendBufferSize, 'options.udpSendBufferSize', 1, 0x7fffffff);
    var ttl = validateIntRange(options.udpTTL, 'options.udpTTL', 1, 255);
    var maxSessions = validateSessionLimit(options.maxSessions, 'options.maxSessions');
    var maxSessionsPerHost = validateSessionLimit(options.maxSessionsPerHost, 'options.maxSessionsPerHost');

    var handshakeTimeout = validateSessionLimit(options.handshakeTimeout, 'options.handshakeTimeout');
    assertNetPermission();
    var ownsContext = options.secureContext === undefined;
    var context = contextFrom(options, true);
    if (context._fields.cert === undefined && !context._fields.psk) {
      throw codedError(TypeError, 'ERR_MISSING_ARGS', 'The "options.cert" argument must be specified');
    }
    var configId = context._serverConfigId();
    var host = options.host === undefined ? '0.0.0.0' : options.host;
    if (typeof host !== 'string') throw invalidArgType('options.host', 'of type string', host);
    var family = host.indexOf(':') !== -1 ? 'udp6' : 'udp4';
    var socketOptions = { type: family };
    if (ipv6Only) socketOptions.ipv6Only = true;
    if (reusePort) socketOptions.reusePort = true;
    if (recvBuf !== undefined) socketOptions.recvBufferSize = recvBuf;
    if (sendBuf !== undefined) socketOptions.sendBufferSize = sendBuf;
    var socket = dgram.createSocket(socketOptions);
    socket.bind(port, host);
    if (ttl !== undefined) socket.setTTL(ttl);
    var endpoint = new DTLSEndpoint(socket, configId, onsession);

    if (!ownsContext) endpoint._sharedConfig = true;
    endpoint._sni = context._fields.sni;
    endpoint._psk = context._fields.psk;
    endpoint._handshakeTimeout = handshakeTimeout;
    endpoint._maxSessions = maxSessions;
    endpoint._maxSessionsPerHost = maxSessionsPerHost;
    return endpoint;
  }

  function connect(host, port, options) {
    if (typeof host !== 'string') throw invalidArgType('host', 'of type string', host);
    validatePort(port, 'port', true);
    assertNetPermission();
    options = options === undefined ? {} : options;
    if (options === null || typeof options !== 'object') throw invalidArgType('options', 'of type object', options);
    var servername = options.servername;
    if (servername !== undefined && typeof servername !== 'string') {
      throw invalidArgType('options.servername', 'of type string', servername);
    }
    if (typeof servername === 'string' && BufferCtor.byteLength(servername) > 255) {
      throw codedError(Error, 'ERR_CRYPTO_OPERATION_FAILED', 'Invalid server name: SNI host names are limited to 255 bytes');
    }
    var bindPort = validatePort(options.bindPort, 'options.bindPort', false);
    if (options.bindHost !== undefined && typeof options.bindHost !== 'string') {
      throw invalidArgType('options.bindHost', 'of type string', options.bindHost);
    }
    var identity = servername ? servername : host;
    var sessionBlob = options.session;
    if (sessionBlob !== undefined) {
      if (!ArrayBuffer.isView(sessionBlob)) {
        throw invalidArgType('options.session', 'an instance of Buffer, TypedArray, or DataView', sessionBlob);
      }
      var bound = sessionIdentities.get(blobKey(sessionBlob));
      if (bound === undefined || !native.sessionBlobIsValid(sessionBlob)) {
        throw invalidArgValue('options.session', 'is not a session issued by this process and cannot be reused');
      }
      if (bound !== identity) {
        throw invalidArgValue('options.session', "was authenticated for '" + bound + "' and cannot be reused for '" + identity + "'");
      }
    }
    var context = contextFrom(options, false);
    var f = context._fields;
    var family = host.indexOf(':') !== -1 ? 'udp6' : 'udp4';
    var socket = dgram.createSocket(family);

    socket.bind(bindPort === undefined ? 0 : bindPort,
                options.bindHost !== undefined ? options.bindHost : (family === 'udp6' ? '::' : '0.0.0.0'));
    var id = native.newClient({

      servername: servername ? servername : undefined,
      alpn: f.alpn,

      ca: f.defaultCa ? getBuiltin('node:tls').getCACertificates('default') : f.ca,
      rejectUnauthorized: f.rejectUnauthorized !== false,
      verifyHost: servername ? servername : host,
      cert: f.cert,
      key: f.key,
      mtu: f.mtu,
      ecdhCurve: f.ecdhCurve,
      srtp: f.srtp,
      ciphers: f.ciphers,
      pskIdentity: f.psk && !f.psk.fn ? f.psk.identity : undefined,
      pskKey: f.psk && !f.psk.fn ? f.psk.key : undefined,
      pskCallback: !!(f.psk && f.psk.fn),
      session: sessionBlob === undefined ? undefined : BufferCtor.from(sessionBlob.buffer, sessionBlob.byteOffset, sessionBlob.byteLength),
    });
    var clientCounters = null;
    var session = new DTLSSession(id, function (d) {
      if (clientCounters) {
        clientCounters.packetsSent++;
        clientCounters.bytesSent += BigInt(d.length);
      }
      socket.send(d, port, host);
    });
    session.remoteAddress = { address: host, family: family === 'udp6' ? 'IPv6' : 'IPv4', port: port };
    session.remotePort = port;
    session._servername = servername;
    session._identity = identity;
    session._pskSpec = f.psk;
    session._startHandshakeTimer(options.handshakeTimeout);

    var clientEndpoint = new DTLSClientEndpoint(socket, session);
    clientCounters = clientEndpoint._counters;
    session.endpoint = clientEndpoint;
    session._ownsEndpoint = true;
    session._onfinish = function () {
      clientEndpoint._socketDone();
    };
    socket.on('message', function (msg) {
      clientCounters.packetsReceived++;
      clientCounters.bytesReceived += BigInt(msg.length);
      session._input(msg);
    });

    queueMicrotask(function () {
      session._pump();
    });
    return session;
  }

  var kHandle = Symbol('kHandle');
  var kBind = Symbol('kBind');
  var kOwnsEndpoint = Symbol('kOwnsEndpoint');
  Object.defineProperty(DTLSSession.prototype, kOwnsEndpoint, {
    get: function () { return this._ownsEndpoint === true; },
  });
  function isSessionCallback(v) { return typeof v === 'function'; }

  function liveView(target, fields) {
    var view = {};
    Object.keys(fields).forEach(function (name) {
      Object.defineProperty(view, name, {
        get: function () { return fields[name](target); },
        enumerable: true,
      });
    });
    return view;
  }
  var SESSION_STATE = {
    handshaking: function (s) { return !s.destroyed && !s._connected && !s._closed; },
    open: function (s) { return !s.destroyed && !!s._connected && !s._closed; },
    closing: function (s) { return !s.destroyed && !!s._closed && !s._finished; },
    destroyed: function (s) { return !!s.destroyed; },
    hasMessageListener: function (s) { return isSessionCallback(s.onmessage); },
    hasKeylogListener: function (s) { return isSessionCallback(s.onkeylog); },
  };
  function getDTLSSessionState(session) {
    return liveView(session, SESSION_STATE);
  }
  function endpointSessions(endpoint) {
    return endpoint && endpoint._sessions instanceof Map ? endpoint._sessions : new Map();
  }
  var ENDPOINT_STATE = {
    bound: function (e) { return !e.destroyed && !!(e._socket || e._bound); },
    listening: function (e) { return !e.destroyed && !!e._socket && typeof e._onsession === 'function' && !e._closed; },
    closing: function (e) { return !e.destroyed && !!e._closed; },
    destroyed: function (e) { return !!e.destroyed; },
    busy: function (e) { return e.busy === true; },
    sessionCount: function (e) { return endpointSessions(e).size; },
  };
  function getDTLSEndpointState(endpoint) {
    return liveView(endpoint, ENDPOINT_STATE);
  }
  function getDTLSEndpointSessions(endpoint) {
    return new Set(endpointSessions(endpoint).values());
  }

  PublicDTLSEndpoint.prototype[kBind] = function (host, port) {
    assertNetPermission();
    if (this._bound) {
      var again = new Error('bind EALREADY ' + host + (port !== undefined ? ':' + port : ''));
      again.code = 'EALREADY';
      again.errno = -114;
      again.syscall = 'bind';
      throw again;
    }
    var family = String(host).indexOf(':') !== -1 ? 'udp6' : 'udp4';
    var socket = dgram.createSocket(family);
    socket.bind(port, host);
    this._bound = socket;
  };
  var publicClose = PublicDTLSEndpoint.prototype.close;
  PublicDTLSEndpoint.prototype.close = function () {
    var socket = this._bound;
    if (socket) {
      this._bound = null;
      var done = new Promise(function (resolve) { closeSocket(socket, resolve); });
      this.destroyed = true;
      this.closed = done;
      return done;
    }
    return publicClose.call(this);
  };

  function SecureContextHandle(owner) {
    this._owner = owner;
  }
  SecureContextHandle.prototype.setSNIContexts = function (pairs, callback) {
    var fields = this._owner._fields;
    if (typeof callback === 'function') {
      fields.sni = { fn: callback };
      return;
    }
    var map = new Map();
    for (var i = 0; i + 1 < pairs.length; i += 2) {
      var handle = pairs[i + 1];
      var target = handle instanceof SecureContextHandle ? handle._owner : handle;
      map.set(String(pairs[i]).toLowerCase(), normalizeIdentity(target, 'sni context'));
    }
    fields.sni = map.size ? { map: map } : undefined;
  };
  Object.defineProperty(DTLSSecureContext.prototype, kHandle, {
    get: function () {
      if (!this._handle) this._handle = new SecureContextHandle(this);
      return this._handle;
    },
  });
  var internals = {
    dtls: { getDTLSEndpointState: getDTLSEndpointState, getDTLSSessionState: getDTLSSessionState, getDTLSEndpointSessions: getDTLSEndpointSessions },
    symbols: { kHandle: kHandle, kBind: kBind, kOwnsEndpoint: kOwnsEndpoint },
  };
  Object.defineProperty(globalThis, '__cruft_node_dtls_internals', {
    value: internals,
    writable: true,
    enumerable: false,
    configurable: true,
  });

  var namespace = {
    listen: listen,
    connect: connect,
    createSecureContext: createSecureContext,
    DTLSSecureContext: DTLSSecureContext,
    DTLSEndpoint: PublicDTLSEndpoint,
  };
  Object.defineProperty(globalThis, '__cruft_node_dtls', {
    value: namespace,
    writable: true,
    enumerable: false,
    configurable: true,
  });
})();
