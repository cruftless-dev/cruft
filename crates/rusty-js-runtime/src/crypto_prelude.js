
(function () {
  'use strict';

  const KEYMAT = new WeakMap();

  const KEYMAT_TOKENS = [];

  function canonicalAlgorithmName(name) {

    var raw = String(name);
    var upper = '';
    for (var i = 0; i < raw.length; i++) {
      var code = raw.charCodeAt(i);
      upper += (code >= 0x61 && code <= 0x7a)
        ? String.fromCharCode(code - 0x20)
        : raw.charAt(i);
    }
    var names = {
      'AES-CBC': 'AES-CBC', 'AES-CTR': 'AES-CTR', 'AES-GCM': 'AES-GCM', 'AES-KW': 'AES-KW',
      'ECDH': 'ECDH', 'ECDSA': 'ECDSA', 'ED25519': 'Ed25519', 'ED448': 'Ed448', 'HKDF': 'HKDF',
      'HMAC': 'HMAC', 'PBKDF2': 'PBKDF2', 'RSA-OAEP': 'RSA-OAEP',
      'RSA-PSS': 'RSA-PSS', 'RSASSA-PKCS1-V1_5': 'RSASSA-PKCS1-v1_5',
      'SHA-1': 'SHA-1', 'SHA-256': 'SHA-256', 'SHA-384': 'SHA-384', 'SHA-512': 'SHA-512',
      'SHA3-256': 'SHA3-256', 'SHA3-384': 'SHA3-384', 'SHA3-512': 'SHA3-512',
      'X25519': 'X25519', 'X448': 'X448',
      'ARGON2D': 'Argon2d', 'ARGON2I': 'Argon2i', 'ARGON2ID': 'Argon2id',
      'CSHAKE128': 'cSHAKE128', 'CSHAKE256': 'cSHAKE256', 'TURBOSHAKE128': 'TurboSHAKE128',
      'TURBOSHAKE256': 'TurboSHAKE256', 'KT128': 'KT128', 'KT256': 'KT256',
      'CHACHA20-POLY1305': 'ChaCha20-Poly1305', 'AES-OCB': 'AES-OCB',
      'KMAC128': 'KMAC128', 'KMAC256': 'KMAC256'
    };
    if (pqcPersona()) {
      Object.keys(MLDSA).forEach(function (n) { names[n] = n; });
      Object.keys(HYBRID_KEM).forEach(function (n) { names[n.toUpperCase()] = n; });
    }
    var canonical = names[upper] || name;
    warnExperimentalAlgorithm(canonical);
    return canonical;
  }

  var EXPERIMENTAL_ALGORITHMS = { 'SHA3-256': 1, 'SHA3-384': 1, 'SHA3-512': 1, 'X448': 1, 'Ed448': 1, 'Argon2d': 1, 'Argon2i': 1, 'Argon2id': 1,
    'cSHAKE128': 1, 'cSHAKE256': 1, 'TurboSHAKE128': 1, 'TurboSHAKE256': 1, 'KT128': 1, 'KT256': 1, 'AES-OCB': 1, 'KMAC128': 1, 'KMAC256': 1 };
  var warnedAlgorithms = {};
  function warnExperimentalAlgorithm(name) {
    if (!EXPERIMENTAL_ALGORITHMS[name] || warnedAlgorithms[name]) return;
    warnedAlgorithms[name] = true;
    if (typeof process !== 'undefined' && process && typeof process.emitWarning === 'function') {
      process.emitWarning('The ' + name + ' Web Crypto API algorithm is an experimental feature and might change at any time',
        'ExperimentalWarning');
    }
  }
  function digestAlgorithmSupported(name) {
    return name === 'SHA-1' || name === 'SHA-256' || name === 'SHA-384' || name === 'SHA-512' ||
      name === 'SHA3-256' || name === 'SHA3-384' || name === 'SHA3-512';
  }
  function keyAlgorithmSupported(name) {
    return name === 'HMAC' || name === 'AES-GCM' || name === 'AES-CBC' || name === 'AES-CTR' ||
      name === 'AES-KW' || name === 'ECDSA' || name === 'ECDH' || name === 'X25519' ||
      name === 'Ed25519' || name === 'RSASSA-PKCS1-v1_5' || name === 'RSA-PSS' || name === 'RSA-OAEP' ||
      name === 'HKDF' || name === 'PBKDF2' || name === 'X448' || name === 'Ed448' || isArgon2(name) ||
      name === 'ChaCha20-Poly1305' || name === 'AES-OCB' || isKmac(name) || isMlDsa(name) || isHybridKem(name);
  }

  function pqcPersona() {
    var v = String((typeof process === 'object' && process && process.versions && process.versions.openssl) || '');
    var m = /^(\d+)\.(\d+)/.exec(v);
    return !!m && (Number(m[1]) > 3 || (Number(m[1]) === 3 && Number(m[2]) >= 5));
  }

  function isMlDsa(name) { return Object.prototype.hasOwnProperty.call(MLDSA, name) && pqcPersona(); }
  function isMlKem(name) { return (isMlDsa(name) && MLDSA[name].kem) || isHybridKem(name); }

  var HYBRID_KEM = {
    'MLKEM768-X25519': { pq: 'ML-KEM-768', pqPk: 1184, pqCt: 1088, t: 'X25519', tSk: 32, label: [0x5c, 0x2e, 0x2f, 0x2f, 0x5e, 0x5c] },
    'MLKEM768-P256': { pq: 'ML-KEM-768', pqPk: 1184, pqCt: 1088, t: 'P-256', tSk: 32 },
    'MLKEM1024-P384': { pq: 'ML-KEM-1024', pqPk: 1568, pqCt: 1568, t: 'P-384', tSk: 48 }
  };
  function isHybridKem(name) { return Object.prototype.hasOwnProperty.call(HYBRID_KEM, name) && pqcPersona(); }
  function hybridLabel(name) {
    var h = HYBRID_KEM[name];
    if (h.label) return h.label;
    var out = [];
    for (var i = 0; i < name.length; i++) out.push(name.charCodeAt(i));
    return out;
  }

  function hybridTPublic(h, sk) {
    if (h.t === 'X25519') return asBytes(__crypto_x25519_base(sk));
    try { return asBytes(__crypto_ec_public_from_private(sk, h.t)); } catch (_) { return undefined; }
  }
  function hybridTShared(h, sk, peer) {
    var out;
    try {
      out = asBytes(h.t === 'X25519' ? __crypto_x25519(sk, peer) : __crypto_ecdh(sk, peer, h.t));
    } catch (_) { throw new DOMException('The operation failed for an operation-specific reason', 'OperationError'); }

    var zero = true;
    for (var i = 0; i < out.length; i++) if (out[i] !== 0) { zero = false; break; }
    if (zero) throw new DOMException('The operation failed for an operation-specific reason', 'OperationError');
    return out;
  }
  function hybridPointLen(h) { return h.t === 'X25519' ? 32 : h.t === 'P-256' ? 65 : 97; }

  function hybridCheckPublic(h, pk) {
    if (h.t === 'X25519') return;
    var pt = copyBytes(pk, h.pqPk);
    var one = new Uint8Array(h.tSk);
    one[h.tSk - 1] = 1;
    if (pt[0] !== 0x04) throw new DOMException('Invalid keyData', 'DataError');
    try { __crypto_ecdh(one, pt, h.t); } catch (_) { throw new DOMException('Invalid keyData', 'DataError'); }
  }
  function hybridKeyPair(name, seed) {
    var h = HYBRID_KEM[name];
    var ex = asBytes(__crypto_xof('cSHAKE256', seed, 64 + h.tSk * 4, new Uint8Array(0), new Uint8Array(0)));
    var kp = __crypto_mlkem_keygen(h.pq, copyBytes(ex, 0, 64));
    var tsk, tpk;
    for (var off = 64; off + h.tSk <= ex.length; off += h.tSk) {
      tsk = copyBytes(ex, off, off + h.tSk);
      tpk = hybridTPublic(h, tsk);
      if (tpk) break;
    }
    if (!tpk) throw new DOMException('The operation failed for an operation-specific reason', 'OperationError');
    return { seed: seed, pk: concatBytes([asBytes(kp.pk), tpk]), sk: asBytes(kp.dk), tsk: tsk };
  }
  function hybridCombine(name, ssPq, ssT, ctT, ekT) {
    return __crypto_digest('SHA3-256', concatBytes([ssPq, ssT, ctT, ekT, hybridLabel(name)]));
  }
  function hybridEncapsulate(name, pk) {
    var h = HYBRID_KEM[name];
    if (pk.length < h.pqPk) throw new DOMException('Invalid keyData', 'DataError');
    var ekT = copyBytes(pk, h.pqPk);
    var r = __crypto_mlkem_encapsulate(h.pq, copyBytes(pk, 0, h.pqPk));
    var esk, ctT;
    do { esk = new Uint8Array(__crypto_random(h.tSk)); ctT = hybridTPublic(h, esk); } while (!ctT);
    var ssT = hybridTShared(h, esk, ekT);
    return { sharedKey: hybridCombine(name, asBytes(r.sharedKey), ssT, ctT, ekT), ciphertext: concatBytes([asBytes(r.ciphertext), ctT]).buffer };
  }
  function hybridDecapsulate(name, mat, ct) {
    var h = HYBRID_KEM[name];
    if (ct.length !== h.pqCt + hybridPointLen(h)) throw new DOMException('The operation failed for an operation-specific reason', 'OperationError');
    var ssPq = asBytes(__crypto_mlkem_decapsulate(h.pq, mat.sk, copyBytes(ct, 0, h.pqCt)));
    var ctT = copyBytes(ct, h.pqCt);
    return hybridCombine(name, ssPq, hybridTShared(h, mat.tsk, ctT), ctT, copyBytes(mat.pk, h.pqPk));
  }
  function hybridUsages(name, type, keyUsages) {
    var allowed = type === 'private' ? ['decapsulateKey', 'decapsulateBits'] : ['encapsulateKey', 'encapsulateBits'];
    var list = Array.prototype.slice.call(keyUsages || []);
    for (var i = 0; i < list.length; i++) {
      if (allowed.indexOf(list[i]) < 0) throw new DOMException('Unsupported key usage for ' + name + ' key', 'SyntaxError');
    }
    if (type === 'private' && list.length === 0) throw new DOMException('Usages cannot be empty when importing a private key.', 'SyntaxError');
    return list;
  }

  function importHybridKey(format, keyData, alg, extractable, keyUsages) {
    var name = alg.name, h = HYBRID_KEM[name], type, mat;
    var pkLen = h.pqPk + (h.t === 'X25519' ? 32 : h.t === 'P-256' ? 65 : 97);
    if (format === 'raw-public') {
      type = 'public'; hybridUsages(name, type, keyUsages);
      mat = { pk: copyBytes(keyData) };
      if (mat.pk.length !== pkLen) throw new DOMException('Invalid keyData', 'DataError');
      hybridCheckPublic(h, mat.pk);
    } else if (format === 'raw-seed') {
      type = 'private'; hybridUsages(name, type, keyUsages);
      var seed = copyBytes(keyData);
      if (seed.length !== 32) throw new DOMException('Invalid keyData', 'DataError');
      mat = hybridKeyPair(name, seed);
    } else if (format === 'jwk') {
      if (!keyData || typeof keyData !== 'object') throw new TypeError('importKey: jwk must be an object');
      if (keyData.kty !== 'AKP') throw new DOMException('Invalid JWK "kty" Parameter', 'DataError');
      type = keyData.priv !== undefined ? 'private' : 'public';
      hybridUsages(name, type, keyUsages);
      if (keyData.alg === undefined) throw new DOMException('Invalid keyData', 'DataError');
      if (keyData.alg !== name) throw new DOMException('JWK "alg" Parameter and algorithm name mismatch', 'DataError');
      if (keyData.use !== undefined && keyData.use !== 'enc') throw new DOMException('Invalid JWK "use" Parameter', 'DataError');
      if (keyData.ext === false && extractable) throw new DOMException('JWK "ext" Parameter and extractable mismatch', 'DataError');
      if (Array.isArray(keyData.key_ops)) {
        for (var di = 0; di < keyData.key_ops.length; di++) {
          if (keyData.key_ops.indexOf(keyData.key_ops[di]) !== di) throw new DOMException('Duplicate key operation', 'DataError');
        }
      }
      var b = function (v) {
        if (typeof v !== 'string') throw new DOMException('Invalid keyData', 'DataError');
        try { return new Uint8Array(b64urlToBytes(v)); } catch (_) { throw new DOMException('Invalid keyData', 'DataError'); }
      };
      var jpk = b(keyData.pub);
      if (jpk.length !== pkLen) throw new DOMException('Invalid keyData', 'DataError');
      if (type === 'private') {
        var js = b(keyData.priv);
        if (js.length !== 32) throw new DOMException('Invalid keyData', 'DataError');
        mat = hybridKeyPair(name, js);
        if (!bytesEqual(mat.pk, jpk)) throw new DOMException('Invalid keyData', 'DataError');
      } else {
        hybridCheckPublic(h, jpk);
        mat = { pk: jpk };
      }
    } else {
      throw new DOMException('Unable to import ' + name + ' using ' + format + ' format', 'NotSupportedError');
    }
    var key = makeCryptoKey(type, extractable, { name: name }, canonicalUsages(Array.prototype.slice.call(keyUsages || [])));
    setKeyMaterial(key, mat);
    return key;
  }
  function exportHybridKey(format, key) {
    var name = ks(key).algorithm.name, mat = KEYMAT.get(key);
    if (format === 'raw-public') {
      if (ks(key).type !== 'public') throw new DOMException('Key must be a public key', 'InvalidAccessError');
      return copyBytes(mat.pk).buffer;
    }
    if (format === 'raw-seed') {
      if (ks(key).type !== 'private') throw new DOMException('Key must be a private key', 'InvalidAccessError');
      return copyBytes(mat.seed).buffer;
    }
    if (format === 'jwk') {

      var jwk = { kty: 'AKP', alg: name, pub: bytesToB64url(mat.pk), key_ops: ks(key).usages.slice(), ext: ks(key).extractable };
      if (ks(key).type === 'private') jwk.priv = bytesToB64url(mat.seed);
      return jwk;
    }
    throw new DOMException('Unable to export ' + name + ' ' + ks(key).type + ' key using ' + format + ' format', 'NotSupportedError');
  }

  var MLDSA = {
    'ML-DSA-44': { arc: 0x03, oid: 0x11, pk: 1312, seed: 32 },
    'ML-DSA-65': { arc: 0x03, oid: 0x12, pk: 1952, seed: 32 },
    'ML-DSA-87': { arc: 0x03, oid: 0x13, pk: 2592, seed: 32 },
    'ML-KEM-512': { arc: 0x04, oid: 0x01, pk: 800, seed: 64, kem: true },
    'ML-KEM-768': { arc: 0x04, oid: 0x02, pk: 1184, seed: 64, kem: true },
    'ML-KEM-1024': { arc: 0x04, oid: 0x03, pk: 1568, seed: 64, kem: true }
  };
  function mlDsaAlgId(name) { return [0x30, 0x0b, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, MLDSA[name].arc, MLDSA[name].oid]; }
  function derLen(n) { return n < 0x80 ? [n] : n < 0x100 ? [0x81, n] : [0x82, n >> 8, n & 0xff]; }
  function concatBytes(parts) {
    var len = 0, i, j;
    for (i = 0; i < parts.length; i++) len += parts[i].length;
    var out = new Uint8Array(len), o = 0;
    for (i = 0; i < parts.length; i++) for (j = 0; j < parts[i].length; j++) out[o++] = parts[i][j];
    return out;
  }
  function mlDsaPkcs8(name, seed) {
    var sl = MLDSA[name].seed;
    var body = concatBytes([[0x02, 0x01, 0x00], mlDsaAlgId(name), [0x04, sl + 2, 0x80, sl], seed]);
    return concatBytes([[0x30], derLen(body.length), body]);
  }
  function mlDsaSpki(name, pk) {
    var bits = concatBytes([[0x03], derLen(pk.length + 1), [0x00], pk]);
    var body = concatBytes([mlDsaAlgId(name), bits]);
    return concatBytes([[0x30], derLen(body.length), body]);
  }
  function bytesEqual(a, b) {
    if (a.length !== b.length) return false;
    for (var i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
    return true;
  }

  function derTlv(b, off) {
    if (off + 2 > b.length) throw new DOMException('Invalid keyData', 'DataError');
    var tag = b[off], len = b[off + 1], p = off + 2;
    if (len & 0x80) {
      var n = len & 0x7f;
      if (n < 1 || n > 3 || p + n > b.length) throw new DOMException('Invalid keyData', 'DataError');
      len = 0;
      for (var k = 0; k < n; k++) len = (len << 8) | b[p + k];
      p += n;
    }
    if (p + len > b.length) throw new DOMException('Invalid keyData', 'DataError');
    return { tag: tag, start: p, end: p + len };
  }

  function mlDsaParsePkcs8(name, bytes) {
    var b = asBytes(bytes);
    var top = derTlv(b, 0);
    if (top.tag !== 0x30 || top.end !== b.length) throw new DOMException('Invalid keyData', 'DataError');
    var ver = derTlv(b, top.start);
    if (ver.tag !== 0x02) throw new DOMException('Invalid keyData', 'DataError');
    var algId = mlDsaAlgId(name), a = ver.end;
    for (var q = 0; q < algId.length; q++) {
      if (b[a + q] !== algId[q]) throw new DOMException('Invalid keyData', 'DataError');
    }
    var oct = derTlv(b, a + algId.length);
    if (oct.tag !== 0x04) throw new DOMException('Invalid keyData', 'DataError');
    var inner = derTlv(b, oct.start);
    var seedLen = MLDSA[name].seed;
    if (inner.tag === 0x80) {
      if (inner.end - inner.start !== seedLen) throw new DOMException('Invalid keyData', 'DataError');
      return { seed: copyBytes(b, inner.start, inner.end) };
    }
    if (inner.tag === 0x04) return { sk: copyBytes(b, inner.start, inner.end) };
    if (inner.tag === 0x30) {
      var sd = derTlv(b, inner.start), ex = derTlv(b, sd.end);
      if (sd.tag !== 0x04 || ex.tag !== 0x04 || sd.end - sd.start !== seedLen) throw new DOMException('Invalid keyData', 'DataError');
      return { seed: copyBytes(b, sd.start, sd.end), sk: copyBytes(b, ex.start, ex.end) };
    }
    throw new DOMException('Invalid keyData', 'DataError');
  }

  function mlDsaPrivateMaterial(name, parsed) {
    if (parsed.seed) {
      var kp = pqcKeygen(name, parsed.seed);
      if (parsed.sk && !bytesEqual(kp.sk, parsed.sk)) throw new DOMException('Invalid keyData', 'DataError');
      return MLDSA[name].kem ? { seed: parsed.seed, pk: kp.pk, sk: kp.sk } : { seed: parsed.seed, pk: kp.pk };
    }
    if (MLDSA[name].kem) {

      var pkLen = MLDSA[name].pk, base = 384 * (pkLen - 32) / 384;
      if (parsed.sk.length !== base + pkLen + 64) throw new DOMException('Invalid keyData', 'DataError');
      return { sk: parsed.sk, pk: copyBytes(parsed.sk, base, base + pkLen) };
    }
    var pk = __crypto_mldsa_public_from_expanded(name, parsed.sk);
    if (pk === undefined) throw new DOMException('Invalid keyData', 'DataError');
    return { sk: parsed.sk, pk: asBytes(pk) };
  }
  function mlDsaParseSpki(name, bytes) {
    var want = mlDsaSpki(name, new Uint8Array(MLDSA[name].pk));
    var head = want.length - MLDSA[name].pk;
    if (bytes.length !== want.length || !bytesEqual(copyBytes(bytes, 0, head), copyBytes(want, 0, head))) {
      throw new DOMException('Invalid keyData', 'DataError');
    }
    return copyBytes(bytes, head);
  }
  function pqcKeygen(name, seed) {
    var kp = MLDSA[name].kem ? __crypto_mlkem_keygen(name, seed) : __crypto_mldsa_keygen(name, seed);
    return { pk: asBytes(kp.pk), sk: asBytes(MLDSA[name].kem ? kp.dk : kp.sk) };
  }
  function mlDsaKeyPair(name, seed) {
    var kp = pqcKeygen(name, seed);
    return MLDSA[name].kem ? { seed: seed, pk: kp.pk, sk: kp.sk } : { seed: seed, pk: kp.pk };
  }
  function mlDsaUsages(name, type, keyUsages) {
    var allowed = MLDSA[name].kem
      ? (type === 'private' ? ['decapsulateKey', 'decapsulateBits'] : ['encapsulateKey', 'encapsulateBits'])
      : (type === 'private' ? ['sign'] : ['verify']);
    var list = Array.prototype.slice.call(keyUsages || []);
    for (var i = 0; i < list.length; i++) {
      if (allowed.indexOf(list[i]) < 0) throw new DOMException('Unsupported key usage for an ' + name + ' key', 'SyntaxError');
    }
    if (type === 'private' && list.length === 0) {
      throw new DOMException('Usages cannot be empty when importing a private key.', 'SyntaxError');
    }
    return list;
  }
  function importMlDsaKey(format, keyData, alg, extractable, keyUsages) {
    var name = alg.name, type, mat;
    if (format === 'raw-public' || format === 'spki') {
      type = 'public';
      mlDsaUsages(name, type, keyUsages);
      var pk = format === 'spki' ? mlDsaParseSpki(name, asBytes(keyData)) : copyBytes(keyData);
      if (pk.length !== MLDSA[name].pk) throw new DOMException('Invalid keyData', 'DataError');
      mat = { pk: pk };
    } else if (format === 'raw-seed' || format === 'pkcs8') {
      type = 'private';
      mlDsaUsages(name, type, keyUsages);
      var parsed = format === 'pkcs8' ? mlDsaParsePkcs8(name, keyData) : { seed: copyBytes(keyData) };
      if (!parsed.seed) {
        throw new DOMException('Importing an ' + (MLDSA[name].kem ? 'ML-KEM' : 'ML-DSA') + ' PKCS#8 key without a seed is not supported', 'NotSupportedError');
      }
      if (parsed.seed.length !== MLDSA[name].seed) throw new DOMException('Invalid keyData', 'DataError');
      mat = mlDsaPrivateMaterial(name, parsed);
    } else if (format === 'jwk') {
      if (!keyData || typeof keyData !== 'object') throw new TypeError('importKey: jwk must be an object');
      if (keyData.kty !== 'AKP') throw new DOMException('Invalid JWK "kty" Parameter', 'DataError');
      type = keyData.priv !== undefined ? 'private' : 'public';
      mlDsaUsages(name, type, keyUsages);

      if (keyData.alg === undefined) throw new DOMException('Invalid keyData', 'DataError');
      if (keyData.alg !== name) throw new DOMException('JWK "alg" Parameter and algorithm name mismatch', 'DataError');
      if (Array.isArray(keyData.key_ops)) {
        for (var di = 0; di < keyData.key_ops.length; di++) {
          if (keyData.key_ops.indexOf(keyData.key_ops[di]) !== di) throw new DOMException('Duplicate key operation', 'DataError');
        }
        var ku = Array.prototype.slice.call(keyUsages || []);
        for (var ui = 0; ui < ku.length; ui++) {
          if (keyData.key_ops.indexOf(ku[ui]) < 0) throw new DOMException('Key operations and usage mismatch', 'DataError');
        }
      }
      if (keyData.use !== undefined && keyData.use !== (MLDSA[name].kem ? 'enc' : 'sig')) throw new DOMException('Invalid JWK "use" Parameter', 'DataError');
      if (keyData.ext === false && extractable) throw new DOMException('JWK "ext" Parameter and extractable mismatch', 'DataError');
      var b = function (v) {
        if (typeof v !== 'string') throw new DOMException('Invalid keyData', 'DataError');
        try { return new Uint8Array(b64urlToBytes(v)); } catch (_) { throw new DOMException('Invalid keyData', 'DataError'); }
      };
      var jpk = b(keyData.pub);
      if (jpk.length !== MLDSA[name].pk) throw new DOMException('Invalid keyData', 'DataError');
      if (type === 'private') {
        var jseed = b(keyData.priv);
        if (jseed.length !== MLDSA[name].seed) throw new DOMException('Invalid keyData', 'DataError');
        mat = mlDsaKeyPair(name, jseed);
        if (!bytesEqual(mat.pk, jpk)) throw new DOMException('Invalid keyData', 'DataError');
      } else {
        mat = { pk: jpk };
      }
    } else {
      throw new DOMException('Unable to import ' + name + ' using ' + format + ' format', 'NotSupportedError');
    }
    var key = makeCryptoKey(type, extractable, { name: name }, canonicalUsages(Array.prototype.slice.call(keyUsages || [])));
    setKeyMaterial(key, mat);
    return key;
  }
  function exportMlDsaKey(format, key) {
    var name = ks(key).algorithm.name, mat = KEYMAT.get(key);
    var refuse = function () {
      return new DOMException('Unable to export ' + name + ' ' + ks(key).type + ' key using ' + format + ' format', 'NotSupportedError');
    };
    if (format === 'raw-public' || format === 'spki') {
      if (ks(key).type !== 'public') throw new DOMException('Key must be a public key', 'InvalidAccessError');
      return (format === 'spki' ? mlDsaSpki(name, mat.pk) : copyBytes(mat.pk)).buffer;
    }
    if (format === 'raw-seed' || format === 'pkcs8') {
      if (ks(key).type !== 'private') throw new DOMException('Key must be a private key', 'InvalidAccessError');
      if (!mat.seed) throw new DOMException('The operation failed for an operation-specific reason', 'OperationError');
      return (format === 'pkcs8' ? mlDsaPkcs8(name, mat.seed) : copyBytes(mat.seed)).buffer;
    }
    if (format === 'jwk') {

      var jwk = { key_ops: ks(key).usages.slice(), ext: ks(key).extractable, kty: 'AKP', alg: name, pub: bytesToB64url(mat.pk) };
      if (ks(key).type === 'private') {
        if (!mat.seed) throw new DOMException('The operation failed for an operation-specific reason', 'OperationError');
        jwk.priv = bytesToB64url(mat.seed);
      }
      return jwk;
    }
    throw refuse();
  }
  function admitKemKey(alg, key, op, type) {
    if (!isMlKem(alg.name)) throw new DOMException('Unrecognized algorithm name', 'NotSupportedError');
    if (!isCryptoKeyBrand(key)) throw new TypeError(op + ': key is not a CryptoKey');
    if (ks(key).algorithm.name !== alg.name) throw new DOMException('Key algorithm mismatch', 'InvalidAccessError');
    if (ks(key).type !== type || ks(key).usages.indexOf(op) < 0) {
      throw new DOMException('Unable to use this key to ' + op, 'InvalidAccessError');
    }
  }
  function kemEncapsulate(name, key) {
    if (isHybridKem(name)) return hybridEncapsulate(name, KEYMAT.get(key).pk);
    return __crypto_mlkem_encapsulate(name, KEYMAT.get(key).pk);
  }
  function kemDecapsulate(name, key, ciphertext) {
    var ct = copyBytes(ciphertext);
    if (isHybridKem(name)) return hybridDecapsulate(name, KEYMAT.get(key), ct);
    try { return __crypto_mlkem_decapsulate(name, KEYMAT.get(key).sk, ct); }
    catch (_) { throw new DOMException('The operation failed for an operation-specific reason', 'OperationError'); }
  }
  function mlDsaContext(alg) {
    if (alg.context == null) return new Uint8Array(0);
    var c = copyBytes(alg.context);
    if (c.length > 255) throw new DOMException('ContextParams.context must be at most 255 bytes', 'OperationError');
    return c;
  }
  function isKmac(name) { return name === 'KMAC128' || name === 'KMAC256'; }

  var KMAC_MIN_KEY_BITS = 32;
  function kmacOutput(alg, material, data) {
    if (alg.outputLength === undefined) {
      throw nodeTypeError('ERR_MISSING_OPTION', "Failed to normalize algorithm: passed algorithm cannot be converted to 'KmacParams' because 'outputLength' is required in 'KmacParams'.");
    }
    var bits = Number(alg.outputLength) >>> 0;
    if (bits % 8 !== 0) throw new DOMException('Invalid KmacParams outputLength', 'NotSupportedError');
    var cust = alg.customization === undefined ? new Uint8Array(0) : asBytes(alg.customization);
    return __crypto_kmac(alg.name, material, data, cust, bits / 8);
  }
  function checkKmacUsages(name, usages) {
    var list = Array.prototype.slice.call(usages || []);
    for (var i = 0; i < list.length; i++) {
      if (list[i] !== 'sign' && list[i] !== 'verify') {
        throw new DOMException('Unsupported key usage for ' + name + ' key', 'SyntaxError');
      }
    }
    return canonicalUsages(list);
  }

  function isAead(name) { return name === 'ChaCha20-Poly1305' || name === 'AES-OCB'; }
  function aeadParams(alg) {
    if (alg.iv === undefined) {
      throw nodeTypeError('ERR_MISSING_OPTION', "Failed to normalize algorithm: passed algorithm cannot be converted to 'AeadParams' because 'iv' is required in 'AeadParams'.");
    }
    var iv = asBytes(alg.iv);
    var tagBits = alg.tagLength === undefined ? 128 : Number(alg.tagLength);
    if (alg.name === 'ChaCha20-Poly1305') {
      if (iv.length !== 12) throw new DOMException('algorithm.iv must contain exactly 12 bytes', 'OperationError');
      if (tagBits !== 128) throw new DOMException(tagBits + ' is not a valid ChaCha20-Poly1305 tag length', 'OperationError');
    } else {
      if (iv.length > 15) throw new DOMException('AES-OCB algorithm.iv must be no more than 15 bytes', 'OperationError');
      if (tagBits !== 64 && tagBits !== 96 && tagBits !== 128) {
        throw new DOMException(tagBits + ' is not a valid AES-OCB tag length', 'OperationError');
      }
      if (iv.length === 0) throw new DOMException('The operation failed for an operation-specific reason', 'OperationError');
    }
    var aad = alg.additionalData === undefined ? new Uint8Array(0) : asBytes(alg.additionalData);
    return { iv: iv, aad: aad, tagBytes: tagBits / 8 };
  }

  function ctrLength(alg) {
    var n = Number(alg.length);
    if (!(n >= 1 && n <= 128)) throw new DOMException('AES-CTR algorithm.length must be between 1 and 128', 'OperationError');
    return n;
  }

  function gcmTagBytes(alg) {
    var bits = alg.tagLength === undefined ? 128 : Number(alg.tagLength);
    if ([32, 64, 96, 104, 112, 120, 128].indexOf(bits) < 0) {
      throw new DOMException(bits + ' is not a valid AES-GCM tag length', 'OperationError');
    }
    return bits / 8;
  }

  var AEAD_USAGES = ['encrypt', 'decrypt', 'wrapKey', 'unwrapKey'];
  function aeadCheckUsages(name, keyUsages) {
    var list = Array.prototype.slice.call(keyUsages || []);
    for (var i = 0; i < list.length; i++) {
      if (AEAD_USAGES.indexOf(list[i]) < 0) throw new DOMException('Unsupported key usage for ' + name + ' key', 'SyntaxError');
    }
  }
  function aeadJwkBytes(name, jwk, extractable, keyUsages) {
    if (!jwk || typeof jwk !== 'object') throw new DOMException('Invalid keyData', 'DataError');
    if (jwk.kty === undefined) throw new DOMException('Invalid keyData', 'DataError');
    if (jwk.kty !== 'oct') throw new DOMException('Invalid JWK "kty" Parameter', 'DataError');
    if (typeof jwk.k !== 'string') throw new DOMException('Invalid keyData', 'DataError');
    if (name === 'ChaCha20-Poly1305' && jwk.alg !== undefined && jwk.alg !== 'C20P') {
      throw new DOMException('JWK "alg" does not match the requested algorithm', 'DataError');
    }
    if (jwk.use !== undefined && jwk.use !== 'enc') throw new DOMException('Invalid JWK "use" Parameter', 'DataError');
    if (jwk.ext === false && extractable) throw new DOMException('JWK "ext" Parameter and extractable mismatch', 'DataError');
    if (Array.isArray(jwk.key_ops)) {
      for (var d = 0; d < jwk.key_ops.length; d++) {
        if (jwk.key_ops.indexOf(jwk.key_ops[d]) !== d) throw new DOMException('Duplicate key operation', 'DataError');
      }
      var u = Array.prototype.slice.call(keyUsages || []);
      for (var j = 0; j < u.length; j++) {
        if (jwk.key_ops.indexOf(u[j]) < 0) throw new DOMException('Key operations and usage mismatch', 'DataError');
      }
    }

    try { return new Uint8Array(b64urlToBytes(jwk.k)); } catch (_) { throw new DOMException('Invalid key length', 'DataError'); }
  }
  function aeadEncrypt(alg, material, data) {
    var p = aeadParams(alg);
    return __crypto_aead_seal(alg.name, material, p.iv, p.aad, data, p.tagBytes);
  }
  function aeadDecrypt(alg, material, data) {
    var p = aeadParams(alg);
    var out = __crypto_aead_open(alg.name, material, p.iv, p.aad, data, p.tagBytes);
    if (out === null) throw new DOMException('The operation failed for an operation-specific reason', 'OperationError');
    return out;
  }
  var DERIVE_KEY_TOKEN = {};

  function truncateBits(ab, length) {
    var bytes = copyBytes(ab, 0, (length + 7) >> 3);
    if (length % 8 && bytes.length) bytes[bytes.length - 1] &= (0xff << (8 - (length % 8))) & 0xff;
    return bytes.buffer;
  }

  function admitMontgomery(alg, baseKey, usage) {
    if (!Object.prototype.hasOwnProperty.call(alg, 'public') || alg.public === undefined) {
      throw nodeTypeError('ERR_MISSING_OPTION', "Failed to normalize algorithm: passed algorithm cannot be converted to 'EcdhKeyDeriveParams' because 'public' is required in 'EcdhKeyDeriveParams'.");
    }
    if (!isCryptoKeyBrand(alg.public)) {
      throw nodeTypeError('ERR_INVALID_ARG_TYPE', 'Failed to normalize algorithm: public in passed algorithm is not of type CryptoKey.');
    }
    if (ks(baseKey).algorithm.name !== alg.name) throw new DOMException('Key algorithm mismatch', 'InvalidAccessError');
    if (ks(baseKey).usages.indexOf(usage) < 0) {
      throw new DOMException('baseKey does not have ' + usage + ' usage', 'InvalidAccessError');
    }
    if (ks(alg.public).type !== 'public') throw new DOMException('algorithm.public must be a public key', 'InvalidAccessError');
    if (ks(alg.public).algorithm.name !== alg.name) throw new DOMException('key algorithm mismatch', 'InvalidAccessError');
  }

  function hexBytes(h) { var o = []; for (var i = 0; i < h.length; i += 2) o.push(parseInt(h.substr(i, 2), 16)); return o; }
  var CFRG = {
    X25519: { len: 32, pkcs8: hexBytes('302e020100300506032b656e04220420'), spki: hexBytes('302a300506032b656e032100'),
      priv: ['deriveKey', 'deriveBits'], pub: [], alg: null },
    X448: { len: 56, pkcs8: hexBytes('3046020100300506032b656f043a0438'), spki: hexBytes('3042300506032b656f033900'),
      priv: ['deriveKey', 'deriveBits'], pub: [], alg: null },
    Ed25519: { len: 32, pkcs8: hexBytes('302e020100300506032b657004220420'), spki: hexBytes('302a300506032b6570032100'),
      priv: ['sign'], pub: ['verify'], alg: 'Ed25519' },
    Ed448: { len: 57, pkcs8: hexBytes('3047020100300506032b6571043b0439'), spki: hexBytes('3043300506032b6571033a00'),
      priv: ['sign'], pub: ['verify'], alg: 'Ed448' }
  };
  function cfrgPublicOf(name, priv) {
    return MONTGOMERY[name] ? MONTGOMERY[name].base(priv) : EDWARDS[name].pub(priv);
  }
  function startsWith(bytes, prefix) {
    if (bytes.length < prefix.length) return false;
    for (var i = 0; i < prefix.length; i++) if (bytes[i] !== prefix[i]) return false;
    return true;
  }

  function cfrgUnwrap(which, name, bytes) {
    var c = CFRG[name];
    if (startsWith(bytes, c[which]) && bytes.length === c[which].length + c.len) return copyBytes(bytes, c[which].length);
    for (var other in CFRG) {
      if (other !== name && startsWith(bytes, CFRG[other][which])) throw new DOMException('Invalid key type', 'DataError');
    }

    var parsesAsOther = false;
    try { (which === 'spki' ? __crypto_spki_import : __crypto_pkcs8_import)(bytes); parsesAsOther = true; } catch (_) {}
    throw new DOMException(parsesAsOther ? 'Invalid key type' : 'Invalid keyData', 'DataError');
  }
  function cfrgCheckUsages(name, type, keyUsages) {
    var c = CFRG[name];
    var allowed = type === 'private' ? c.priv : c.pub;
    var list = Array.prototype.slice.call(keyUsages || []);
    for (var i = 0; i < list.length; i++) {
      if (allowed.indexOf(list[i]) < 0) throw new DOMException('Unsupported key usage for ' + name + ' key', 'SyntaxError');
    }
    if (type === 'private' && list.length === 0) {
      throw new DOMException('Usages cannot be empty when importing a private key.', 'SyntaxError');
    }
    return list;
  }
  function importCfrgKey(format, keyData, alg, extractable, keyUsages) {
    var c = CFRG[alg.name];
    var type, material;
    if (format === 'pkcs8') { type = 'private'; material = cfrgUnwrap('pkcs8', alg.name, asBytes(keyData)); }
    else if (format === 'spki') { type = 'public'; material = cfrgUnwrap('spki', alg.name, asBytes(keyData)); }
    else if (format === 'raw' || format === 'raw-public') {
      type = 'public';
      material = copyBytes(keyData);
      if (material.length !== c.len) throw new DOMException('Invalid keyData', 'DataError');
    } else if (format === 'jwk') {
      if (!keyData || keyData.kty !== 'OKP') throw new DOMException('Invalid keyData', 'DataError');

      cfrgCheckUsages(alg.name, keyData.d !== undefined ? 'private' : 'public', keyUsages);
      if (keyData.crv === undefined) throw new DOMException('Invalid keyData', 'DataError');
      if (keyData.crv !== alg.name) throw new DOMException('JWK "crv" Parameter and algorithm name mismatch', 'DataError');

      if (keyData.use !== undefined && keyData.use !== (MONTGOMERY[alg.name] ? 'enc' : 'sig')) {
        throw new DOMException('Invalid JWK "use" Parameter', 'DataError');
      }
      if (keyData.alg !== undefined && c.alg && keyData.alg !== c.alg && keyData.alg !== 'EdDSA') {
        throw new DOMException('JWK "alg" does not match the requested algorithm', 'DataError');
      }
      if (Array.isArray(keyData.key_ops)) {
        var ops = keyData.key_ops;
        for (var di = 0; di < ops.length; di++) {
          if (ops.indexOf(ops[di]) !== di) throw new DOMException('Duplicate key operation', 'DataError');
        }
        for (var oi = 0; oi < (keyUsages || []).length; oi++) {
          if (ops.indexOf(keyUsages[oi]) < 0) throw new DOMException('Key operations and usage mismatch', 'DataError');
        }
      }
      if (keyData.ext === false && extractable) {
        throw new DOMException('JWK "ext" Parameter and extractable mismatch', 'DataError');
      }
      type = keyData.d !== undefined ? 'private' : 'public';
      try { material = b64urlToBytes(type === 'private' ? keyData.d : keyData.x); } catch (_) {
        throw new DOMException('Invalid keyData', 'DataError');
      }
      if (material.length !== c.len) throw new DOMException('Invalid keyData', 'DataError');
    } else {
      throw new DOMException('Unable to import ' + alg.name + ' using ' + format + ' format', 'NotSupportedError');
    }
    var list = cfrgCheckUsages(alg.name, type, keyUsages);
    var key = makeCryptoKey(type, extractable, { name: alg.name }, canonicalUsages(list));
    setKeyMaterial(key, material);
    return key;
  }
  function exportCfrgKey(format, key) {
    var name = ks(key).algorithm.name, c = CFRG[name], material = asBytes(KEYMAT.get(key));
    if (format === 'pkcs8') {
      if (ks(key).type !== 'private') throw new DOMException('Key must be a private key', 'InvalidAccessError');
      return __crypto_buf(new Uint8Array(c.pkcs8.concat(Array.prototype.slice.call(material))));
    }
    if (format === 'spki' || format === 'raw' || format === 'raw-public') {
      if (ks(key).type !== 'public') throw new DOMException('Key must be a public key', 'InvalidAccessError');
      return __crypto_buf(new Uint8Array(format === 'spki' ? c.spki.concat(Array.prototype.slice.call(material)) : Array.prototype.slice.call(material)));
    }
    if (format === 'jwk') {
      var jwk = {};
      jwk.key_ops = ks(key).usages.slice();
      jwk.ext = ks(key).extractable;
      if (c.alg) jwk.alg = c.alg;
      jwk.kty = 'OKP';
      jwk.crv = name;
      var pub = ks(key).type === 'private' ? cfrgPublicOf(name, material) : material;
      jwk.x = bytesToB64url(pub);
      if (ks(key).type === 'private') jwk.d = bytesToB64url(material);
      return jwk;
    }
    throw new DOMException('Unable to export ' + name + ' ' + ks(key).type + ' key using ' + format + ' format', 'NotSupportedError');
  }

  var XOF_PARAMS = { cSHAKE128: 'CShakeParams', cSHAKE256: 'CShakeParams',
    TurboSHAKE128: 'TurboShakeParams', TurboSHAKE256: 'TurboShakeParams',
    KT128: 'KangarooTwelveParams', KT256: 'KangarooTwelveParams' };
  function xofDigest(alg, data) {
    var dict = XOF_PARAMS[alg.name];
    if (alg.outputLength === undefined) {
      throw nodeTypeError('ERR_MISSING_OPTION', "Failed to normalize algorithm: passed algorithm cannot be converted to '" + dict +
        "' because 'outputLength' is required in '" + dict + "'.");
    }
    var bits = Number(alg.outputLength) >>> 0;
    if (dict === 'CShakeParams') {
      if (bits % 8 !== 0) throw new DOMException('Invalid CShakeParams outputLength', 'NotSupportedError');

      if (alg.customization !== undefined && asBytes(alg.customization).length) {
        throw new DOMException('Unsupported CShakeParams customization', 'NotSupportedError');
      }
      if (alg.functionName !== undefined && asBytes(alg.functionName).length) {
        throw new DOMException('Unsupported CShakeParams functionName', 'NotSupportedError');
      }
      return __crypto_xof(alg.name, data, bits / 8, new Uint8Array(0), new Uint8Array(0));
    }
    if (bits === 0 || bits % 8 !== 0) throw new DOMException('Invalid ' + dict + ' outputLength', 'OperationError');
    if (dict === 'TurboShakeParams') {
      var dom = alg.domainSeparation === undefined ? 0x1f : Number(alg.domainSeparation);
      if (!(dom >= 0x01 && dom <= 0x7f)) {
        throw new DOMException('TurboShakeParams.domainSeparation must be in range 0x01-0x7f', 'OperationError');
      }
      return __crypto_xof(alg.name, data, bits / 8, dom, undefined);
    }

    var ktCust = alg.customization === undefined ? new Uint8Array(0) : asBytes(alg.customization);
    if (ktCust.length > 512) {
      throw new DOMException('KangarooTwelveParams.customization must be at most 512 bytes', 'OperationError');
    }
    return __crypto_xof(alg.name, data, bits / 8, undefined, ktCust);
  }
  function isArgon2(name) { return name === 'Argon2d' || name === 'Argon2i' || name === 'Argon2id'; }

  function argon2DeriveBits(alg, material, length) {
    if (!Object.prototype.hasOwnProperty.call(alg, 'nonce') || alg.nonce === undefined) {
      throw nodeTypeError('ERR_MISSING_OPTION', "Failed to normalize algorithm: passed algorithm cannot be converted to 'Argon2Params' because 'nonce' is required in 'Argon2Params'.");
    }
    if (alg.version !== undefined && alg.version !== 0x13) {
      throw new DOMException(alg.version + ' is not a valid Argon2 version', 'OperationError');
    }
    if (length == null) throw new DOMException('length cannot be null', 'OperationError');
    if (length % 8 !== 0) throw new DOMException('length must be a multiple of 8', 'OperationError');
    if (length < 32) throw new DOMException('length must be >= 32', 'OperationError');
    var passes = Number(alg.passes) >>> 0, par = Number(alg.parallelism) >>> 0, mem = Number(alg.memory) >>> 0;
    if (passes === 0) throw new DOMException('passes must be > 0', 'OperationError');
    if (par === 0 || par > 16777215) throw new DOMException('parallelism must be > 0 and <= 16777215', 'OperationError');
    if (mem < 8 * par) throw new DOMException('memory must be at least 8 times the degree of parallelism', 'OperationError');
    var nonce = asBytes(alg.nonce);
    if (nonce.length < 8) throw new DOMException('nonce must be at least 8 bytes', 'OperationError');
    var secret = alg.secretValue === undefined ? new Uint8Array(0) : asBytes(alg.secretValue);
    var ad = alg.associatedData === undefined ? new Uint8Array(0) : asBytes(alg.associatedData);
    return __crypto_argon2(alg.name, material, nonce, secret, ad, passes, mem, par, length / 8);
  }

  var MONTGOMERY = {
    X25519: { len: 32, dh: function (k, u) { return __crypto_x25519(k, u); }, base: function (k) { return __crypto_x25519_base(k); } },
    X448: { len: 56, dh: function (k, u) { return __crypto_x448(k, u); }, base: function (k) { return __crypto_x448_base(k); } }
  };
  var EDWARDS = {
    Ed25519: { seed: 32, pub: function (s) { return __crypto_ed25519_pubkey(s); },
      sign: function (s, m) { return __crypto_ed25519_sign(s, m); }, verify: function (p, m, g) { return __crypto_ed25519_verify(p, m, g); } },
    Ed448: { seed: 57, pub: function (s) { return __crypto_ed448_pubkey(s); },
      sign: function (s, m, c) { return __crypto_ed448_sign(s, m, c); }, verify: function (p, m, g, c) { return __crypto_ed448_verify(p, m, g, c); } }
  };

  var USAGE_ORDER = ['encrypt', 'decrypt', 'sign', 'verify', 'deriveKey', 'deriveBits', 'wrapKey', 'unwrapKey',
    'encapsulateKey', 'encapsulateBits', 'decapsulateKey', 'decapsulateBits'];
  function canonicalUsages(usages) {
    var list = Array.prototype.slice.call(usages || []);
    return USAGE_ORDER.filter(function (u) { return list.indexOf(u) >= 0; });
  }

  function importKdfKey(format, keyData, alg, extractable, keyUsages) {

    if ((format !== 'raw' || isArgon2(alg.name)) && format !== 'raw-secret') {
      throw new DOMException('Unable to import ' + alg.name + ' using ' + format + ' format', 'NotSupportedError');
    }
    if (extractable) throw new DOMException(alg.name + ' keys are not extractable', 'SyntaxError');
    var list = Array.prototype.slice.call(keyUsages || []);
    for (var i = 0; i < list.length; i++) {
      if (list[i] !== 'deriveKey' && list[i] !== 'deriveBits') {
        throw new DOMException('Unsupported key usage for a ' + alg.name + ' key', 'SyntaxError');
      }
    }
    if (list.length === 0) throw new DOMException('Usages cannot be empty when importing a secret key.', 'SyntaxError');
    var key = makeCryptoKey('secret', false, { name: alg.name }, canonicalUsages(list));
    setKeyMaterial(key, copyBytes(keyData));
    return key;
  }
  function unsupportedAlgorithm() {
    return new DOMException('Unrecognized algorithm name', 'NotSupportedError');
  }

  var HASH_MEMBER_ALGS = { 'HMAC': 1, 'ECDSA': 1, 'RSA-PSS': 1, 'RSASSA-PKCS1-v1_5': 1, 'RSA-OAEP': 1, 'HKDF': 1, 'PBKDF2': 1 };
  function defineOwn(obj, key, value) {
    Object.defineProperty(obj, key, { value: value, writable: true, enumerable: true, configurable: true });
  }
  function normalizeAlg(a) {

    if (a === null || (typeof a !== 'object' && typeof a !== 'function')) {
      if (typeof a === 'symbol') throw new TypeError('Cannot convert a Symbol value to a string');
      return { name: canonicalAlgorithmName(String(a)) };
    }
    if (a.name === undefined) {
      throw nodeTypeError('ERR_MISSING_OPTION', "Failed to normalize algorithm: passed algorithm cannot be converted to 'Algorithm' because 'name' is required in 'Algorithm'.");
    }
    if (typeof a.name !== 'string') {
      var renamed = {};
      Object.keys(a).forEach(function (key) { defineOwn(renamed, key, a[key]); });
      defineOwn(renamed, 'name', String(a.name));
      a = renamed;
    }
    if (a && typeof a === 'object' && typeof a.name === 'string') {
      var normalized = {};
      Object.keys(a).forEach(function (key) { defineOwn(normalized, key, a[key]); });
      defineOwn(normalized, 'name', canonicalAlgorithmName(a.name));

      var hv = HASH_MEMBER_ALGS[normalized.name] ? a.hash : undefined;
      if (hv && typeof hv === 'object') {
        var hn = hv.name;
        if (hn === undefined) throw new TypeError("Failed to normalize algorithm: hash: Missing required member 'name'.");
        defineOwn(normalized, 'hash', { name: canonicalAlgorithmName(String(hn)) });
      } else if (typeof hv === 'string') {
        defineOwn(normalized, 'hash', { name: canonicalAlgorithmName(hv) });
      }
      if (Object.prototype.hasOwnProperty.call(normalized, 'hash') && normalized.hash) admitHashMember(normalized.hash.name);
      return normalized;
    }
    throw new TypeError('Algorithm: expected a string or an object with a name');
  }

  var SIGNATURE_HASHES = ['SHA-1', 'SHA-256', 'SHA-384', 'SHA-512', 'SHA3-256', 'SHA3-384', 'SHA3-512'];
  function admitHashMember(name) {
    if (SIGNATURE_HASHES.indexOf(name) >= 0) return;
    if (name === 'cSHAKE128' || name === 'cSHAKE256') {
      throw nodeTypeError('ERR_MISSING_OPTION', "Failed to normalize algorithm: passed algorithm cannot be converted to 'CShakeParams' because 'outputLength' is required in 'CShakeParams'.");
    }
    throw new DOMException('Unrecognized algorithm name', 'NotSupportedError');
  }

  function admitSignatureKey(alg, key, op) {
    if (!isCryptoKeyBrand(key)) throw new TypeError(op + ': not a CryptoKey');
    if (ks(key).algorithm.name !== alg.name) throw new DOMException('Key algorithm mismatch', 'InvalidAccessError');
    var wantType = alg.name === 'HMAC' || isKmac(alg.name) ? 'secret' : (op === 'sign' ? 'private' : 'public');
    if (ks(key).type !== wantType || ks(key).usages.indexOf(op) < 0) {
      throw new DOMException('Unable to use this key to ' + op, 'InvalidAccessError');
    }
  }

  var CIPHER_ADMITTED = false;
  function wrapCipher(fn) {
    CIPHER_ADMITTED = true;
    try { return fn(); } finally { CIPHER_ADMITTED = false; }
  }
  function admitCipherKey(alg, key, op) {
    if (!isCryptoKeyBrand(key)) throw new TypeError(op + ': not a CryptoKey');
    if (CIPHER_ADMITTED) return;
    if (ks(key).algorithm.name !== alg.name) throw new DOMException('Key algorithm mismatch', 'InvalidAccessError');
    var wantType = alg.name === 'RSA-OAEP' ? (op === 'encrypt' ? 'public' : 'private') : 'secret';
    if (ks(key).type !== wantType || ks(key).usages.indexOf(op) < 0) {
      throw new DOMException('Unable to use this key to ' + op, 'InvalidAccessError');
    }
  }

  function admitWrappingKey(alg, key, op) {
    if (!isCryptoKeyBrand(key)) throw new TypeError(op + ': not a CryptoKey');
    if (ks(key).algorithm.name !== alg.name) throw new DOMException('Key algorithm mismatch', 'InvalidAccessError');
    if (ks(key).usages.indexOf(op) < 0) throw new DOMException('Unable to use this key to ' + op, 'InvalidAccessError');
  }

  var RSA_JWK_ALG = {
    'RSASSA-PKCS1-v1_5': function (h) { return h === 'SHA-1' ? 'RS1' : 'RS' + h.replace(/^SHA3?-/, (h.indexOf('SHA3') === 0 ? '3-' : '')); },
    'RSA-PSS': function (h) { return h === 'SHA-1' ? 'PS1' : 'PS' + h.replace(/^SHA3?-/, (h.indexOf('SHA3') === 0 ? '3-' : '')); },
    'RSA-OAEP': function (h) { return h === 'SHA-1' ? 'RSA-OAEP' : 'RSA-OAEP-' + h.replace(/^SHA3?-/, (h.indexOf('SHA3') === 0 ? '3-' : '')); }
  };

  function rsaB64(v) {
    var b = asBytes(__crypto_buf(v)), i = 0;
    while (i < b.length - 1 && b[i] === 0) i++;
    return bytesToB64url(copyBytes(b, i));
  }

  var RAW_FORMATS = ['raw', 'raw-secret', 'raw-public', 'raw-private', 'raw-seed'];
  function admitRawExportFormat(format, key) {
    var name = ks(key).algorithm.name;
    var refuse = function () {
      return new DOMException('Unable to export ' + name + ' ' + ks(key).type + ' key using ' + format + ' format', 'NotSupportedError');
    };

    if (format === 'spki' || format === 'pkcs8') {
      if (ks(key).type === 'secret') throw refuse();
      if (format === 'spki' && ks(key).type !== 'public') throw new DOMException('Key must be a public key', 'InvalidAccessError');
      if (format === 'pkcs8' && ks(key).type !== 'private') throw new DOMException('Key must be a private key', 'InvalidAccessError');
      return format;
    }
    if (RAW_FORMATS.indexOf(format) < 0) return format;
    if (ks(key).type === 'secret') {
      if (format === 'raw-secret') return 'raw-secret';
      if (format === 'raw' && !isKmac(name) && !isAead(name)) return 'raw';
      throw refuse();
    }
    if (name === 'ECDSA' || name === 'ECDH') {
      if (format === 'raw' || format === 'raw-public') {
        if (ks(key).type !== 'public') throw new DOMException('Key must be a public key', 'InvalidAccessError');
        return 'raw';
      }
      throw refuse();
    }
    throw refuse();
  }

  function edContext(alg) {
    if (alg.name !== 'Ed448' || alg.context == null) return undefined;
    var c = copyBytes(alg.context);
    if (c.length > 255) throw new DOMException('ContextParams.context must be at most 255 bytes', 'OperationError');
    return c;
  }
  function nodeTypeError(code, message) {
    var error = new TypeError(message);
    error.code = code;
    return error;
  }
  function requireEcdhPublic(alg) {
    if (!Object.prototype.hasOwnProperty.call(alg, 'public')) {
      throw nodeTypeError('ERR_MISSING_OPTION', 'ECDH: public is required');
    }
    if (!isCryptoKeyBrand(alg.public)) {
      throw nodeTypeError('ERR_INVALID_ARG_TYPE', 'ECDH: public must be a CryptoKey');
    }
    return alg.public;
  }
  function admitEcdh(baseKey, alg, usage) {
    if (!isCryptoKeyBrand(baseKey)) throw new TypeError('ECDH: baseKey is not a CryptoKey');
    var publicKey = requireEcdhPublic(alg);
    if (ks(baseKey).type !== 'private') {
      throw new DOMException('baseKey must be a private key', 'InvalidAccessError');
    }
    if (ks(baseKey).algorithm.name !== 'ECDH' || ks(publicKey).algorithm.name !== 'ECDH') {
      throw new TypeError('key algorithm mismatch');
    }
    if (ks(baseKey).usages.indexOf(usage) < 0) {
      throw new DOMException('baseKey does not have ' + usage + ' usage', 'InvalidAccessError');
    }
    if (ks(publicKey).type !== 'public') {
      throw new DOMException('algorithm.public must be a public key', 'InvalidAccessError');
    }
    return publicKey;
  }
  function hashOf(alg) {
    var h = alg && alg.hash;
    if (typeof h === 'string') return canonicalAlgorithmName(h);
    if (h && typeof h.name === 'string') return canonicalAlgorithmName(h.name);
    throw nodeTypeError('ERR_MISSING_OPTION', 'Algorithm: a hash is required');
  }

  function hashAlg(alg) { return { name: hashOf(alg) }; }

  function octJwkAdmitAlg(algorithm, jwk) {
    if (!jwk || jwk.alg === undefined) return;
    var name = algorithm && algorithm.name;
    if (name !== 'HMAC' && name !== 'KMAC128' && name !== 'KMAC256') return;
    var expected = jwkOctAlg(algorithm);
    if (expected === undefined && name === 'HMAC') return;
    if (jwk.alg !== expected) throw new DOMException('JWK "alg" does not match the requested algorithm', 'DataError');
  }
  function jwkOctAlg(algorithm, bitLen) {
    var name = algorithm && algorithm.name;
    if (name === 'HMAC') {
      var h = (algorithm.hash && algorithm.hash.name) || algorithm.hash;
      if (h === 'SHA-1') return 'HS1';
      if (h === 'SHA-256') return 'HS256';
      if (h === 'SHA-384') return 'HS384';
      if (h === 'SHA-512') return 'HS512';
      return undefined;
    }
    var suffix;
    if (name === 'AES-GCM') suffix = 'GCM';
    else if (name === 'AES-CBC') suffix = 'CBC';
    else if (name === 'AES-CTR') suffix = 'CTR';
    else if (name === 'AES-KW') suffix = 'KW';
    else if (name === 'AES-OCB') suffix = 'OCB';
    if (name === 'ChaCha20-Poly1305') return 'C20P';
    if (name === 'KMAC128') return 'K128';
    if (name === 'KMAC256') return 'K256';
    if (suffix && bitLen) return 'A' + bitLen + suffix;
    return undefined;
  }
  function hashName(h) {
    if (h == null) return h;
    if (typeof h === 'string') return h;
    if (typeof h.name === 'string') return h.name;
    return h;
  }
  function isRsaAlg(n) {
    return n === 'RSASSA-PKCS1-v1_5' || n === 'RSA-PSS' || n === 'RSA-OAEP';
  }
  function ecCurveBytes(curve) {
    if (curve === 'P-256') return 32;
    if (curve === 'P-384') return 48;
    if (curve === 'P-521') return 66;
    throw new TypeError('EC: unsupported namedCurve ' + curve);
  }
  function normalizeEcCurve(curve) {
    curve = curve || 'P-256';
    ecCurveBytes(curve);
    return curve;
  }

  function b64urlToBytes(s) {
    var b64 = String(s).replace(/-/g, '+').replace(/_/g, '/');
    while (b64.length % 4) b64 += '=';
    var bin = atob(b64);
    var out = [];
    for (var i = 0; i < bin.length; i++) out.push(bin.charCodeAt(i) & 0xff);
    return out;
  }

  function bytesToB64url(ab) {
    var view = new Uint8Array(ab);
    var bin = '';
    for (var i = 0; i < view.length; i++) bin += String.fromCharCode(view[i]);
    return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  }
  function ecJwkPoint(jwk, curve) {
    if (!jwk || jwk.kty !== 'EC' || jwk.crv !== curve || typeof jwk.x !== 'string' || typeof jwk.y !== 'string') {
      throw new TypeError("importKey: EC jwk requires kty 'EC', crv '" + curve + "', x and y");
    }
    var cb = ecCurveBytes(curve);
    var x = b64urlToBytes(jwk.x);
    var y = b64urlToBytes(jwk.y);
    if (x.length !== cb || y.length !== cb) throw new TypeError('importKey: EC ' + curve + ' jwk coordinates must be ' + cb + ' bytes');
    var point = [0x04];
    for (var i = 0; i < x.length; i++) point.push(x[i]);
    for (var j = 0; j < y.length; j++) point.push(y[j]);
    return new Uint8Array(point);
  }

  var EC_P256_SPKI_PREFIX = [0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce,
    0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00];

  var EC_P384_SPKI_PREFIX = [0x30, 0x76, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce,
    0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x22, 0x03, 0x62, 0x00];
  var EC_P521_SPKI_PREFIX = [0x30, 0x81, 0x9b, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48,
    0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x23, 0x03, 0x81, 0x86, 0x00];
  function ecSpkiPrefix(curve) {
    if (curve === 'P-256') return EC_P256_SPKI_PREFIX;
    if (curve === 'P-384') return EC_P384_SPKI_PREFIX;
    if (curve === 'P-521') return EC_P521_SPKI_PREFIX;
    throw new TypeError('EC: unsupported namedCurve ' + curve);
  }
  function asBytes(src) {
    if (src instanceof ArrayBuffer) return new Uint8Array(src);
    if (ArrayBuffer.isView(src)) return new Uint8Array(src.buffer, src.byteOffset, src.byteLength);
    return new Uint8Array(src);
  }

  function copyBytes(src, start, end) {
    var a = asBytes(src);
    var from = start === undefined ? 0 : start, to = end === undefined ? a.length : Math.min(end, a.length);
    var len = Math.max(0, to - from);
    var out = new Uint8Array(len);

    if (len > 0) out.set(new Uint8Array(a.buffer, a.byteOffset + from, len));
    return out;
  }

  function materialBytes(material) {
    if (material instanceof ArrayBuffer || ArrayBuffer.isView(material) || Array.isArray(material)) return asBytes(material);
    if (material && typeof material === 'object') {
      var parts = [], keys = Object.keys(material).sort();
      for (var i = 0; i < keys.length; i++) {
        var v = material[keys[i]];
        if (v == null) continue;
        var vb = asBytes(v), kb = [];
        for (var c = 0; c < keys[i].length; c++) kb.push(keys[i].charCodeAt(c) & 0xff);
        parts.push([kb.length], kb, [vb.length >>> 24, (vb.length >>> 16) & 0xff, (vb.length >>> 8) & 0xff, vb.length & 0xff], vb);
      }
      return concatBytes(parts);
    }
    return asBytes(material);
  }
  function keyMaterialToken(material) {
    var bytes;
    try { bytes = materialBytes(material); } catch (_) { return {}; }
    outer: for (var i = 0; i < KEYMAT_TOKENS.length; i++) {
      var prior = KEYMAT_TOKENS[i];
      if (prior.bytes.length !== bytes.length) continue;
      for (var j = 0; j < bytes.length; j++) {
        if (prior.bytes[j] !== bytes[j]) continue outer;
      }
      return prior.token;
    }
    var token = {};
    KEYMAT_TOKENS.push({ bytes: Array.prototype.slice.call(bytes), token: token });
    return token;
  }
  function setKeyMaterial(key, material) {
    KEYMAT.set(key, material);
    __crypto_key_slot_set(key, 'material', material);
    __crypto_key_slot_set(key, 'token', keyMaterialToken(material));
  }

  var KEYSLOTS = new WeakMap();
  var CONSTRUCTING_KEY = false;
  function CryptoKey() {
    if (!CONSTRUCTING_KEY) {
      var err = new TypeError('Illegal constructor');
      err.code = 'ERR_ILLEGAL_CONSTRUCTOR';
      throw err;
    }
  }
  function makeCryptoKey(type, extractable, algorithm, usages) {
    CONSTRUCTING_KEY = true;
    var key;
    try { key = new CryptoKey(); } finally { CONSTRUCTING_KEY = false; }

    var canonical = canonicalUsages(usages);

    var slots = {
      type: type,
      extractable: !!extractable,
      algorithm: cloneSlotValue(algorithm),
      usages: canonical,
      publicAlgorithm: cloneSlotValue(algorithm),
      publicUsages: canonical.slice()
    };
    KEYSLOTS.set(key, slots);
    __crypto_key_slot_set(key, 'type', slots.type);
    __crypto_key_slot_set(key, 'extractable', slots.extractable);
    __crypto_key_slot_set(key, 'algorithm', slots.algorithm);
    __crypto_key_slot_set(key, 'usages', slots.usages);
    return key;
  }

  function cloneSlotValue(v) {
    if (v === null || typeof v !== 'object') return v;
    if (ArrayBuffer.isView(v)) return copyBytes(v);
    if (Array.isArray(v)) return v.map(cloneSlotValue);
    var out = {};
    Object.keys(v).forEach(function (k) {
      Object.defineProperty(out, k, { value: cloneSlotValue(v[k]), writable: true, enumerable: true, configurable: true });
    });
    return out;
  }

  function ks(v) { return (typeof v === 'object' && v !== null && KEYSLOTS.get(v)) || v; }
  function isCryptoKeyBrand(v) { return typeof v === 'object' && v !== null && KEYSLOTS.has(v); }

  var INTERNAL_KEY_READS = 0;
  function keySlots(self) {
    var slots = (typeof self === 'object' && self !== null) ? KEYSLOTS.get(self) : undefined;
    if (!slots) {
      var err = new TypeError('Value of "this" must be of type CryptoKey');
      err.code = 'ERR_INVALID_THIS';
      throw err;
    }
    return slots;
  }
  ['type', 'extractable', 'algorithm', 'usages'].forEach(function (field) {
    var publicField = field === 'algorithm' ? 'publicAlgorithm' : field === 'usages' ? 'publicUsages' : field;
    var getter = { get: function () {
      var slots = keySlots(this);
      return INTERNAL_KEY_READS > 0 ? slots[field] : slots[publicField];
    } }.get;
    Object.defineProperty(getter, 'name', { value: 'get ' + field });
    Object.defineProperty(CryptoKey.prototype, field, { get: getter, enumerable: true, configurable: true });
  });
  Object.defineProperty(CryptoKey.prototype, Symbol.for('nodejs.util.inspect.custom'), {
    value: function (depth, options, inspect) {
      var slots = keySlots(this);
      var view = { type: slots.type, extractable: slots.extractable, algorithm: slots.algorithm, usages: slots.usages };

      if (typeof inspect !== 'function') {
        inspect = typeof __cruft_util_inspect === 'function' ? __cruft_util_inspect : undefined;
        if (inspect === undefined) return view;
      }

      if (typeof depth === 'number' && depth < 0) return 'CryptoKey {}';

      var remaining = options ? options.depth : undefined;
      var nested = Object.assign({}, options, {
        depth: remaining == null ? null : remaining - 1
      });
      return 'CryptoKey ' + inspect(view, nested);
    },
    configurable: true
  });

  var RSA_USAGES = {
    'RSA-PSS': { private: ['sign'], public: ['verify'] },
    'RSASSA-PKCS1-v1_5': { private: ['sign'], public: ['verify'] },
    'RSA-OAEP': { private: ['decrypt', 'unwrapKey'], public: ['encrypt', 'wrapKey'] }
  };
  function rsaAdmitImport(format, keyData, alg, extractable, keyUsages) {
    var jwk = format === 'jwk';
    if (jwk && keyData && keyData.kty !== 'RSA') throw new DOMException('Invalid JWK "kty" Parameter', 'DataError');
    var type = format === 'pkcs8' || (jwk && keyData && keyData.d !== undefined) ? 'private' : 'public';
    var allowed = RSA_USAGES[alg.name][type];
    var list = Array.prototype.slice.call(keyUsages || []);
    for (var i = 0; i < list.length; i++) {
      if (allowed.indexOf(list[i]) < 0) throw new DOMException('Unsupported key usage for ' + alg.name + ' key', 'SyntaxError');
    }
    if (type === 'private' && list.length === 0) {
      throw new DOMException('Usages cannot be empty when importing a private key.', 'SyntaxError');
    }
    if (!jwk) return;
    var want = alg.name === 'RSA-OAEP' ? 'enc' : 'sig';
    if (keyData.use !== undefined && keyData.use !== want) throw new DOMException('Invalid JWK "use" Parameter', 'DataError');
    if (Array.isArray(keyData.key_ops)) {
      for (var d = 0; d < keyData.key_ops.length; d++) {
        if (keyData.key_ops.indexOf(keyData.key_ops[d]) !== d) throw new DOMException('Duplicate key operation', 'DataError');
      }
      for (var j = 0; j < list.length; j++) {
        if (keyData.key_ops.indexOf(list[j]) < 0) throw new DOMException('Key operations and usage mismatch', 'DataError');
      }
    }
    if (keyData.ext === false && extractable) throw new DOMException('JWK "ext" Parameter and extractable mismatch', 'DataError');
    if (keyData.alg !== undefined) {
      var h = hashOf(alg);
      var expected = h.indexOf('SHA3-') === 0 ? undefined : RSA_JWK_ALG[alg.name](h);
      if (keyData.alg !== expected) throw new DOMException('JWK "alg" does not match the requested algorithm', 'DataError');
    }
    var members = type === 'private' ? ['n', 'e', 'd', 'p', 'q', 'dp', 'dq', 'qi'] : ['n', 'e'];
    for (var m = 0; m < members.length; m++) {
      if (typeof keyData[members[m]] !== 'string') throw new DOMException('Invalid keyData', 'DataError');
    }
  }

  function rsaKeyAlgorithm(name, material, hash) {
    var nb = asBytes(__crypto_buf(material.n)), ni = 0;
    while (ni < nb.length && nb[ni] === 0) ni++;
    var bitsN = (nb.length - ni) * 8;
    if (ni < nb.length) { for (var top = nb[ni]; top < 0x80; top <<= 1) bitsN--; }
    var eb = asBytes(__crypto_buf(material.e)), ei = 0;
    while (ei < eb.length - 1 && eb[ei] === 0) ei++;
    return { name: name, modulusLength: bitsN, publicExponent: copyBytes(eb, ei), hash: hash };
  }

  function derFromKeyBytes(bytes) {
    var b = asBytes(bytes);
    if (b.length > 10 && b[0] === 0x2d) {
      var text = '';
      for (var i = 0; i < b.length; i++) text += String.fromCharCode(b[i]);
      var body = text.replace(/-----[^-]+-----/g, '').replace(/\s+/g, '');
      b = new Uint8Array(b64urlToBytes(body.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')));
    }
    return b;
  }

  function ecMaterialFromBytes(type, curve, bytes) {
    var b;
    try { b = derFromKeyBytes(bytes); } catch (_) { return undefined; }
    if (b.length === 0) return undefined;
    var cb = ecCurveBytes(curve);
    if (type === 'public') {
      var pfx = ecSpkiPrefix(curve);
      if (b.length !== pfx.length + 1 + 2 * cb || b[pfx.length] !== 0x04) return undefined;
      for (var i = 0; i < pfx.length; i++) if (b[i] !== pfx[i]) return undefined;
      return copyBytes(b, pfx.length);
    }
    var info;
    try { info = __crypto_pkcs8_import(b); } catch (_) { return undefined; }
    if (!info || info.kind === 'rsa' || !info.scalar) return undefined;
    var scalar = asBytes(info.scalar);
    return scalar.length === cb ? copyBytes(scalar) : undefined;
  }

  function cfrgMaterialFromBytes(type, name, bytes) {
    try {
      var b = derFromKeyBytes(bytes);
      if (b.length === 0) return undefined;
      return cfrgUnwrap(type === 'public' ? 'spki' : 'pkcs8', name, b);
    } catch (_) { return undefined; }
  }
  function derEncodeLength(n) {
    if (n < 0x80) return [n];
    var out = [];
    while (n > 0) { out.unshift(n & 0xff); n = Math.floor(n / 256); }
    return [0x80 | out.length].concat(out);
  }

  function derEncodeTlv(tag, body) { return [tag].concat(derEncodeLength(body.length), body); }
  function derEncodeSeq(parts) {
    var body = [];
    for (var i = 0; i < parts.length; i++) body = body.concat(parts[i]);
    return new Uint8Array(derEncodeTlv(0x30, body));
  }

  var RSA_ALG_ID = [0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00];
  function rsaMaterialFromBytes(type, bytes) {
    var b;
    try { b = derFromKeyBytes(bytes); } catch (_) { return undefined; }
    if (b.length === 0) return undefined;
    var info;
    try { info = type === 'public' ? __crypto_spki_import(b) : __crypto_pkcs8_import(b); } catch (_) { info = undefined; }
    if (!info || info.kind !== 'rsa') {

      try {
        info = type === 'public'
          ? __crypto_spki_import(derEncodeSeq([RSA_ALG_ID, derEncodeTlv(0x03, [0x00].concat(Array.prototype.slice.call(b)))]))
          : __crypto_pkcs8_import(derEncodeSeq([[0x02, 0x01, 0x00], RSA_ALG_ID, derEncodeTlv(0x04, Array.prototype.slice.call(b))]));
      } catch (_) { return undefined; }
      if (!info || info.kind !== 'rsa') return undefined;
    }
    return type === 'public' ? { n: info.n, e: info.e }
      : { n: info.n, e: info.e, d: info.d, p: info.p, q: info.q, dp: info.dp, dq: info.dq, qi: info.qi };
  }
  Object.defineProperty(globalThis, '__cruft_clone_crypto_key', {
    value: function(type, extractable, algorithm, usages, material) {
      if (algorithm && isRsaAlg(algorithm.name) && type !== 'secret' && material && !material.n) {
        var rsaMat = rsaMaterialFromBytes(type, material);
        if (rsaMat) {
          material = rsaMat;
          algorithm = rsaKeyAlgorithm(algorithm.name, rsaMat, algorithm.hash);
        }
      } else if (algorithm && (algorithm.name === 'ECDSA' || algorithm.name === 'ECDH') && type !== 'secret' && material) {
        var ecCurve = normalizeEcCurve(algorithm.namedCurve);
        var ecMat = ecMaterialFromBytes(type, ecCurve, material);
        if (ecMat) {
          material = ecMat;
          algorithm = { name: algorithm.name, namedCurve: ecCurve };
        }
      } else if (algorithm && CFRG[algorithm.name] && type !== 'secret' && material) {
        var cfrgMat = cfrgMaterialFromBytes(type, algorithm.name, material);
        if (cfrgMat) {
          material = cfrgMat;
          algorithm = { name: algorithm.name };
        }
      }
      var key = makeCryptoKey(type, extractable, algorithm, usages);
      setKeyMaterial(key, material);
      return key;
    },
    configurable: true
  });

  Object.defineProperty(globalThis, '__cruft_import_pqc_crypto_key', {
    value: function (name, keyType, der, extractable, usages) {
      var alg = normalizeAlg(name);
      if (!isMlDsa(alg.name)) throw new DOMException('Unrecognized algorithm name', 'NotSupportedError');
      var list = mlDsaUsages(alg.name, keyType, usages);
      var mat = keyType === 'public'
        ? { pk: mlDsaParseSpki(alg.name, asBytes(der)) }
        : mlDsaPrivateMaterial(alg.name, mlDsaParsePkcs8(alg.name, der));
      var key = makeCryptoKey(keyType, extractable, { name: alg.name }, canonicalUsages(list));
      setKeyMaterial(key, mat);
      return key;
    },
    configurable: true
  });

  function exportKeySync(format, key, ignoreExtractable) {
      if (!isCryptoKeyBrand(key)) throw new TypeError('exportKey: not a CryptoKey');
      if (!ignoreExtractable && !ks(key).extractable) throw new DOMException('key is not extractable', 'InvalidAccessError');
      var material = KEYMAT.get(key);
      if (CFRG[ks(key).algorithm.name]) return exportCfrgKey(format, key);
      if (isHybridKem(ks(key).algorithm.name)) return exportHybridKey(format, key);
      if (isMlDsa(ks(key).algorithm.name)) return exportMlDsaKey(format, key);
      format = admitRawExportFormat(format, key);
      if (format === 'raw' && isAead(ks(key).algorithm.name)) {
        throw new DOMException('Unable to export ' + ks(key).algorithm.name + ' secret key using raw format', 'NotSupportedError');
      }
      if (format === 'raw' || format === 'raw-secret') {
        return __crypto_buf(material);
      } else if (format === 'jwk') {
        if (RSA_JWK_ALG[ks(key).algorithm.name]) {

          var rsaJwk = { key_ops: ks(key).usages.slice(), ext: ks(key).extractable };

          var rsaHash = hashName(ks(key).algorithm.hash);
          if (String(rsaHash).indexOf('SHA3-') !== 0) rsaJwk.alg = RSA_JWK_ALG[ks(key).algorithm.name](rsaHash);
          rsaJwk.kty = 'RSA'; rsaJwk.n = rsaB64(material.n); rsaJwk.e = rsaB64(material.e);
          if (ks(key).type === 'private') {
            ['d', 'p', 'q', 'dp', 'dq', 'qi'].forEach(function (m) { rsaJwk[m] = rsaB64(material[m]); });
          }
          return rsaJwk;
        }
        if (ks(key).algorithm.name === 'ECDSA' || ks(key).algorithm.name === 'ECDH') {
          var curve = normalizeEcCurve(ks(key).algorithm.namedCurve);
          var cb = ecCurveBytes(curve);
          var point = asBytes(__crypto_buf(ks(key).type === 'private'
            ? __crypto_ec_public_from_private(material, curve) : material));
          if (point.length !== 1 + (2 * cb) || point[0] !== 0x04) throw new TypeError('exportKey: EC public key material is not an uncompressed ' + curve + ' point');

          var ecJwk = { key_ops: ks(key).usages.slice(), ext: ks(key).extractable, kty: 'EC',
            x: bytesToB64url(copyBytes(point, 1, 1 + cb)), y: bytesToB64url(copyBytes(point, 1 + cb, 1 + (2 * cb))), crv: curve };
          if (ks(key).type === 'private') ecJwk.d = bytesToB64url(asBytes(__crypto_buf(material)));
          return ecJwk;
        }
        var ab = __crypto_buf(material);

        var octJwk = {};
        if (ks(key).usages) octJwk.key_ops = ks(key).usages.slice();
        octJwk.ext = ks(key).extractable;
        var octAlg = jwkOctAlg(ks(key).algorithm, asBytes(ab).length * 8);
        if (octAlg) octJwk.alg = octAlg;
        octJwk.kty = 'oct';
        octJwk.k = bytesToB64url(ab);
        return octJwk;
      } else if (format === 'spki') {
        if (ks(key).algorithm.name === 'ECDSA' || ks(key).algorithm.name === 'ECDH') {
          var exportSpkiCurve = normalizeEcCurve(ks(key).algorithm.namedCurve);
          var spkiPfx = ecSpkiPrefix(exportSpkiCurve);
          var pt = asBytes(__crypto_buf(material));
          var outSpki = new Uint8Array(spkiPfx.length + pt.length);
          outSpki.set(spkiPfx, 0);
          outSpki.set(pt, spkiPfx.length);
          return outSpki.buffer;
        }
        if (isRsaAlg(ks(key).algorithm.name)) {
          if (!material || !material.n) throw new TypeError('exportKey: spki requires an RSA public key');
          return __crypto_spki_export_rsa(material.n, material.e);
        }
        throw new TypeError('exportKey: spki is wired for EC P-256 and RSA');
      } else if (format === 'pkcs8') {
        if (ks(key).type !== 'private') throw new TypeError('exportKey: pkcs8 requires a private key');
        if (ks(key).algorithm.name === 'ECDSA' || ks(key).algorithm.name === 'ECDH') {
          var exportPkcs8Curve = normalizeEcCurve(ks(key).algorithm.namedCurve);
          return __crypto_pkcs8_export_ec(material, exportPkcs8Curve);
        }
        if (isRsaAlg(ks(key).algorithm.name)) {
          if (!material || !material.p) throw new TypeError('exportKey: pkcs8 needs RSA CRT params (key was imported without them)');
          return __crypto_pkcs8_export_rsa(material.n, material.e, material.d, material.p, material.q, material.dp, material.dq, material.qi);
        }
        throw new TypeError('exportKey: pkcs8 is wired for EC P-256 and RSA');
      }
      throw new TypeError("exportKey: 'raw', 'jwk', 'spki', 'pkcs8' are the wired formats");
  }

  Object.defineProperty(globalThis, '__cruft_crypto_key_export_der', {
    value: function (key) {
      if (!isCryptoKeyBrand(key)) throw new TypeError('not a CryptoKey');
      var type = ks(key).type;
      var fmt = type === 'secret' ? 'raw-secret' : type === 'public' ? 'spki' : 'pkcs8';
      var out = INTERNAL_KEY_READS++;
      try {
        return { type: type, data: copyBytes(exportKeySync(fmt, key, true)) };
      } finally { INTERNAL_KEY_READS--; }
    },
    configurable: true
  });
  var subtle = {
    digest: function (algorithm, data) {
      try {
        var alg = normalizeAlg(algorithm);
        if (XOF_PARAMS[alg.name]) return Promise.resolve(xofDigest(alg, data));
        if (!digestAlgorithmSupported(alg.name)) throw unsupportedAlgorithm();
        return Promise.resolve(__crypto_digest(alg.name, data));
      } catch (e) { return Promise.reject(e); }
    },

    importKey: function (format, keyData, algorithm, extractable, keyUsages) {
      try {
        var alg = normalizeAlg(algorithm);
        if (!keyAlgorithmSupported(alg.name)) throw unsupportedAlgorithm();

        if (format === 'raw-secret' && !isKmac(alg.name) && !isAead(alg.name) && !isArgon2(alg.name) && !CFRG[alg.name] &&
            alg.name !== 'ECDSA' && alg.name !== 'ECDH' && !isRsaAlg(alg.name)) format = 'raw';
        if (format === 'raw-public' && (alg.name === 'ECDSA' || alg.name === 'ECDH')) format = 'raw';
        if (alg.name === 'HKDF' || alg.name === 'PBKDF2' || isArgon2(alg.name)) {
          return Promise.resolve(importKdfKey(format, keyData, alg, extractable, keyUsages));
        }
        if (CFRG[alg.name]) {
          return Promise.resolve(importCfrgKey(format, keyData, alg, extractable, keyUsages));
        }
        if (isHybridKem(alg.name)) {
          return Promise.resolve(importHybridKey(format, keyData, alg, extractable, keyUsages));
        }
        if (isMlDsa(alg.name)) {
          return Promise.resolve(importMlDsaKey(format, keyData, alg, extractable, keyUsages));
        }
        if (isRsaAlg(alg.name)) rsaAdmitImport(format, keyData, alg, extractable, keyUsages);
        if (/^AES-(GCM|CBC|CTR|OCB|KW)$/.test(alg.name)) {
          var aesAllowed = alg.name === 'AES-KW' ? ['wrapKey', 'unwrapKey'] : ['encrypt', 'decrypt', 'wrapKey', 'unwrapKey'];
          var aesList = keyUsages == null ? [] : Array.prototype.slice.call(keyUsages);
          for (var au = 0; au < aesList.length; au++) {
            if (aesAllowed.indexOf(aesList[au]) < 0) throw new DOMException('Unsupported key usage for ' + alg.name + ' key', 'SyntaxError');
          }
        }
        if (isKmac(alg.name)) {
          if (format !== 'raw-secret' && format !== 'jwk') {
            throw new DOMException('Unable to import ' + alg.name + ' using ' + format + ' format', 'NotSupportedError');
          }
          var kmacUsages = checkKmacUsages(alg.name, keyUsages);
          if (format === 'jwk') octJwkAdmitAlg(alg, keyData);
          var kmacBytes = format === 'jwk' ? new Uint8Array(b64urlToBytes(keyData && keyData.k)) : copyBytes(keyData);
          if (kmacBytes.length * 8 < KMAC_MIN_KEY_BITS) throw new DOMException('Invalid key length', 'NotSupportedError');
          if (alg.length !== undefined && Number(alg.length) !== kmacBytes.length * 8) {
            throw new DOMException('Invalid key length', 'NotSupportedError');
          }
          var kmacKey = makeCryptoKey('secret', extractable, { name: alg.name, length: kmacBytes.length * 8 }, kmacUsages);
          setKeyMaterial(kmacKey, kmacBytes);
          return Promise.resolve(kmacKey);
        }
        if (isAead(alg.name)) {
          if (format !== 'raw-secret' && format !== 'jwk') {
            throw new DOMException('Unable to import ' + alg.name + ' using ' + format + ' format', 'NotSupportedError');
          }
          aeadCheckUsages(alg.name, keyUsages);
          var aeadBytes;
          if (format === 'jwk') {
            aeadBytes = aeadJwkBytes(alg.name, keyData, extractable, keyUsages);
          } else {
            aeadBytes = copyBytes(keyData);
          }
          var okLen = alg.name === 'ChaCha20-Poly1305' ? aeadBytes.length === 32
            : (aeadBytes.length === 16 || aeadBytes.length === 24 || aeadBytes.length === 32);
          if (!okLen) throw new DOMException('Invalid key length', 'DataError');
          if (format === 'jwk' && keyData.alg !== undefined && alg.name === 'AES-OCB' &&
              keyData.alg !== 'A' + (aeadBytes.length * 8) + 'OCB') {
            throw new DOMException('JWK "alg" does not match the requested algorithm', 'DataError');
          }
          var aeadAlg = alg.name === 'ChaCha20-Poly1305' ? { name: alg.name } : { name: alg.name, length: aeadBytes.length * 8 };
          var aeadKey = makeCryptoKey('secret', extractable, aeadAlg, canonicalUsages(keyUsages));
          setKeyMaterial(aeadKey, aeadBytes);
          return Promise.resolve(aeadKey);
        }
        var material;
        var ecJwkCurve;
        if (format === 'raw') {
          material = keyData;
        } else if (format === 'jwk') {
          if (keyData && keyData.kty === 'RSA') {
            if (!isRsaAlg(alg.name)) throw new DOMException('Invalid key type', 'DataError');
            var rsaB = function (m) {
              try { return new Uint8Array(b64urlToBytes(keyData[m])); }
              catch (_) { throw new DOMException('Invalid keyData', 'DataError'); }
            };
            if (typeof keyData.n !== 'string' || typeof keyData.e !== 'string') throw new DOMException('Invalid keyData', 'DataError');
            material = { n: rsaB('n'), e: rsaB('e') };
            var rsaJwkPrivate = keyData.d !== undefined;
            if (rsaJwkPrivate) {
              ['d', 'p', 'q', 'dp', 'dq', 'qi'].forEach(function (m) {
                if (typeof keyData[m] !== 'string') throw new DOMException('Invalid keyData', 'DataError');
                material[m] = rsaB(m);
              });
            }
          } else if (keyData && keyData.kty === 'EC') {
            if (alg.name !== 'ECDSA' && alg.name !== 'ECDH') throw new DOMException('Invalid key type', 'DataError');
            ecJwkCurve = normalizeEcCurve(alg.namedCurve || keyData.crv);
            material = ecJwkPoint(keyData, ecJwkCurve);
            if (keyData.d != null) {

              var ecD = new Uint8Array(b64urlToBytes(keyData.d));
              if (ecD.length !== ecCurveBytes(ecJwkCurve)) throw new DOMException('Invalid keyData', 'DataError');
              material = ecD;
              var ecJwkPrivate = true;
            }
          } else {
            if (!keyData || keyData.kty !== 'oct' || typeof keyData.k !== 'string') {
              throw new DOMException('Invalid keyData', 'DataError');
            }
            octJwkAdmitAlg(alg, keyData);
            material = new Uint8Array(b64urlToBytes(keyData.k));
          }
        } else if (format === 'spki') {
          if (alg.name === 'ECDSA' || alg.name === 'ECDH') {
            var spkiCurve = normalizeEcCurve(alg.namedCurve);
            var sb = asBytes(keyData);
            var spkiPrefix = ecSpkiPrefix(spkiCurve);
            var spkiPointLength = 1 + (2 * ecCurveBytes(spkiCurve));
            if (sb.length !== spkiPrefix.length + spkiPointLength ||
                !spkiPrefix.every(function (b, i) { return sb[i] === b; }) ||
                sb[spkiPrefix.length] !== 0x04) {
              throw new TypeError('importKey: unsupported ' + spkiCurve + ' SubjectPublicKeyInfo');
            }
            material = sb.slice(spkiPrefix.length);
          } else if (isRsaAlg(alg.name)) {
            var sinfo = __crypto_spki_import(keyData);
            if (sinfo.kind !== 'rsa') throw new DOMException('Invalid key type', 'DataError');
            material = { n: sinfo.n, e: sinfo.e };
          } else {
            throw new TypeError("importKey: spki is wired for EC P-256 and RSA (" + alg.name + ")");
          }
        } else if (format === 'pkcs8') {
          var pinfo = __crypto_pkcs8_import(keyData);
          if (pinfo.kind === 'rsa') {
            if (!isRsaAlg(alg.name)) throw new DOMException('Invalid key type', 'DataError');
            material = { n: pinfo.n, e: pinfo.e, d: pinfo.d, p: pinfo.p, q: pinfo.q, dp: pinfo.dp, dq: pinfo.dq, qi: pinfo.qi };
          } else {
            if (alg.name !== 'ECDSA' && alg.name !== 'ECDH') throw new DOMException('Invalid key type', 'DataError');
            var pkcs8Curve = normalizeEcCurve(alg.namedCurve);
            var pkcs8Scalar = asBytes(pinfo.scalar);
            if (pkcs8Scalar.length !== ecCurveBytes(pkcs8Curve)) {
              throw new TypeError('importKey: invalid ' + pkcs8Curve + ' EC private scalar width');
            }
            material = pkcs8Scalar;
          }
        } else {
          throw new DOMException('Unable to import ' + alg.name + ' using ' + format + ' format', 'NotSupportedError');
        }
        var keyAlg = { name: alg.name };
        if (alg.name === 'AES-GCM' || alg.name === 'AES-CBC' || alg.name === 'AES-CTR' || alg.name === 'AES-KW') {

          var aesBits = asBytes(__crypto_buf(material)).length * 8;
          if (aesBits !== 128 && aesBits !== 192 && aesBits !== 256) throw new DOMException('Invalid key length', 'DataError');
          defineOwn(keyAlg, 'length', aesBits);
        }
        if (alg.name === 'HMAC') {

          var hmacData = copyBytes(material);
          var hmacBits = hmacData.length * 8;
          var hmacList = Array.prototype.slice.call(keyUsages || []);
          for (var hu2 = 0; hu2 < hmacList.length; hu2++) {
            if (hmacList[hu2] !== 'sign' && hmacList[hu2] !== 'verify') {
              throw new DOMException('Unsupported key usage for HMAC key', 'SyntaxError');
            }
          }
          if (hmacData.length === 0) throw new DOMException('Zero-length key is not supported', 'DataError');
          if (alg.length !== undefined && Number(alg.length) === 0) {
            throw new DOMException('HmacImportParams.length cannot be 0', 'DataError');
          }
          if (alg.length !== undefined) {
            var want = Number(alg.length);
            if (!(want > hmacBits - 8 && want <= hmacBits)) throw new DOMException('Invalid key length', 'DataError');
            if (want % 8) hmacData[hmacData.length - 1] &= (0xff << (8 - (want % 8))) & 0xff;
            hmacBits = want;
          }
          material = hmacData;
          keyAlg = { name: 'HMAC', length: hmacBits, hash: hashAlg(alg) };
        }
        var type = 'secret';
        if (format === 'raw' && (alg.name === 'ECDSA' || alg.name === 'ECDH')) {
          type = 'public';
          defineOwn(keyAlg, 'namedCurve', normalizeEcCurve(alg.namedCurve));
        } else if (format === 'jwk' && isRsaAlg(alg.name)) {
          type = rsaJwkPrivate ? 'private' : 'public';
          defineOwn(keyAlg, 'hash', hashAlg(alg));
        } else if (format === 'jwk' && (alg.name === 'ECDSA' || alg.name === 'ECDH')) {
          type = ecJwkPrivate ? 'private' : 'public';
          defineOwn(keyAlg, 'namedCurve', ecJwkCurve);
        } else if (format === 'spki') {
          type = 'public';
          if (alg.name === 'ECDSA' || alg.name === 'ECDH') defineOwn(keyAlg, 'namedCurve', spkiCurve || 'P-256');
          else defineOwn(keyAlg, 'hash', hashAlg(alg));
        } else if (format === 'pkcs8') {
          type = 'private';
          if (alg.name === 'ECDSA' || alg.name === 'ECDH') defineOwn(keyAlg, 'namedCurve', pkcs8Curve || 'P-256');
          else defineOwn(keyAlg, 'hash', hashAlg(alg));
        }
        if (isRsaAlg(alg.name) && material && material.n) keyAlg = rsaKeyAlgorithm(alg.name, material, hashAlg(alg));
        var key = makeCryptoKey(type, extractable, keyAlg, keyUsages);
        setKeyMaterial(key, material);
        return Promise.resolve(key);
      } catch (e) { return Promise.reject(e); }
    },

    getPublicKey: function (key, keyUsages) {
      try {
        if (!isCryptoKeyBrand(key)) {
          throw new TypeError("Failed to execute 'getPublicKey' on 'SubtleCrypto': 1st argument is not of type CryptoKey.");
        }
        if (ks(key).type === 'public') {
          throw new DOMException('key must be a private key', 'InvalidAccessError');
        }
        if (ks(key).type !== 'private') {
          throw new DOMException('key must be a private key', 'NotSupportedError');
        }
        var alg = ks(key).algorithm || {};
        var name = alg.name;
        var allowed;
        if (name === 'ECDH' || MONTGOMERY[name]) allowed = [];
        else if (name === 'ECDSA' || EDWARDS[name] || name === 'RSA-PSS' || name === 'RSASSA-PKCS1-v1_5') allowed = ['verify'];
        else if (name === 'RSA-OAEP') allowed = ['encrypt', 'wrapKey'];
        else if (isMlKem(name)) allowed = ['encapsulateKey', 'encapsulateBits'];
        else if (isMlDsa(name)) allowed = ['verify'];
        else throw new DOMException('key must be a private key', 'NotSupportedError');
        var usages = keyUsages == null ? [] : Array.prototype.slice.call(keyUsages);
        for (var i = 0; i < usages.length; i++) {
          if (allowed.indexOf(usages[i]) < 0) {
            throw new DOMException('Unsupported key usage for ' + name + ' key', 'SyntaxError');
          }
        }
        var material = KEYMAT.get(key);
        var publicMaterial;
        if (name === 'ECDH' || name === 'ECDSA') {
          publicMaterial = __crypto_ec_public_from_private(material, alg.namedCurve);
        } else if (EDWARDS[name]) {
          publicMaterial = EDWARDS[name].pub(material);
        } else if (MONTGOMERY[name]) {
          publicMaterial = MONTGOMERY[name].base(material);
        } else if (name === 'RSA-OAEP' || name === 'RSA-PSS' || name === 'RSASSA-PKCS1-v1_5') {
          if (!material || !material.n || !material.e) throw new TypeError('getPublicKey: private RSA material is incomplete');
          publicMaterial = { n: material.n, e: material.e };
        } else if (isMlKem(name) || isMlDsa(name)) {

          publicMaterial = { pk: copyBytes(material.pk) };
        }
        var publicAlgorithm = {};
        Object.keys(alg).forEach(function (property) { publicAlgorithm[property] = alg[property]; });
        var publicKey = makeCryptoKey('public', true, publicAlgorithm, canonicalUsages(usages));
        setKeyMaterial(publicKey, publicMaterial);
        return Promise.resolve(publicKey);
      } catch (e) { return Promise.reject(e); }
    },

    exportKey: function (format, key) {
      try { return Promise.resolve(exportKeySync(format, key, false)); }
      catch (e) { return Promise.reject(e); }
    },

    sign: function (algorithm, key, data) {
      try {
        var alg = normalizeAlg(algorithm);
        admitSignatureKey(alg, key, 'sign');
        var material = KEYMAT.get(key);
        if (isKmac(alg.name)) return Promise.resolve(kmacOutput(alg, material, data));
        if (alg.name === 'HMAC') {
          if (ks(key).algorithm.name !== 'HMAC') throw new TypeError('Key algorithm mismatch');
          if (ks(key).usages.indexOf('sign') < 0) throw new TypeError('Unable to use this key to sign');
          var hash = hashName(ks(key).algorithm.hash) || hashOf(alg);
          return Promise.resolve(__crypto_hmac(hash, material, data));
        }
        if (alg.name === 'ECDSA') {
          if (ks(key).algorithm.name !== 'ECDSA') throw new DOMException('Key algorithm mismatch', 'InvalidAccessError');
          if (ks(key).type !== 'private' || ks(key).usages.indexOf('sign') < 0) throw new DOMException('Unable to use this key to sign', 'InvalidAccessError');
          return Promise.resolve(__crypto_ecdsa_sign(hashOf(alg), material, data, ks(key).algorithm.namedCurve));
        }
        if (alg.name === 'RSASSA-PKCS1-v1_5' || alg.name === 'RSA-PSS') {
          var rs = alg.name === 'RSA-PSS' ? 'pss' : 'pkcs1';
          var rh = hashName(ks(key).algorithm && ks(key).algorithm.hash) || hashOf(alg);
          if (rs === 'pss') {

            try { return Promise.resolve(__crypto_rsa_sign(rh, rs, material.n, material.d, data, Number(alg.saltLength))); }
            catch (_) { throw new DOMException('The operation failed for an operation-specific reason', 'OperationError'); }
          }
          return Promise.resolve(__crypto_rsa_sign(rh, rs, material.n, material.d, data));
        }
        if (EDWARDS[alg.name]) {
          return Promise.resolve(EDWARDS[alg.name].sign(material, data, edContext(alg)));
        }
        if (isMlDsa(alg.name)) {
          return Promise.resolve(material.seed
            ? __crypto_mldsa_sign(alg.name, material.seed, copyBytes(data), mlDsaContext(alg))
            : __crypto_mldsa_sign_expanded(alg.name, material.sk, copyBytes(data), mlDsaContext(alg)));
        }
        throw new TypeError('sign: only HMAC, ECDSA, RSA and Ed25519 are wired (' + alg.name + ')');
      } catch (e) { return Promise.reject(e); }
    },

    verify: function (algorithm, key, signature, data) {
      try {
        var alg = normalizeAlg(algorithm);
        admitSignatureKey(alg, key, 'verify');
        var material = KEYMAT.get(key);
        if (isKmac(alg.name)) {
          var expect = asBytes(kmacOutput(alg, material, data)), got = asBytes(signature);
          var diff = expect.length ^ got.length;
          for (var vi = 0; vi < expect.length; vi++) diff |= expect[vi] ^ (got[vi] | 0);
          return Promise.resolve(diff === 0);
        }
        if (alg.name === 'HMAC') {
          if (ks(key).algorithm.name !== 'HMAC') throw new TypeError('Key algorithm mismatch');
          if (ks(key).usages.indexOf('verify') < 0) throw new TypeError('Unable to use this key to verify');
          var hash = hashName(ks(key).algorithm.hash) || hashOf(alg);
          return Promise.resolve(__crypto_hmac_verify(hash, material, data, signature));
        }
        if (alg.name === 'ECDSA') {
          return Promise.resolve(__crypto_ecdsa_verify(hashOf(alg), material, signature, data, ks(key).algorithm.namedCurve));
        }
        if (alg.name === 'RSASSA-PKCS1-v1_5' || alg.name === 'RSA-PSS') {
          var rs2 = alg.name === 'RSA-PSS' ? 'pss' : 'pkcs1';
          var rh2 = hashName(ks(key).algorithm && ks(key).algorithm.hash) || hashOf(alg);
          if (rs2 === 'pss') {
            var pssSalt = Number(alg.saltLength);
            try { return Promise.resolve(__crypto_rsa_verify(rh2, rs2, material.n, material.e, data, signature, pssSalt)); }
            catch (_) { return Promise.resolve(false); }
          }
          return Promise.resolve(__crypto_rsa_verify(rh2, rs2, material.n, material.e, data, signature));
        }
        if (EDWARDS[alg.name]) {
          return Promise.resolve(EDWARDS[alg.name].verify(material, data, signature, edContext(alg)));
        }
        if (isMlDsa(alg.name)) {
          return Promise.resolve(__crypto_mldsa_verify(alg.name, material.pk, copyBytes(data), mlDsaContext(alg), copyBytes(signature)));
        }
        throw new TypeError('verify: only HMAC, ECDSA, RSA and Ed25519 are wired (' + alg.name + ')');
      } catch (e) { return Promise.reject(e); }
    },

    encrypt: function (algorithm, key, data) {
      try {
        var alg = normalizeAlg(algorithm);
        admitCipherKey(alg, key, 'encrypt');
        var material = KEYMAT.get(key);
        if (isAead(alg.name)) return Promise.resolve(aeadEncrypt(alg, material, data));
        if (alg.name === 'AES-GCM') {
          if (!alg.iv) throw new TypeError('AES-GCM: iv is required');
          var aad = alg.additionalData || [];

          try {
            var gcmTag = gcmTagBytes(alg);
            var sealed = asBytes(__crypto_aes_gcm_encrypt(material, alg.iv, aad, data));

            return Promise.resolve(copyBytes(sealed, 0, sealed.length - 16 + gcmTag).buffer);
          } catch (e) {
            throw new DOMException(e && e.message || 'AES-GCM operation failed', 'OperationError');
          }
        }
        if (alg.name === 'AES-CBC') {
          if (!alg.iv) throw new TypeError('AES-CBC: iv is required');
          if (asBytes(alg.iv).length !== 16) throw new DOMException('algorithm.iv must contain exactly 16 bytes', 'OperationError');
          return Promise.resolve(__crypto_aes_cbc_encrypt(material, alg.iv, data));
        }
        if (alg.name === 'AES-CTR') {
          if (!alg.counter) throw new TypeError('AES-CTR: counter is required');
          return Promise.resolve(__crypto_aes_ctr(material, alg.counter, ctrLength(alg), data));
        }
        if (alg.name === 'RSA-OAEP') {

          try {
            return Promise.resolve(__crypto_rsa_oaep_encrypt(hashName(ks(key).algorithm.hash) || 'SHA-256', material.n, material.e, alg.label || [], data));
          } catch (_) {
            throw new DOMException('The operation failed for an operation-specific reason', 'OperationError');
          }
        }
        throw new TypeError('encrypt: only AES-GCM/CBC/CTR and RSA-OAEP are wired (' + alg.name + ')');
      } catch (e) { return Promise.reject(e); }
    },

    decrypt: function (algorithm, key, data) {
      try {
        var alg = normalizeAlg(algorithm);
        admitCipherKey(alg, key, 'decrypt');
        var material = KEYMAT.get(key);
        if (isAead(alg.name)) return Promise.resolve(aeadDecrypt(alg, material, data));
        if (alg.name === 'AES-GCM') {
          if (!alg.iv) throw new TypeError('AES-GCM: iv is required');
          var aad = alg.additionalData || [];

          var gcmDecTag = gcmTagBytes(alg);
          try {
            return Promise.resolve(__crypto_aes_gcm_decrypt(material, alg.iv, aad, data, gcmDecTag));
          } catch (e) {
            throw new DOMException('The operation failed for an operation-specific reason', 'OperationError');
          }
        }
        if (alg.name === 'AES-CBC') {
          if (!alg.iv) throw new TypeError('AES-CBC: iv is required');
          if (asBytes(alg.iv).length !== 16) throw new DOMException('algorithm.iv must contain exactly 16 bytes', 'OperationError');

          try { return Promise.resolve(__crypto_aes_cbc_decrypt(material, alg.iv, data)); }
          catch (_) { throw new DOMException('The operation failed for an operation-specific reason', 'OperationError'); }
        }
        if (alg.name === 'AES-CTR') {
          if (!alg.counter) throw new TypeError('AES-CTR: counter is required');
          return Promise.resolve(__crypto_aes_ctr(material, alg.counter, ctrLength(alg), data));
        }
        if (alg.name === 'RSA-OAEP') {
          return Promise.resolve(__crypto_rsa_oaep_decrypt(hashName(ks(key).algorithm.hash) || 'SHA-256', material.n, material.d, alg.label || [], data));
        }
        throw new TypeError('decrypt: only AES-GCM/CBC/CTR and RSA-OAEP are wired (' + alg.name + ')');
      } catch (e) { return Promise.reject(e); }
    },

    generateKey: function (algorithm, extractable, keyUsages) {
      try {
        var alg = normalizeAlg(algorithm);

        if (!keyAlgorithmSupported(alg.name) || alg.name === 'HKDF' || alg.name === 'PBKDF2' || isArgon2(alg.name)) throw unsupportedAlgorithm();
        if (isHybridKem(alg.name)) {
          var hu = Array.prototype.slice.call(keyUsages || []);
          var hPriv = ['decapsulateKey', 'decapsulateBits'], hPub = ['encapsulateKey', 'encapsulateBits'];
          for (var hi = 0; hi < hu.length; hi++) {
            if (hPriv.indexOf(hu[hi]) < 0 && hPub.indexOf(hu[hi]) < 0) throw new DOMException('Unsupported key usage for ' + alg.name + ' key', 'SyntaxError');
          }
          var hmat = hybridKeyPair(alg.name, new Uint8Array(__crypto_random(32)));
          var hpriv = makeCryptoKey('private', extractable, { name: alg.name }, canonicalUsages(hu.filter(function (u) { return hPriv.indexOf(u) >= 0; })));
          var hpub = makeCryptoKey('public', true, { name: alg.name }, canonicalUsages(hu.filter(function (u) { return hPub.indexOf(u) >= 0; })));
          if (ks(hpriv).usages.length === 0) throw new DOMException('Usages cannot be empty when creating a key.', 'SyntaxError');
          setKeyMaterial(hpriv, hmat);
          setKeyMaterial(hpub, { pk: hmat.pk });
          return Promise.resolve({ publicKey: hpub, privateKey: hpriv });
        }
        if (isMlDsa(alg.name)) {
          var gu = Array.prototype.slice.call(keyUsages || []);
          var gkem = MLDSA[alg.name].kem;
          var privU = gkem ? ['decapsulateKey', 'decapsulateBits'] : ['sign'];
          var pubU = gkem ? ['encapsulateKey', 'encapsulateBits'] : ['verify'];
          for (var gi = 0; gi < gu.length; gi++) {
            if (privU.indexOf(gu[gi]) < 0 && pubU.indexOf(gu[gi]) < 0) throw new DOMException('Unsupported key usage for an ' + alg.name + ' key', 'SyntaxError');
          }
          var gmat = mlDsaKeyPair(alg.name, new Uint8Array(__crypto_random(MLDSA[alg.name].seed)));
          var gpriv = makeCryptoKey('private', extractable, { name: alg.name }, canonicalUsages(gu.filter(function (u) { return privU.indexOf(u) >= 0; })));
          var gpub = makeCryptoKey('public', true, { name: alg.name }, canonicalUsages(gu.filter(function (u) { return pubU.indexOf(u) >= 0; })));
          if (ks(gpriv).usages.length === 0) throw new DOMException('Usages cannot be empty when creating a key.', 'SyntaxError');
          setKeyMaterial(gpriv, gmat);
          setKeyMaterial(gpub, { pk: gmat.pk });
          return Promise.resolve({ publicKey: gpub, privateKey: gpriv });
        }
        if (alg.name === 'HMAC') {
          var hash = hashOf(alg);

          if (alg.length === undefined && hash.indexOf('SHA3-') === 0) {
            throw new DOMException('Explicit algorithm length member is required', 'NotSupportedError');
          }
          if (alg.length !== undefined && Number(alg.length) === 0) {
            throw new DOMException('HmacKeyGenParams.length cannot be 0', 'OperationError');
          }
          var bits = alg.length !== undefined ? Number(alg.length) : ({ 'SHA-1': 512, 'SHA-256': 512, 'SHA-384': 1024, 'SHA-512': 1024 }[hash] || 512);
          var mat = new Uint8Array(__crypto_random((bits + 7) >> 3));

          if (bits % 8) mat[mat.length - 1] &= (0xff << (8 - (bits % 8))) & 0xff;
          var k = makeCryptoKey('secret', extractable, { name: 'HMAC', length: bits, hash: { name: hash } }, keyUsages);
          setKeyMaterial(k, mat);
          return Promise.resolve(k);
        }
        if (isKmac(alg.name)) {
          var kbits = alg.length === undefined ? (alg.name === 'KMAC128' ? 128 : 256) : Number(alg.length);
          if (kbits < KMAC_MIN_KEY_BITS || kbits % 8 !== 0) throw new DOMException('Invalid key length', 'NotSupportedError');
          var kk = makeCryptoKey('secret', extractable, { name: alg.name, length: kbits }, checkKmacUsages(alg.name, keyUsages));
          setKeyMaterial(kk, __crypto_random((kbits + 7) >> 3));
          return Promise.resolve(kk);
        }
        if (alg.name === 'ChaCha20-Poly1305') {
          aeadCheckUsages(alg.name, keyUsages);
          var cck = makeCryptoKey('secret', extractable, { name: 'ChaCha20-Poly1305' }, keyUsages);
          setKeyMaterial(cck, __crypto_random(32));
          return Promise.resolve(cck);
        }
        if (alg.name === 'AES-OCB' && alg.length === undefined) {
          throw nodeTypeError('ERR_MISSING_OPTION', "Failed to normalize algorithm: passed algorithm cannot be converted to 'AesKeyGenParams' because 'length' is required in 'AesKeyGenParams'.");
        }
        if (alg.name === 'AES-GCM' || alg.name === 'AES-CBC' || alg.name === 'AES-CTR' || alg.name === 'AES-KW' || alg.name === 'AES-OCB') {
          var len = alg.length || 256;
          if (len !== 128 && len !== 192 && len !== 256) throw new TypeError(alg.name + ': length must be 128/192/256');
          var matAes = __crypto_random(len >> 3);
          var kAes = makeCryptoKey('secret', extractable, { name: alg.name, length: len }, keyUsages);
          setKeyMaterial(kAes, matAes);
          return Promise.resolve(kAes);
        }
        if (alg.name === 'ECDSA' || alg.name === 'ECDH') {
          var curve = normalizeEcCurve(alg.namedCurve);
          var kp = __crypto_ec_generate(curve);
          var u = keyUsages || [];
          var privU = alg.name === 'ECDSA' ? ['sign'] : ['deriveBits', 'deriveKey'];
          var priv = makeCryptoKey('private', extractable, { name: alg.name, namedCurve: curve },
            u.filter(function (x) { return privU.indexOf(x) >= 0; }));
          var pub = makeCryptoKey('public', true, { name: alg.name, namedCurve: curve },
            u.filter(function (x) { return x === 'verify'; }));
          setKeyMaterial(priv, kp[0]);
          setKeyMaterial(pub, kp[1]);
          return Promise.resolve({ privateKey: priv, publicKey: pub });
        }
        if (alg.name === 'RSASSA-PKCS1-v1_5' || alg.name === 'RSA-PSS' || alg.name === 'RSA-OAEP') {
          var bits = alg.modulusLength || 2048;
          var pe = alg.publicExponent || new Uint8Array([1, 0, 1]);
          var rkp = __crypto_rsa_generate(bits, pe);
          var ru = keyUsages || [];
          var rAlg = { name: alg.name, modulusLength: bits, publicExponent: pe, hash: hashAlg(alg) };
          var rPrivU = alg.name === 'RSA-OAEP' ? ['decrypt', 'unwrapKey'] : ['sign'];
          var rPubU = alg.name === 'RSA-OAEP' ? ['encrypt', 'wrapKey'] : ['verify'];
          var rPriv = makeCryptoKey('private', extractable, rAlg, ru.filter(function (x) { return rPrivU.indexOf(x) >= 0; }));
          var rPub = makeCryptoKey('public', true, rAlg, ru.filter(function (x) { return rPubU.indexOf(x) >= 0; }));
          setKeyMaterial(rPriv, { n: rkp.n, e: rkp.e, d: rkp.d, p: rkp.p, q: rkp.q, dp: rkp.dp, dq: rkp.dq, qi: rkp.qi });
          setKeyMaterial(rPub, { n: rkp.n, e: rkp.e });
          return Promise.resolve({ privateKey: rPriv, publicKey: rPub });
        }
        if (MONTGOMERY[alg.name]) {
          var mont = MONTGOMERY[alg.name];
          var xsk = __crypto_random(mont.len);
          var xpk = mont.base(xsk);
          var xu = keyUsages || [];
          var xPriv = makeCryptoKey('private', extractable, { name: alg.name },
            xu.filter(function (x) { return x === 'deriveBits' || x === 'deriveKey'; }));
          var xPub = makeCryptoKey('public', true, { name: alg.name }, []);
          setKeyMaterial(xPriv, xsk);
          setKeyMaterial(xPub, xpk);
          return Promise.resolve({ privateKey: xPriv, publicKey: xPub });
        }
        if (EDWARDS[alg.name]) {
          var edw = EDWARDS[alg.name];
          var edseed = __crypto_random(edw.seed);
          var edpk = edw.pub(edseed);
          var edu = keyUsages || [];
          var edPriv = makeCryptoKey('private', extractable, { name: alg.name },
            edu.filter(function (x) { return x === 'sign'; }));
          var edPub = makeCryptoKey('public', true, { name: alg.name },
            edu.filter(function (x) { return x === 'verify'; }));
          setKeyMaterial(edPriv, edseed);
          setKeyMaterial(edPub, edpk);
          return Promise.resolve({ privateKey: edPriv, publicKey: edPub });
        }
        throw new TypeError('generateKey: only HMAC, AES, ECDSA, ECDH, X25519, Ed25519 and RSA are wired (' + alg.name + ')');
      } catch (e) { return Promise.reject(e); }
    },

    deriveBits: function (algorithm, baseKey, length, viaDeriveKey) {
      try {

        var usage = viaDeriveKey === DERIVE_KEY_TOKEN ? 'deriveKey' : 'deriveBits';
        var alg = normalizeAlg(algorithm);
        if (!isCryptoKeyBrand(baseKey)) throw new TypeError('deriveBits: baseKey is not a CryptoKey');
        var material = KEYMAT.get(baseKey);
        if (alg.name === 'HKDF') {

          ['hash', 'info', 'salt'].forEach(function (m) {
            if (algorithm == null || typeof algorithm !== 'object' || algorithm[m] === undefined) {
              throw nodeTypeError('ERR_MISSING_OPTION', "Failed to normalize algorithm: passed algorithm cannot be converted to 'HkdfParams' because '" + m + "' is required in 'HkdfParams'.");
            }
          });
          if (ks(baseKey).algorithm.name !== 'HKDF') throw new DOMException('Key algorithm mismatch', 'InvalidAccessError');
          if (ks(baseKey).usages.indexOf(usage) < 0) {
            throw new DOMException('baseKey does not have ' + usage + ' usage', 'InvalidAccessError');
          }

          if (asBytes(alg.info).length > 1024) {
            throw new DOMException('algorithm.info must be at most 1024 bytes', 'OperationError');
          }
          var hash = hashOf(alg);
          if (['SHA-1', 'SHA-256', 'SHA-384', 'SHA-512', 'SHA3-256', 'SHA3-384', 'SHA3-512'].indexOf(hash) < 0) {
            throw new DOMException('Unrecognized algorithm name', 'NotSupportedError');
          }
          if (length == null) throw new DOMException('length cannot be null', 'OperationError');
          if (typeof length !== 'number' || !isFinite(length) || Math.floor(length) !== length || length < 0 || length % 8 !== 0) {
            throw new DOMException('length must be a multiple of 8', 'OperationError');
          }
          var hkdfHashLen = { 'SHA-1': 20, 'SHA-256': 32, 'SHA-384': 48, 'SHA-512': 64, 'SHA3-256': 32, 'SHA3-384': 48, 'SHA3-512': 64 }[hash];
          if (length / 8 > 255 * hkdfHashLen) {
            throw new DOMException('length exceeds the maximum derived bit length', 'OperationError');
          }
          return Promise.resolve(__crypto_hkdf(hash, material, alg.salt, alg.info, length / 8));
        }
        if (isArgon2(alg.name)) {
          if (ks(baseKey).algorithm.name !== alg.name) throw new DOMException('Key algorithm mismatch', 'InvalidAccessError');
          if (ks(baseKey).usages.indexOf(usage) < 0) {
            throw new DOMException('baseKey does not have ' + usage + ' usage', 'InvalidAccessError');
          }
          return Promise.resolve(argon2DeriveBits(alg, material, length));
        }
        var byteLen = (Number(length) + 7) >> 3;
        if (alg.name === 'PBKDF2') {

          var rawIters = Number(alg.iterations);
          if (!isFinite(rawIters)) {
            throw new TypeError('Failed to normalize algorithm: iterations in passed algorithm is not a finite number.');
          }
          if (rawIters < 0 || rawIters > 4294967295) {
            throw new TypeError('Failed to normalize algorithm: iterations in passed algorithm is outside the expected range of 0 to 4294967295.');
          }
          var iters = Math.floor(rawIters);
          if (iters === 0) throw new DOMException('iterations cannot be zero', 'OperationError');
          if (iters > 2147483647) throw new DOMException('iterations exceeds the implementation limit', 'OperationError');
          return Promise.resolve(__crypto_pbkdf2(hashOf(alg), material, alg.salt || [], iters, byteLen));
        }
        if (alg.name === 'ECDH') {
          var publicKey = admitEcdh(baseKey, alg, usage);
          var curve = normalizeEcCurve(ks(baseKey).algorithm.namedCurve);
          if (ks(publicKey).algorithm.namedCurve !== curve) throw new TypeError('Named curve mismatch');
          var secret = __crypto_ecdh(material, KEYMAT.get(publicKey), curve);
          var cb = ecCurveBytes(curve);
          if (length == null) return Promise.resolve(secret);
          if (length > cb * 8) throw new DOMException('derived bit length is too small', 'OperationError');
          return Promise.resolve(truncateBits(secret, length));
          return Promise.resolve(byteLen < cb ? secret.slice(0, byteLen) : secret);
        }
        if (MONTGOMERY[alg.name]) {
          var mdh = MONTGOMERY[alg.name];
          admitMontgomery(alg, baseKey, usage);
          var xsec = mdh.dh(material, KEYMAT.get(alg.public));
          if (length != null && length > mdh.len * 8) throw new DOMException('derived bit length is too small', 'OperationError');
          if (length != null) return Promise.resolve(truncateBits(xsec, length));

          if (length == null) return Promise.resolve(xsec);
          return Promise.resolve(byteLen < mdh.len ? xsec.slice(0, byteLen) : xsec);
        }
        throw new TypeError('deriveBits: only HKDF, PBKDF2, ECDH and X25519 are wired (' + alg.name + ')');
      } catch (e) { return Promise.reject(e); }
    },

    deriveKey: function (algorithm, baseKey, derivedKeyType, extractable, keyUsages) {
      try {
        var deriveAlg = normalizeAlg(algorithm);
        if (deriveAlg.name === 'HKDF') {
          if (!isCryptoKeyBrand(baseKey) || ks(baseKey).algorithm.name !== 'HKDF') throw new DOMException('Key algorithm mismatch', 'InvalidAccessError');
        }

        if (deriveAlg.name !== 'ECDH' && isCryptoKeyBrand(baseKey) && ks(baseKey).usages.indexOf('deriveKey') < 0) {
          throw new DOMException('baseKey does not have deriveKey usage', 'InvalidAccessError');
        }
        if (deriveAlg.name === 'ECDH') admitEcdh(baseKey, deriveAlg, 'deriveKey');
        var dkt = normalizeAlg(derivedKeyType);
        var bits = dkt.length;

        if (dkt.name === 'HKDF' || dkt.name === 'PBKDF2' || isArgon2(dkt.name)) {
          bits = null;
        } else if (!bits) {
          bits = dkt.name === 'HMAC'
            ? ({ 'SHA-1': 512, 'SHA-256': 512, 'SHA-384': 1024, 'SHA-512': 1024 }[hashOf(dkt)] || 512)
            : dkt.name === 'KMAC128' ? 128 : 256;
        }
        return subtle.deriveBits(algorithm, baseKey, bits, DERIVE_KEY_TOKEN).then(function (ab) {

          return subtle.importKey('raw-secret', ab, derivedKeyType, extractable, keyUsages);
        });
      } catch (e) { return Promise.reject(e); }
    },

    wrapKey: function (format, key, wrappingKey, wrapAlgorithm) {
      try {
        var alg = normalizeAlg(wrapAlgorithm);
        admitWrappingKey(alg, wrappingKey, 'wrapKey');
        return subtle.exportKey(format, key).then(function (exported) {

          var json = format === 'jwk' ? JSON.stringify(exported) : null;

          if (json !== null && alg.name === 'AES-KW') while (json.length % 8 !== 0) json += ' ';
          var raw = json !== null ? new TextEncoder().encode(json) : copyBytes(exported);
          if (alg.name === 'AES-KW') return __crypto_aes_kw_wrap(KEYMAT.get(wrappingKey), raw);
          return wrapCipher(function () { return subtle.encrypt(alg, wrappingKey, raw); });
        });
      } catch (e) { return Promise.reject(e); }
    },

    encapsulateBits: function (algorithm, encapsulationKey) {
      try {
        var alg = normalizeAlg(algorithm);
        admitKemKey(alg, encapsulationKey, 'encapsulateBits', 'public');
        var r = kemEncapsulate(alg.name, encapsulationKey);
        return Promise.resolve({ sharedKey: r.sharedKey, ciphertext: r.ciphertext });
      } catch (e) { return Promise.reject(e); }
    },
    decapsulateBits: function (algorithm, decapsulationKey, ciphertext) {
      try {
        var alg = normalizeAlg(algorithm);
        admitKemKey(alg, decapsulationKey, 'decapsulateBits', 'private');
        return Promise.resolve(kemDecapsulate(alg.name, decapsulationKey, ciphertext));
      } catch (e) { return Promise.reject(e); }
    },
    encapsulateKey: function (algorithm, encapsulationKey, sharedKeyAlgorithm, extractable, keyUsages) {
      try {
        var alg = normalizeAlg(algorithm);
        admitKemKey(alg, encapsulationKey, 'encapsulateKey', 'public');
        var r = kemEncapsulate(alg.name, encapsulationKey);
        return subtle.importKey('raw-secret', r.sharedKey, sharedKeyAlgorithm, extractable, keyUsages).then(function (k) {
          return { ciphertext: r.ciphertext, sharedKey: k };
        });
      } catch (e) { return Promise.reject(e); }
    },
    decapsulateKey: function (algorithm, decapsulationKey, ciphertext, sharedKeyAlgorithm, extractable, keyUsages) {
      try {
        var alg = normalizeAlg(algorithm);
        admitKemKey(alg, decapsulationKey, 'decapsulateKey', 'private');
        var ss = kemDecapsulate(alg.name, decapsulationKey, ciphertext);
        return subtle.importKey('raw-secret', ss, sharedKeyAlgorithm, extractable, keyUsages);
      } catch (e) { return Promise.reject(e); }
    },

    unwrapKey: function (format, wrappedKey, unwrappingKey, unwrapAlgorithm, unwrappedKeyAlgorithm, extractable, keyUsages) {
      try {
        var alg = normalizeAlg(unwrapAlgorithm);
        admitWrappingKey(alg, unwrappingKey, 'unwrapKey');
        var opened;
        if (alg.name === 'AES-KW') {
          try { opened = Promise.resolve(__crypto_aes_kw_unwrap(KEYMAT.get(unwrappingKey), wrappedKey)); }
          catch (_) { throw new DOMException('The operation failed for an operation-specific reason', 'OperationError'); }
        } else {
          opened = wrapCipher(function () { return subtle.decrypt(alg, unwrappingKey, wrappedKey); });
        }
        return opened.then(function (raw) {
          var keyData = raw;
          if (format === 'jwk') {
            try { keyData = JSON.parse(new TextDecoder().decode(asBytes(raw))); }
            catch (_) { throw new DOMException('Invalid keyData', 'DataError'); }
          }
          return subtle.importKey(format, keyData, unwrappedKeyAlgorithm, extractable, keyUsages);
        });
      } catch (e) { return Promise.reject(e); }
    }
  };

  function illegalConstructor() {
    var err = new TypeError('Illegal constructor');
    err.code = 'ERR_ILLEGAL_CONSTRUCTOR';
    return err;
  }
  function invalidThis(type) {
    var err = new TypeError('Value of "this" must be of type ' + type);
    err.code = 'ERR_INVALID_THIS';
    return err;
  }

  Object.keys(subtle).forEach(function (name) {
    var impl = subtle[name];
    if (typeof impl !== 'function') return;
    subtle[name] = function () {
      INTERNAL_KEY_READS++;
      try { return impl.apply(this, arguments); } finally { INTERNAL_KEY_READS--; }
    };
  });
  var CONSTRUCTING_IFACE = false;
  function SubtleCrypto() { if (!CONSTRUCTING_IFACE) throw illegalConstructor(); }

  var SUBTLE_ARG_SPEC = {
    encrypt: ['alg', 'key', 'buffer'], decrypt: ['alg', 'key', 'buffer'],
    sign: ['alg', 'key', 'buffer'], verify: ['alg', 'key', 'buffer', 'buffer'],
    digest: ['alg', 'buffer'], generateKey: ['alg', 'bool', 'usages'],
    deriveKey: ['alg', 'key', 'alg', 'bool', 'usages'], deriveBits: ['alg', 'key', 'any'],
    importKey: ['format', 'keydata', 'alg', 'bool', 'usages'], exportKey: ['format', 'key'],
    wrapKey: ['format', 'key', 'key', 'alg'],
    unwrapKey: ['format', 'buffer', 'key', 'alg', 'alg', 'bool', 'usages'],
    getPublicKey: ['key', 'usages'],
    encapsulateBits: ['alg', 'key'], encapsulateKey: ['alg', 'key', 'alg', 'bool', 'usages'],
    decapsulateBits: ['alg', 'key', 'buffer'], decapsulateKey: ['alg', 'key', 'buffer', 'alg', 'bool', 'usages']
  };
  var KEY_FORMATS = ['raw', 'spki', 'pkcs8', 'jwk', 'raw-secret', 'raw-public', 'raw-private', 'raw-seed'];
  var KEY_USAGES = ['encrypt', 'decrypt', 'sign', 'verify', 'deriveKey', 'deriveBits', 'wrapKey', 'unwrapKey',
    'encapsulateKey', 'encapsulateBits', 'decapsulateKey', 'decapsulateBits'];
  function ordinal(i) {
    var n = i + 1, suffix = (n % 10 === 1 && n % 100 !== 11) ? 'st' : (n % 10 === 2 && n % 100 !== 12) ? 'nd'
      : (n % 10 === 3 && n % 100 !== 13) ? 'rd' : 'th';
    return n + suffix;
  }
  function webidlError(code, method, msg) {
    return nodeTypeError(code, "Failed to execute '" + method + "' on 'SubtleCrypto': " + msg);
  }

  var AB_BYTELENGTH = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, 'byteLength').get;
  var SAB_BYTELENGTH = typeof SharedArrayBuffer === 'function'
    ? Object.getOwnPropertyDescriptor(SharedArrayBuffer.prototype, 'byteLength').get : null;
  function isArrayBufferBrand(v) {
    if (v === null || typeof v !== 'object') return false;
    try { AB_BYTELENGTH.call(v); return true; } catch (_) { return false; }
  }
  function isSharedArrayBufferBrand(v) {
    if (!SAB_BYTELENGTH || v === null || typeof v !== 'object') return false;
    try { SAB_BYTELENGTH.call(v); return true; } catch (_) { return false; }
  }
  function isBufferSource(v) {
    if (isArrayBufferBrand(v)) return true;
    return ArrayBuffer.isView(v) && !isSharedArrayBufferBrand(v.buffer);
  }
  function describeReceived(v) {
    if (v === null || v === undefined || (typeof v === 'object' && Object.getPrototypeOf(v) === Object.prototype && Object.keys(v).length === 0)) {
      return '[Object: null prototype] {}';
    }
    if (typeof v === 'object' && v.constructor && v.constructor.name) return 'an instance of ' + v.constructor.name;
    return 'type ' + typeof v + ' (' + String(v) + ')';
  }

  var JWK_MEMBERS = ['alg', 'crv', 'd', 'dp', 'dq', 'e', 'ext', 'k', 'key_ops', 'kty', 'n', 'oth', 'p', 'priv', 'pub', 'q', 'qi', 'use', 'x', 'y'];
  function describeJwkDictionary(v) {
    if (v === null || v === undefined) return '[Object: null prototype] {}';
    for (var i = 0; i < JWK_MEMBERS.length; i++) {
      if (v[JWK_MEMBERS[i]] !== undefined) return describeReceived(v);
    }
    return '[Object: null prototype] {}';
  }

  var IMPORT_PARAMS = {
    'HMAC': ['HmacImportParams', 'hash'],
    'ECDSA': ['EcKeyImportParams', 'namedCurve'], 'ECDH': ['EcKeyImportParams', 'namedCurve'],
    'RSASSA-PKCS1-v1_5': ['RsaHashedImportParams', 'hash'], 'RSA-PSS': ['RsaHashedImportParams', 'hash'],
    'RSA-OAEP': ['RsaHashedImportParams', 'hash'],
  };
  function checkImportParams(algorithm) {
    var name = typeof algorithm === 'string' ? algorithm : algorithm && algorithm.name;
    if (typeof name !== 'string') return;
    var key = canonicalAlgorithmName(name), req = IMPORT_PARAMS[key];
    if (!req) return;
    if (typeof algorithm === 'string' || algorithm[req[1]] === undefined) {
      throw nodeTypeError('ERR_MISSING_OPTION', "Failed to normalize algorithm: passed algorithm cannot be converted to '" + req[0] +
        "' because '" + req[1] + "' is required in '" + req[0] + "'.");
    }
  }
  function convertSubtleArgs(method, spec, required, argv) {
    if (argv.length < required) {
      throw webidlError('ERR_MISSING_ARGS', method, required + ' argument' + (required === 1 ? '' : 's') +
        ' required, but only ' + argv.length + ' present.');
    }
    var out = Array.prototype.slice.call(argv), format;
    for (var i = 0; i < spec.length && i < out.length; i++) {
      var v = out[i], t = spec[i];
      if (t === 'alg') {
        if (typeof v === 'symbol') throw webidlError('ERR_INVALID_ARG_TYPE', method, ordinal(i) + ' argument is a Symbol and cannot be converted to a string.');
      } else if (t === 'key') {
        if (!isCryptoKeyBrand(v)) throw webidlError('ERR_INVALID_ARG_TYPE', method, ordinal(i) + ' argument is not of type CryptoKey.');
      } else if (t === 'buffer') {
        if (!isBufferSource(v)) throw webidlError('ERR_INVALID_ARG_TYPE', method, ordinal(i) + ' argument is not instance of ArrayBuffer, Buffer, TypedArray, or DataView.');
      } else if (t === 'format') {
        var f = String(v);
        if (KEY_FORMATS.indexOf(f) < 0) throw webidlError('ERR_INVALID_ARG_VALUE', method, ordinal(i) + " argument '" + f + "' is not a valid enum value of type KeyFormat.");
        out[i] = format = f;
      } else if (t === 'keydata') {

        if (v !== null && v !== undefined && typeof v !== 'object' && typeof v !== 'function') {
          throw webidlError('ERR_INVALID_ARG_TYPE', method, ordinal(i) + ' argument cannot be converted to a dictionary');
        }

        if (isBufferSource(v)) {
          out.keyDataType = 'BufferSource';
        } else {
          out.keyDataType = 'JsonWebKey';
          out.keyDataOriginal = v;

          var jwkDict = {};
          if (v !== null && v !== undefined) {
            for (var jm = 0; jm < JWK_MEMBERS.length; jm++) {
              var jv = v[JWK_MEMBERS[jm]];
              if (jv !== undefined) jwkDict[JWK_MEMBERS[jm]] = jv;
            }
          }
          out[i] = jwkDict;
        }
      } else if (t === 'bool') {
        out[i] = !!v;
      } else if (t === 'usages') {
        if (v === null || (typeof v !== 'object' && typeof v !== 'function') || typeof v[Symbol.iterator] !== 'function') {
          throw webidlError('ERR_INVALID_ARG_TYPE', method, ordinal(i) + ' argument cannot be converted to sequence.');
        }
        var list = [], idx = 0;
        for (var u of v) {
          var us = String(u);
          if (KEY_USAGES.indexOf(us) < 0) {
            throw webidlError('ERR_INVALID_ARG_VALUE', method, ordinal(i) + ' argument[' + idx + "] '" + us + "' is not a valid enum value of type KeyUsage.");
          }
          list.push(us); idx++;
        }
        out[i] = list;
      }
    }
    return out;
  }
  var SUBTLE_ARITY = { encrypt: 3, decrypt: 3, sign: 3, verify: 4, digest: 2, generateKey: 3, deriveKey: 5,
    deriveBits: 2, importKey: 5, exportKey: 2, wrapKey: 4, unwrapKey: 7, getPublicKey: 2,
    encapsulateBits: 2, encapsulateKey: 5, decapsulateBits: 3, decapsulateKey: 6 };
  CONSTRUCTING_IFACE = true;
  var subtleInstance;
  try { subtleInstance = new SubtleCrypto(); } finally { CONSTRUCTING_IFACE = false; }
  Object.keys(SUBTLE_ARITY).forEach(function (name) {
    var impl = subtle[name];
    var spec = SUBTLE_ARG_SPEC[name] || [];
    var method = function () {
      if (this !== subtleInstance) return Promise.reject(invalidThis('SubtleCrypto'));
      var args;
      try { args = convertSubtleArgs(name, spec, SUBTLE_ARITY[name], arguments); }
      catch (e) { return Promise.reject(e); }
      if (typeof impl !== 'function') {
        return Promise.reject(new DOMException('Unrecognized algorithm name', 'NotSupportedError'));
      }
      if (name === 'importKey') {

        try {
          if (nodeNormalize) args[2] = nodeNormalize.normalizeAlgorithm(args[2], 'importKey');
          else checkImportParams(args[2]);
          if ((args[0] === 'jwk') !== (args.keyDataType === 'JsonWebKey')) {
            throw args[0] === 'jwk'
              ? nodeTypeError('ERR_INVALID_ARG_TYPE', 'The "keyData" argument must be an instance of JsonWebKey. Received ' + describeReceived(args[1]))
              : nodeTypeError('ERR_INVALID_ARG_TYPE', 'The "keyData" argument must be an instance of BufferSource. Received ' + describeJwkDictionary(args.keyDataOriginal));
          }
        } catch (e) { return Promise.reject(e); }

        var importUsages = args[4];
        return impl.apply(subtle, args).then(function (key) {
          if (key && ks(key).type === 'secret' && importUsages && importUsages.length === 0) {
            throw new DOMException('Usages cannot be empty when importing a secret key.', 'SyntaxError');
          }
          return key;
        });
      }
      return impl.apply(subtle, args);
    };
    Object.defineProperty(method, 'name', { value: name });
    Object.defineProperty(method, 'length', { value: SUBTLE_ARITY[name] });
    Object.defineProperty(SubtleCrypto.prototype, name, { value: method, writable: true, enumerable: true, configurable: true });
  });

  var SUPPORTS = (function () {
    var t = {};
    function add(op, names, required) {
      t[op] = t[op] || {};
      names.forEach(function (n) { t[op][n] = required || []; });
    }
    var aesFamily = ['AES-GCM', 'AES-CBC', 'AES-CTR', 'AES-KW', 'AES-OCB'];
    var ivCiphers = ['AES-GCM', 'AES-CBC', 'AES-OCB', 'ChaCha20-Poly1305'];
    var mlDsa = ['ML-DSA-44', 'ML-DSA-65', 'ML-DSA-87'];
    var kems = ['ML-KEM-512', 'ML-KEM-768', 'ML-KEM-1024', 'MLKEM768-X25519', 'MLKEM768-P256', 'MLKEM1024-P384'];
    var asym = ['ECDSA', 'ECDH', 'Ed25519', 'Ed448', 'X25519', 'X448', 'RSA-PSS', 'RSASSA-PKCS1-v1_5', 'RSA-OAEP'].concat(mlDsa, kems);
    ['encrypt', 'decrypt', 'wrapKey', 'unwrapKey'].forEach(function (op) {
      add(op, ivCiphers, ['iv']);
      add(op, ['AES-CTR'], ['counter', 'length']);
      add(op, ['RSA-OAEP']);
    });
    add('wrapKey', ['AES-KW']); add('unwrapKey', ['AES-KW']);
    ['sign', 'verify'].forEach(function (op) {
      add(op, ['HMAC', 'Ed25519', 'Ed448', 'RSASSA-PKCS1-v1_5'].concat(mlDsa));
      add(op, ['ECDSA'], ['hash']); add(op, ['RSA-PSS'], ['saltLength']);
      add(op, ['KMAC128', 'KMAC256'], ['outputLength']);
    });
    add('digest', ['SHA-1', 'SHA-256', 'SHA-384', 'SHA-512', 'SHA3-256', 'SHA3-384', 'SHA3-512']);
    add('digest', ['cSHAKE128', 'cSHAKE256', 'TurboSHAKE128', 'TurboSHAKE256', 'KT128', 'KT256'], ['outputLength']);
    add('generateKey', aesFamily, ['length']); add('generateKey', ['HMAC'], ['hash']);
    add('generateKey', ['ECDSA', 'ECDH'], ['namedCurve']);
    add('generateKey', ['RSA-PSS', 'RSASSA-PKCS1-v1_5', 'RSA-OAEP'], ['modulusLength', 'publicExponent', 'hash']);
    add('generateKey', ['ChaCha20-Poly1305', 'KMAC128', 'KMAC256', 'Ed25519', 'Ed448', 'X25519', 'X448'].concat(mlDsa, kems));
    ['deriveBits', 'deriveKey'].forEach(function (op) {
      add(op, ['ECDH', 'X25519', 'X448'], ['public']);
      add(op, ['HKDF'], ['hash', 'salt', 'info']);
      add(op, ['PBKDF2'], ['hash', 'salt', 'iterations']);
      add(op, ['Argon2d', 'Argon2i', 'Argon2id'], ['nonce', 'parallelism', 'memory', 'passes']);
    });
    add('importKey', aesFamily.concat(['ChaCha20-Poly1305', 'KMAC128', 'KMAC256', 'Ed25519', 'Ed448', 'X25519', 'X448',
      'HKDF', 'PBKDF2', 'Argon2d', 'Argon2i', 'Argon2id'], mlDsa, kems));
    add('importKey', ['HMAC', 'RSA-PSS', 'RSASSA-PKCS1-v1_5', 'RSA-OAEP'], ['hash']);
    add('importKey', ['ECDSA', 'ECDH'], ['namedCurve']);
    add('exportKey', aesFamily.concat(['ChaCha20-Poly1305', 'HMAC', 'KMAC128', 'KMAC256'], asym));
    add('getPublicKey', asym);
    ['encapsulateBits', 'decapsulateBits', 'encapsulateKey', 'decapsulateKey'].forEach(function (op) { add(op, kems); });
    return t;
  })();

  var NODE_HASHES = { 'sha1': 'SHA-1', 'sha256': 'SHA-256', 'sha384': 'SHA-384', 'sha512': 'SHA-512',
    'sha3-256': 'SHA3-256', 'sha3-384': 'SHA3-384', 'sha3-512': 'SHA3-512' };
  function nodeCryptoModule() {
    var p = globalThis.process;
    try { return p && typeof p.getBuiltinModule === 'function' ? p.getBuiltinModule('crypto') : null; } catch (_) { return null; }
  }
  var nodeNormalize = null;
  if (typeof globalThis.__cruft_install_webcrypto_normalize === 'function') {
    nodeNormalize = globalThis.__cruft_install_webcrypto_normalize({
      isCryptoKey: function (v) { return isCryptoKeyBrand(v); },
      getCryptoKeyAlgorithm: function (k) { return ks(k).algorithm; },
      getCryptoKeyType: function (k) { return ks(k).type; },

      getCiphers: function () { var m = nodeCryptoModule(); return m ? m.getCiphers() : []; },
      getHashes: function () {
        var m = nodeCryptoModule();
        if (m) return m.getHashes();
        return Object.keys(NODE_HASHES).filter(function (h) { return digestAlgorithmSupported(NODE_HASHES[h]); }).concat(['shake128', 'shake256']);
      },
      keyAlgorithmAvailable: function (name) { return keyAlgorithmSupported(name); },
    });
  }
  delete globalThis.__cruft_install_webcrypto_normalize;
  if (nodeNormalize) {
    SubtleCrypto.supports = function supports(operation, algorithm) {
      return nodeNormalize.supports.apply(undefined, arguments);
    };
  } else SubtleCrypto.supports = function supports(operation, algorithm) {
    if (arguments.length < 2) {
      var missing = new TypeError("Failed to execute 'supports' on 'SubtleCrypto': 2 arguments required, but only " + arguments.length + ' present.');
      missing.code = 'ERR_MISSING_ARGS';
      throw missing;
    }
    try {
      var alg = normalizeAlg(algorithm);
      var ops = SUPPORTS[operation];
      if (!ops || !Object.prototype.hasOwnProperty.call(ops, alg.name)) return false;
      if (alg.name !== 'SHA-1' && !keyAlgorithmSupported(alg.name) && !digestAlgorithmSupported(alg.name) && !XOF_PARAMS[alg.name]) return false;
      var req = ops[alg.name];
      for (var i = 0; i < req.length; i++) {
        if (typeof algorithm !== 'object' || algorithm === null || algorithm[req[i]] === undefined) return false;
      }
      return true;
    } catch (e) { return false; }
  };
  Object.defineProperty(SubtleCrypto.supports, 'length', { value: 2 });
  Object.defineProperty(SubtleCrypto.prototype, Symbol.toStringTag, { value: 'SubtleCrypto', configurable: true });
  Object.defineProperty(globalThis, 'SubtleCrypto', { configurable: true, writable: true, value: SubtleCrypto });

  function Crypto() { if (!CONSTRUCTING_IFACE) throw illegalConstructor(); }
  var cryptoInstance;
  function requireCrypto(self) { if (self !== cryptoInstance) throw invalidThis('Crypto'); }
  var subtleGetter = { get subtle() { requireCrypto(this); return subtleInstance; } };
  Object.defineProperty(Crypto.prototype, 'subtle', {
    get: Object.getOwnPropertyDescriptor(subtleGetter, 'subtle').get, enumerable: true, configurable: true
  });
  var TA_PROTO = Object.getPrototypeOf(Uint8Array.prototype);
  var TA_BUFFER = Object.getOwnPropertyDescriptor(TA_PROTO, 'buffer').get;
  var TA_BYTELENGTH = Object.getOwnPropertyDescriptor(TA_PROTO, 'byteLength').get;
  var TA_TAG = Object.getOwnPropertyDescriptor(TA_PROTO, Symbol.toStringTag).get;
  var DV_BUFFER = Object.getOwnPropertyDescriptor(DataView.prototype, 'buffer').get;
  var AB_RESIZABLE_DESC = Object.getOwnPropertyDescriptor(ArrayBuffer.prototype, 'resizable');
  var AB_RESIZABLE = AB_RESIZABLE_DESC && AB_RESIZABLE_DESC.get;
  var cryptoMethods = {
    getRandomValues: function getRandomValues(data) {
      requireCrypto(this);
      if (arguments.length === 0) {
        var missing = new TypeError("Failed to execute 'getRandomValues' on 'Crypto': 1 argument required, but only 0 present.");
        missing.code = 'ERR_MISSING_ARGS';
        throw missing;
      }
      if (!ArrayBuffer.isView(data)) {
        var notView = new TypeError("Failed to execute 'getRandomValues' on 'Crypto': 1st argument is not an ArrayBufferView.");
        notView.code = 'ERR_INVALID_ARG_TYPE';
        throw notView;
      }

      var isDataView = false;
      try { DV_BUFFER.call(data); isDataView = true; } catch (_) {}
      var viewBuffer = isDataView ? DV_BUFFER.call(data) : TA_BUFFER.call(data);
      if (isSharedArrayBufferBrand(viewBuffer)) {
        var shared = new TypeError("Failed to execute 'getRandomValues' on 'Crypto': 1st argument is a view on a SharedArrayBuffer, which is not allowed.");
        shared.code = 'ERR_INVALID_ARG_TYPE';
        throw shared;
      }
      if (AB_RESIZABLE && AB_RESIZABLE.call(viewBuffer)) {
        var resizable = new TypeError("Failed to execute 'getRandomValues' on 'Crypto': 1st argument is backed by a resizable ArrayBuffer, which is not allowed.");
        resizable.code = 'ERR_INVALID_ARG_TYPE';
        throw resizable;
      }
      var kind = isDataView ? 'DataView' : TA_TAG.call(data);
      if (kind === 'DataView' || kind === 'Float32Array' || kind === 'Float64Array' || kind === 'Float16Array') {
        throw new DOMException('The data argument must be an integer-type TypedArray', 'TypeMismatchError');
      }
      if (TA_BYTELENGTH.call(data) > 65536) {
        throw new QuotaExceededError('The requested length exceeds 65,536 bytes');
      }
      return __crypto_get_random_values(data);
    },
    randomUUID: function randomUUID() {
      requireCrypto(this);
      return __crypto_random_uuid();
    }
  };
  Object.keys(cryptoMethods).forEach(function (name) {
    Object.defineProperty(Crypto.prototype, name, { value: cryptoMethods[name], writable: true, enumerable: true, configurable: true });
  });
  Object.defineProperty(Crypto.prototype, Symbol.toStringTag, { value: 'Crypto', configurable: true });

  var existing = globalThis.crypto;
  if (!existing || typeof existing !== 'object') {
    CONSTRUCTING_IFACE = true;
    try { existing = new Crypto(); } finally { CONSTRUCTING_IFACE = false; }
    globalThis.crypto = existing;
  }
  ['getRandomValues', 'randomUUID', 'subtle', 'constructor'].forEach(function (name) {
    if (Object.prototype.hasOwnProperty.call(existing, name)) delete existing[name];
  });
  Object.setPrototypeOf(existing, Crypto.prototype);
  cryptoInstance = existing;
  if (existing.webcrypto && typeof existing.webcrypto === 'object' && !existing.webcrypto.subtle) {
    existing.webcrypto.subtle = subtleInstance;
  }

  Object.defineProperty(CryptoKey.prototype, Symbol.toStringTag, { value: 'CryptoKey', configurable: true });
  Object.defineProperty(globalThis, 'CryptoKey', { configurable: true, writable: true, value: CryptoKey });
  Object.defineProperty(globalThis, 'Crypto', { configurable: true, writable: true, value: Crypto });
})();
