        (function (config) {
          const quota = 10 * 1024 * 1024;
          const own = Object.prototype.hasOwnProperty;
          const asString = (value) => String(value);

          function quotaError() {

            return new QuotaExceededError('The quota has been exceeded.');
          }

          function Storage() {
            throw new TypeError('Illegal constructor');
          }
          function backendOf(storage) {
            const backend = storage && storage.__cruft_storage_backend;
            if (!backend) throw new TypeError('Illegal invocation');
            return backend;
          }
          Object.defineProperty(Storage.prototype, 'length', {
            get() { return backendOf(this).length(); },
            enumerable: true,
            configurable: true,
          });
          Storage.prototype.key = function(index) {
            const backend = backendOf(this);
            const i = Math.trunc(Number(index)) || 0;
            return i < 0 ? null : backend.key(i);
          };
          Storage.prototype.getItem = function(key) {
            return backendOf(this).get(asString(key));
          };
          Storage.prototype.setItem = function(key, value) {
            backendOf(this).set(asString(key), asString(value));
          };
          Storage.prototype.removeItem = function(key) {
            backendOf(this).remove(asString(key));
          };
          Storage.prototype.clear = function() {
            backendOf(this).clear();
          };

          function memoryBackend() {
            const table = Object.create(null);
            const bytes = () => Object.keys(table).reduce(
              (total, key) => total + (key.length + table[key].length) * 2, 0);
            return {
              length: () => Object.keys(table).length,
              key: (i) => { const k = Object.keys(table)[i]; return k === undefined ? null : k; },
              get: (key) => (own.call(table, key) ? table[key] : null),
              set(key, value) {
                const prior = own.call(table, key) ? table[key] : undefined;
                table[key] = value;
                if (bytes() > quota) {
                  if (prior === undefined) delete table[key]; else table[key] = prior;
                  throw quotaError();
                }
              },
              remove: (key) => { delete table[key]; },
              clear: () => { for (const key of Object.keys(table)) delete table[key]; },
              keys: () => Object.keys(table),
            };
          }

          const initSql = `
            PRAGMA encoding = 'UTF-16le';
            PRAGMA busy_timeout = 3000;
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA temp_store = memory;
            PRAGMA optimize;
            CREATE TABLE IF NOT EXISTS nodejs_webstorage(
              key BLOB NOT NULL, value BLOB NOT NULL, PRIMARY KEY(key)) STRICT;
            CREATE TABLE IF NOT EXISTS nodejs_webstorage_state(
              max_size INTEGER NOT NULL DEFAULT 10485760,
              total_size INTEGER NOT NULL,
              schema_version INTEGER NOT NULL DEFAULT 0,
              single_row_ INTEGER NOT NULL DEFAULT 1 CHECK(single_row_ = 1),
              PRIMARY KEY(single_row_)) STRICT;
            CREATE TRIGGER IF NOT EXISTS nodejs_quota_insert
            AFTER INSERT ON nodejs_webstorage FOR EACH ROW BEGIN
              UPDATE nodejs_webstorage_state
                SET total_size = total_size + OCTET_LENGTH(NEW.key) + OCTET_LENGTH(NEW.value);
              SELECT RAISE(ABORT, 'QuotaExceeded') WHERE EXISTS (
                SELECT 1 FROM nodejs_webstorage_state WHERE total_size > max_size);
            END;
            CREATE TRIGGER IF NOT EXISTS nodejs_quota_update
            AFTER UPDATE ON nodejs_webstorage FOR EACH ROW BEGIN
              UPDATE nodejs_webstorage_state
                SET total_size = total_size + ((OCTET_LENGTH(NEW.key) + OCTET_LENGTH(NEW.value)) -
                  (OCTET_LENGTH(OLD.key) + OCTET_LENGTH(OLD.value)));
              SELECT RAISE(ABORT, 'QuotaExceeded') WHERE EXISTS (
                SELECT 1 FROM nodejs_webstorage_state WHERE total_size > max_size);
            END;
            CREATE TRIGGER IF NOT EXISTS nodejs_quota_delete
            AFTER DELETE ON nodejs_webstorage FOR EACH ROW BEGIN
              UPDATE nodejs_webstorage_state
                SET total_size = total_size - (OCTET_LENGTH(OLD.key) + OCTET_LENGTH(OLD.value));
            END;
            INSERT OR IGNORE INTO nodejs_webstorage_state (total_size) VALUES (0);`;

          function invalidState(message) {
            const error = new Error(message);
            error.code = 'ERR_INVALID_STATE';
            return error;
          }
          function malformed(detail) {
            return invalidState('localStorage database is malformed: ' + detail);
          }
          const isBlob = (v) => v instanceof Uint8Array;
          const encode = (s) => Buffer.from(s, 'utf16le');
          const decode = (b) => Buffer.from(b.buffer, b.byteOffset, b.byteLength).toString('utf16le');

          function sqliteBackend(path) {
            let db = null;
            function open() {
              if (db) return db;
              const { DatabaseSync } = require('node:sqlite');
              const conn = new DatabaseSync(path);
              try {
                conn.exec(initSql);
                const row = conn.prepare('SELECT schema_version FROM nodejs_webstorage_state').get();
                const version = row ? row.schema_version : undefined;
                if (typeof version !== 'number' && typeof version !== 'bigint')
                  throw malformed('expected schema_version to be an integer');
                if (Number(version) > 1)
                  throw invalidState('localStorage was created with a newer version of Node.js');
                if (Number(version) < 1) conn.exec('UPDATE nodejs_webstorage_state SET schema_version = 1;');
              } catch (error) {
                try { conn.close(); } catch {}
                throw error;
              }
              db = conn;
              return db;
            }
            const keyOf = (row) => {
              if (!isBlob(row.key)) throw malformed('expected key to be a blob');
              return decode(row.key);
            };
            return {
              length: () => Number(open().prepare('SELECT count(*) AS n FROM nodejs_webstorage').get().n),
              key(i) {
                const row = open().prepare('SELECT key FROM nodejs_webstorage LIMIT 1 OFFSET ?').get(i);
                return row ? keyOf(row) : null;
              },
              get(key) {
                const row = open().prepare('SELECT value FROM nodejs_webstorage WHERE key = ? LIMIT 1').get(encode(key));
                if (!row) return null;
                if (!isBlob(row.value)) throw malformed('expected value to be a blob');
                return decode(row.value);
              },
              set(key, value) {
                const conn = open();
                try {
                  conn.prepare('INSERT INTO nodejs_webstorage (key, value) VALUES (?, ?)' +
                    ' ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value' +
                    ' WHERE EXCLUDED.key = key').run(encode(key), encode(value));
                } catch (error) {
                  if (/QuotaExceeded|constraint/i.test(String(error && error.message))) throw quotaError();
                  throw error;
                }
              },
              remove: (key) => { open().prepare('DELETE FROM nodejs_webstorage WHERE key = ?').run(encode(key)); },
              clear: () => { open().exec('DELETE FROM nodejs_webstorage'); },
              keys: () => open().prepare('SELECT key FROM nodejs_webstorage').all().map(keyOf),
            };
          }

          function makeStorage(path) {
            const backend = path ? sqliteBackend(path) : memoryBackend();
            const target = Object.create(Storage.prototype);
            Object.defineProperty(target, '__cruft_storage_backend', { value: backend });
            const reserved = (key) => typeof key !== 'string' || key in Storage.prototype || key.startsWith('__cruft_');
            return new Proxy(target, {
              get(target, key, receiver) {
                if (!reserved(key)) {
                  const value = backend.get(key);
                  if (value !== null) return value;
                }
                return Reflect.get(target, key, receiver);
              },
              set(target, key, value, receiver) {
                if (reserved(key)) return Reflect.set(target, key, value, receiver);
                backend.set(key, asString(value));
                return true;
              },
              deleteProperty(target, key) {
                if (!reserved(key)) backend.remove(key);
                return true;
              },
              ownKeys(target) { return Reflect.ownKeys(target).concat(backend.keys()); },
              getOwnPropertyDescriptor(target, key) {
                if (!reserved(key)) {
                  const value = backend.get(key);
                  if (value !== null) return { value, writable: true, enumerable: true, configurable: true };
                }
                return Reflect.getOwnPropertyDescriptor(target, key);
              },
            });
          }

          Object.defineProperty(globalThis, 'Storage', {
            value: Storage, writable: true, configurable: true,
          });
          let sessionStorageValue;
          Object.defineProperty(globalThis, 'sessionStorage', {
            configurable: true, enumerable: true,
            get() {
              if (!sessionStorageValue) sessionStorageValue = makeStorage(null);
              return sessionStorageValue;
            },
            set(_) {},
          });
          if (typeof config.localStorageFile === 'string') {
            Object.defineProperty(globalThis, 'localStorage', {
              configurable: true, enumerable: true,
              get() {
                const storage = makeStorage(config.localStorageFile);
                Object.defineProperty(globalThis, 'localStorage', {
                  value: storage, writable: false, enumerable: true, configurable: true,
                });
                return storage;
              },
              set(_) {},
            });
          } else {
            Object.defineProperty(globalThis, 'localStorage', {
              configurable: true,
              get() {
                process.stderr.write('ExperimentalWarning: localStorage is not available without --localstorage-file\n');
                return undefined;
              },
              set(_) {},
            });
          }
        })
