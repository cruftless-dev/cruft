use super::{Runtime, RuntimeError};
use crate::value::Value;

fn run_js_runtime_gc_stress(src: &str) -> Result<Runtime, RuntimeError> {
    let module = rusty_js_bytecode::compile_module(src)
        .map_err(|e| RuntimeError::CompileError(e.message))?;
    let mut rt = Runtime::new();
    rt.install_intrinsics();
    rt.gc_stress = true;
    rt.run_module(&module)?;
    Ok(rt)
}

fn run_js_runtime_gc_stress_on_large_stack(src: &'static str) {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            run_js_runtime_gc_stress(src)
                .expect("stress script must complete without GC corruption");
        })
        .expect("spawn large-stack stress runner")
        .join()
        .expect("large-stack stress runner must not panic");
}

#[test]
fn promise_finally_roots_captured_values_and_thunks_across_gc_stress() {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let mut rt = run_js_runtime_gc_stress(
                r#"
                let seen = 0;
                const payload = { tag: "payload", n: 7 };
                function churn() {
                  const bag = [];
                  for (let i = 0; i < 2000; i++) bag.push({ i, s: "x" + i });
                  return bag.length;
                }
                let p = Promise.resolve(payload);
                for (let i = 0; i < 200; i++) {
                  p = p.finally(() => {
                    churn();
                    return Promise.resolve({ ok: true, i }).then(() => ({ nested: i }));
                  }).then((v) => {
                    if (v !== payload) throw new Error("bad passthrough");
                    seen++;
                    return v;
                  });
                }
                p.then((v) => {
                  if (v !== payload || seen !== 200) throw new Error("bad final state " + seen);
                  globalThis.__promise_finally_gc_ok = seen;
                });
                "#,
            )
            .expect("promise finally stress script should evaluate");
            rt.run_to_completion()
                .expect("promise finally stress jobs should drain");
            assert_eq!(
                rt.global_get("__promise_finally_gc_ok"),
                Value::Number(200.0)
            );
        })
        .expect("spawn large-stack promise finally stress runner")
        .join()
        .expect("large-stack promise finally stress runner must not panic");
}

#[test]
fn gc_stress_preserves_array_filter_result_container() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const arr = [];
        for (let i = 0; i < 100; i++) arr.push(i);
        const out = arr.filter((x) => {
            for (let i = 0; i < 20; i++) {
                const o = { x, i };
                if (o.i < 0) throw new Error("unreachable");
            }
            return true;
        });
        if (out.length !== 100 || out[0] !== 0 || out[99] !== 99) {
            throw new Error("filter result container corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_array_map_result_container() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const arr = [];
        for (let i = 0; i < 100; i++) arr.push(i);
        const out = arr.map((x) => {
            for (let i = 0; i < 20; i++) {
                const o = { x, i };
                if (o.i < 0) throw new Error("unreachable");
            }
            return x + 1;
        });
        if (out.length !== 100 || out[0] !== 1 || out[99] !== 100) {
            throw new Error("map result container corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_array_concat_result_container() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const spreadable = {
            length: 2,
            0: "a",
            get 1() {
                for (let i = 0; i < 20; i++) {
                    const o = { i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return "b";
            },
            get [Symbol.isConcatSpreadable]() {
                for (let i = 0; i < 20; i++) {
                    const o = { i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return true;
            }
        };
        const proxy = new Proxy(spreadable, {
            has(t, k) {
                for (let i = 0; i < 20; i++) {
                    const o = { k, i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return k in t;
            },
            get(t, k, r) {
                for (let i = 0; i < 20; i++) {
                    const o = { k, i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return Reflect.get(t, k, r);
            }
        });
        const out = [0].concat(proxy, { value: 3 });
        if (out.length !== 4 || out[0] !== 0 || out[1] !== "a" ||
            out[2] !== "b" || out[3].value !== 3) {
            throw new Error("concat result container corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_clears_dead_buffer_side_tables_during_concat() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function same(a, b) {
            if (a.length !== b.length) return false;
            for (let i = 0; i < a.length; i++) {
                if ((i in a) !== (i in b) || a[i] !== b[i]) return false;
            }
            return true;
        }
        function round(type, modulo) {
            const items = new Array(1);
            const taByLen = new type(1);
            items[0] = taByLen[0] = modulo === false ? 0 : 1 % modulo;
            const ta = new type(items);
            if (!same([].concat(ta, ta), [ta, ta])) {
                throw new Error("typed array non-spread concat corrupted");
            }
            ta[Symbol.isConcatSpreadable] = true;
            if (!same([].concat(ta), items)) {
                throw new Error("typed array spread concat corrupted");
            }
            if (!same([].concat(taByLen, taByLen), [taByLen, taByLen])) {
                throw new Error("typed array by-len concat corrupted");
            }
            taByLen[Symbol.isConcatSpreadable] = true;
            if (!same([].concat(taByLen), items)) {
                throw new Error("typed array by-len spread concat corrupted");
            }
        }
        round(Uint8Array, 256);
        round(Uint16Array, 65536);
        "#,
    );
}

#[test]
fn gc_stress_preserves_buffer_view_internal_edges() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(label) {
            for (let i = 0; i < 40; i++) {
                const o = { label, i };
                if (o.i < 0) throw new Error("unreachable");
            }
        }

        const dv = new DataView(new ArrayBuffer(4));
        churn("after-dataview");
        if (dv.getUint8(0) !== 0) {
            throw new Error("DataView backing buffer was not zero-filled");
        }
        let sawRange = false;
        try {
            dv.setUint8(Infinity, {
                valueOf() {
                    throw new Error("value coercion must not run");
                }
            });
        } catch (e) {
            sawRange = e && e.name === "RangeError";
        }
        if (!sawRange) {
            throw new Error("DataView index validation lost its backing record");
        }

        const ta = new Uint8Array(new ArrayBuffer(3));
        churn("after-typedarray");
        ta[1] = 7;
        if (ta.buffer.byteLength !== 3 || ta[1] !== 7) {
            throw new Error("TypedArray backing buffer edge corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_intl_segments_prototype_edge() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const segmenter = new Intl.Segmenter("en", { granularity: "word" });
        const segments = segmenter.segment("alpha beta");
        for (let i = 0; i < 40; i++) {
            const o = { i, segments };
            if (o.i < 0) throw new Error("unreachable");
        }
        if (typeof segments.containing !== "function") {
            throw new Error("Segments.prototype.containing was collected");
        }
        const hit = segments.containing(1);
        if (!hit || hit.segment !== "alpha" || hit.index !== 0 || hit.isWordLike !== true) {
            throw new Error("Segments.prototype.containing returned a corrupt record");
        }
        const iterator = segments[Symbol.iterator]();
        const first = iterator.next();
        const nested = iterator.next();
        if (!first.value || first.value.segment !== "alpha" || !nested.value) {
            throw new Error("Segments.prototype iterator edge was collected");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_json_parse_reviver_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const seen = [];
        const out = JSON.parse('{"a":[1,{"b":2}],"c":3}', function(k, v, ctx) {
            for (let i = 0; i < 12; i++) {
                const o = { k, v, i, ctx };
                if (o.i < 0) throw new Error("unreachable");
            }
            seen.push(k);
            if (k === "0") return 42;
            if (k === "c") return undefined;
            return v;
        });
        if (out.a[0] !== 42 || out.a[1].b !== 2 || "c" in out) {
            throw new Error("JSON.parse reviver graph corrupted");
        }
        if (seen.indexOf("b") < 0 || seen.indexOf("") < 0) {
            throw new Error("JSON.parse reviver traversal corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_typed_array_constructor_and_has_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        let calls = 0;
        const iterable = {
            [Symbol.iterator]() {
                let i = 0;
                return {
                    next() {
                        for (let j = 0; j < 8; j++) {
                            const o = { i, j };
                            if (o.j < 0) throw new Error("unreachable");
                        }
                        if (i >= 3) return { done: true };
                        const n = ++i;
                        return {
                            done: false,
                            value: {
                                valueOf() {
                                    calls++;
                                    for (let j = 0; j < 8; j++) {
                                        const o = { n, j };
                                        if (o.j < 0) throw new Error("unreachable");
                                    }
                                    return n;
                                }
                            }
                        };
                    }
                };
            }
        };
        const built = new Uint8Array(iterable);
        if (built.length !== 3 || built[0] !== 1 || built[1] !== 2 ||
            built[2] !== 3 || calls !== 3) {
            throw new Error("typed array iterable construction corrupted");
        }

        const buffer = new ArrayBuffer(8);
        const view = new Uint8Array(buffer);
        buffer.transfer(0);
        const proxy = new Proxy(view, {
            has(t, k) {
                for (let j = 0; j < 8; j++) {
                    const o = { k, j };
                    if (o.j < 0) throw new Error("unreachable");
                }
                return Reflect.has(t, k);
            }
        });
        if (Reflect.has(proxy, Infinity)) {
            throw new Error("detached typed array should not have Infinity");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_descriptor_path_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const descObj = {};
        Object.defineProperty(descObj, "configurable", {
            get() {
                for (let i = 0; i < 20; i++) {
                    const o = { i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return true;
            }
        });
        const created = Object.create({}, { prop: descObj });
        if (!created.hasOwnProperty("prop")) {
            throw new Error("descriptor define lost property");
        }
        delete created.prop;
        if (created.hasOwnProperty("prop")) {
            throw new Error("descriptor configurable lost");
        }

        const target = { a: 1 };
        let defineCount = 0;
        const proxy = new Proxy(target, {
            preventExtensions(t) {
                Object.preventExtensions(t);
                return true;
            },
            ownKeys(t) {
                return Reflect.ownKeys(t);
            },
            getOwnPropertyDescriptor(t, k) {
                return Reflect.getOwnPropertyDescriptor(t, k);
            },
            defineProperty(t, k, d) {
                defineCount++;
                return Reflect.defineProperty(t, k, d);
            }
        });
        Object.freeze(proxy);
        if (!Object.isFrozen(target) || defineCount === 0) {
            throw new Error("proxy freeze integrity path corrupted");
        }

        const descSource = {};
        Object.defineProperty(descSource, "a", {
            get() {
                return 1;
            },
            enumerable: true,
            configurable: true
        });
        descSource.b = 2;
        const descs = Object.getOwnPropertyDescriptors(descSource);
        if (typeof descs.a.get !== "function" || descs.b.value !== 2 ||
            descs.b.writable !== true || descs.b.enumerable !== true) {
            throw new Error("own property descriptor result corrupted");
        }

        const proxyDescSource = new Proxy({ x: 1 }, {
            ownKeys(t) {
                for (let i = 0; i < 20; i++) {
                    const o = { i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return Reflect.ownKeys(t);
            },
            getOwnPropertyDescriptor(t, k) {
                for (let i = 0; i < 20; i++) {
                    const o = { k, i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return Reflect.getOwnPropertyDescriptor(t, k);
            }
        });
        const proxyDescs = Object.getOwnPropertyDescriptors(proxyDescSource);
        if (proxyDescs.x.value !== 1 || proxyDescs.x.configurable !== true) {
            throw new Error("proxy own property descriptor result corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_object_entries_result_container() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const obj = {
            a: 1,
            get b() {
                for (let i = 0; i < 20; i++) {
                    const o = { i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return 2;
            },
            c: 3
        };
        const out = Object.entries(obj);
        if (out.length !== 3 ||
            out[0][0] !== "a" || out[0][1] !== 1 ||
            out[1][0] !== "b" || out[1][1] !== 2 ||
            out[2][0] !== "c" || out[2][1] !== 3) {
            throw new Error("Object.entries result container corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_object_values_result_container() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const obj = {
            a: 1,
            get b() {
                for (let i = 0; i < 20; i++) {
                    const o = { i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return 2;
            },
            c: 3
        };
        const out = Object.values(obj);
        if (out.length !== 3 || out[0] !== 1 || out[1] !== 2 || out[2] !== 3) {
            throw new Error("Object.values result container corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_traces_proxy_target_and_handler_during_entries() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const target = { a: 1 };
        const handler = {
            ownKeys(t) {
                for (let i = 0; i < 20; i++) {
                    const o = { i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return Reflect.ownKeys(t);
            },
            getOwnPropertyDescriptor(t, k) {
                for (let i = 0; i < 20; i++) {
                    const o = { k, i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return Object.getOwnPropertyDescriptor(t, k);
            },
            get(t, k, r) {
                for (let i = 0; i < 20; i++) {
                    const o = { k, i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return Reflect.get(t, k, r);
            }
        };
        const meta = {
            get(t, k, r) {
                for (let i = 0; i < 20; i++) {
                    const o = { k, i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return Reflect.get(t, k, r);
            }
        };
        const out = Object.entries(new Proxy(target, new Proxy(handler, meta)));
        if (out.length !== 1 || out[0][0] !== "a" || out[0][1] !== 1) {
            throw new Error("proxy entries result corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_array_from_result_container() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const values = {
            [Symbol.iterator]() {
                let i = 0;
                return {
                    next() {
                        for (let j = 0; j < 20; j++) {
                            const o = { i, j };
                            if (o.j < 0) throw new Error("unreachable");
                        }
                        if (i >= 4) return { done: true };
                        return { done: false, value: i++ };
                    }
                };
            }
        };
        const out = Array.from(values, (x, i) => {
            for (let j = 0; j < 20; j++) {
                const o = { x, i, j };
                if (o.j < 0) throw new Error("unreachable");
            }
            return x + i;
        });
        if (out.length !== 4 || out[0] !== 0 || out[1] !== 2 ||
            out[2] !== 4 || out[3] !== 6) {
            throw new Error("Array.from result container corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_array_from_consumes_map_iterators_via_symbol_iterator() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const map = new Map();
        map.set("length", true);
        map.set("3", false);
        const iterator = map.entries();
        if (iterator[Symbol.iterator]() !== iterator) {
            throw new Error("Map iterator Symbol.iterator did not return self");
        }
        const entries = Array.from(iterator);
        if (entries.length !== 2 ||
            entries[0][0] !== "length" || entries[0][1] !== true ||
            entries[1][0] !== "3" || entries[1][1] !== false) {
            throw new Error("Array.from(map.entries()) lost entries");
        }
        const direct = Array.from(map);
        if (direct.length !== 2 ||
            direct[0][0] !== "length" || direct[0][1] !== true ||
            direct[1][0] !== "3" || direct[1][1] !== false) {
            throw new Error("Array.from(map) lost entries");
        }
        "#,
    );
}

#[test]
fn gc_stress_slice_array_length_truncation_deletes_tail_slot() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const a = Array.prototype.slice.call([1, 2, 3, 4]);
        a[3] = undefined;
        a.length = 3;
        if (a.length !== 3 || Object.keys(a).join(",") !== "0,1,2" || 3 in a) {
            throw new Error("slice-created array length truncation left stale tail");
        }
        "#,
    );
}

#[test]
fn gc_stress_await_primitive_preserves_async_resume_order() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const order = [];
        async function f() {
            order.push("before");
            const value = await 0;
            order.push("after:" + value);
            return value + 1;
        }
        const p = f().then((value) => order.push("then:" + value));
        order.push("sync");
        p.then(() => {
            if (order.join("|") !== "before|sync|after:0|then:1") {
                throw new Error("primitive await order corrupted: " + order.join("|"));
            }
        });
        "#,
    );
}

#[test]
fn gc_stress_preserves_array_change_by_copy_result_builders() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 20; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("unreachable");
            }
        }

        const source = new Proxy([1, 2, 3, 4], {
            get(target, key, receiver) {
                churn("get-" + String(key));
                return Reflect.get(target, key, receiver);
            }
        });

        const reversed = Array.prototype.toReversed.call(source);
        if (reversed.length !== 4 || reversed[0] !== 4 ||
            reversed[1] !== 3 || reversed[2] !== 2 || reversed[3] !== 1) {
            throw new Error("toReversed result corrupted");
        }

        const spliced = Array.prototype.toSpliced.call(source, 1, 2, 9, 8);
        if (spliced.length !== 4 || spliced[0] !== 1 ||
            spliced[1] !== 9 || spliced[2] !== 8 || spliced[3] !== 4) {
            throw new Error("toSpliced result corrupted");
        }

        const withResult = Array.prototype.with.call(source, 2, 7);
        if (withResult.length !== 4 || withResult[0] !== 1 ||
            withResult[1] !== 2 || withResult[2] !== 7 || withResult[3] !== 4) {
            throw new Error("with result corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_async_yield_star_await_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const marker = {};
        function churn(seed) {
            for (let i = 0; i < 30; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("unreachable");
            }
        }

        const poisonedAsyncIterator = {
            [Symbol.asyncIterator]() {
                return {
                    next() {
                        churn("next");
                        return {
                            get then() {
                                churn("then");
                                throw marker;
                            }
                        };
                    }
                };
            }
        };

        async function* outer() {
            yield* poisonedAsyncIterator;
        }

        outer().next().then(
            () => { throw new Error("yield* should reject"); },
            reason => {
                if (reason !== marker) {
                    throw new Error("yield* rejection reason corrupted");
                }
            }
        );
        "#,
    );
}

#[test]
fn gc_stress_preserves_for_await_destructuring_rest_array() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        let nextCount = 0;
        let returnCount = 0;
        let x;
        let y;
        const iterator = {
            next() {
                nextCount += 1;
                return { value: nextCount, done: nextCount > 1 };
            },
            return() {
                returnCount += 1;
            }
        };
        const iterable = {
            [Symbol.iterator]() {
                return iterator;
            }
        };

        let iterCount = 0;
        async function *fn() {
            for await ([x, ...y] of [iterable]) {
                iterCount += 1;
            }
        }

        fn().next().then(() => {
            if (nextCount !== 2 || returnCount !== 0 || x !== 1 || iterCount !== 1) {
                throw new Error("for-await rest counters corrupted");
            }
            if (!Array.isArray(y) || y.length !== 0) {
                throw new Error("for-await rest array corrupted");
            }
        });
        "#,
    );
}

#[test]
fn gc_stress_preserves_temporal_option_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 30; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("unreachable");
            }
        }

        function differenceOptions(tag) {
            return {
                get largestUnit() {
                    churn(tag + "-largest");
                    return "years";
                },
                get roundingIncrement() {
                    churn(tag + "-increment");
                    return 1;
                },
                get roundingMode() {
                    churn(tag + "-mode");
                    return "trunc";
                },
                get smallestUnit() {
                    churn(tag + "-smallest");
                    return "days";
                }
            };
        }

        const a = new Temporal.PlainDate(2020, 1, 1);
        const b = new Temporal.PlainDate(2021, 2, 3);
        const sinceDate = b.since(a, differenceOptions("date-since"));
        const untilDate = a.until(b, differenceOptions("date-until"));
        if (sinceDate.years !== 1 || untilDate.years !== 1) {
            throw new Error("Temporal.PlainDate difference corrupted");
        }

        const dtA = new Temporal.PlainDateTime(2020, 1, 1, 1, 2, 3);
        const dtB = new Temporal.PlainDateTime(2021, 2, 3, 4, 5, 6);
        const sinceDateTime = dtB.since(dtA, differenceOptions("datetime-since"));
        const untilDateTime = dtA.until(dtB, differenceOptions("datetime-until"));
        if (sinceDateTime.years !== 1 || untilDateTime.years !== 1) {
            throw new Error("Temporal.PlainDateTime difference corrupted");
        }

        const md = Temporal.PlainMonthDay.from("05-17", {
            get overflow() {
                churn("overflow-get");
                return {
                    toString() {
                        churn("overflow-string");
                        return "constrain";
                    }
                };
            }
        });
        if (md.monthCode !== "M05" || md.day !== 17) {
            throw new Error("Temporal.PlainMonthDay.from corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_intl_locale_option_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 30; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("unreachable");
            }
        }

        const tag = {
            toString() {
                churn("locale-tag");
                return "en-US";
            }
        };
        const options = {
            get language() {
                churn("language");
                return "fr";
            },
            get script() {
                churn("script");
                return "Latn";
            },
            get caseFirst() {
                churn("caseFirst");
                return "upper";
            },
            get hourCycle() {
                churn("hourCycle");
                return "h23";
            }
        };

        const locale = new Intl.Locale(tag, options);
        if (locale.language !== "fr" || locale.script !== "Latn" ||
            locale.caseFirst !== "upper" || locale.hourCycle !== "h23") {
            throw new Error("Intl.Locale options corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_intl_duration_number_option_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 30; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("unreachable");
            }
        }

        const locale = {
            toString() {
                churn("locale");
                return "en-US";
            }
        };

        const durationOptions = {
            get style() {
                churn("duration-style");
                return "digital";
            },
            get hours() {
                churn("duration-hours");
                return "numeric";
            },
            get minutesDisplay() {
                churn("duration-minutes-display");
                return "always";
            },
            get fractionalDigits() {
                churn("duration-fractional-digits");
                return 3;
            }
        };
        const duration = new Intl.DurationFormat(locale, durationOptions).resolvedOptions();
        if (duration.style !== "digital" || duration.hours !== "numeric" ||
            duration.minutesDisplay !== "always" || duration.fractionalDigits !== 3) {
            throw new Error("Intl.DurationFormat options corrupted");
        }

        const locales = {
            get 0() {
                churn("number-locale-index");
                return {
                    toString() {
                        churn("number-locale-string");
                        return "en-US";
                    }
                };
            },
            get length() {
                churn("number-locale-length");
                return 1;
            }
        };
        const number = new Intl.NumberFormat(locales).resolvedOptions();
        if (number.locale !== "en-US" || number.numberingSystem !== "latn") {
            throw new Error("Intl.NumberFormat locale corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_array_from_async_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const marker = {};
        function churn(seed) {
            for (let i = 0; i < 20; i++) {
                const o = { seed, i };
                if (o.i < 0) throw marker;
            }
        }

        const asyncValues = {
            [Symbol.asyncIterator]() {
                let i = 0;
                return {
                    next() {
                        churn("async-next-" + i);
                        if (i >= 3) return Promise.resolve({ done: true });
                        return Promise.resolve({ done: false, value: i++ });
                    }
                };
            }
        };
        Array.fromAsync(asyncValues, (x, i) => {
            churn("async-map-" + i);
            return Promise.resolve(x + i);
        }).then(out => {
            if (out.length !== 3 || out[0] !== 0 || out[1] !== 2 || out[2] !== 4) {
                throw new Error("Array.fromAsync async iterator corrupted");
            }
        });

        const syncValues = {
            [Symbol.iterator]() {
                let i = 0;
                return {
                    next() {
                        churn("sync-next-" + i);
                        if (i >= 3) return { done: true };
                        return { done: false, value: Promise.resolve(i++) };
                    },
                    return() {
                        churn("sync-return");
                        return {};
                    }
                };
            }
        };
        Array.fromAsync(syncValues, (x, i) => {
            churn("sync-map-" + i);
            return Promise.resolve(x + i);
        }).then(out => {
            if (out.length !== 3 || out[0] !== 0 || out[1] !== 2 || out[2] !== 4) {
                throw new Error("Array.fromAsync sync iterator corrupted");
            }
        });

        let closed = false;
        const throwingValues = {
            [Symbol.iterator]() {
                let i = 0;
                return {
                    next() {
                        churn("throw-next-" + i);
                        if (i++ === 0) return { done: false, value: 1 };
                        return { done: true };
                    },
                    return() {
                        closed = true;
                        churn("throw-return");
                        return {};
                    }
                };
            }
        };
        Array.fromAsync(throwingValues, () => {
            churn("throw-map");
            throw marker;
        }).then(
            () => { throw new Error("Array.fromAsync unexpectedly fulfilled"); },
            reason => {
                if (reason !== marker || !closed) {
                    throw new Error("Array.fromAsync rejection/close corrupted");
                }
            }
        );
        "#,
    );
}

#[test]
fn gc_stress_preserves_flat_map_result_container() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const src = new Proxy([1, 2, 3], {
            has(t, k) {
                for (let i = 0; i < 20; i++) {
                    const o = { k, i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return k in t;
            },
            get(t, k, r) {
                for (let i = 0; i < 20; i++) {
                    const o = { k, i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return Reflect.get(t, k, r);
            }
        });
        const out = Array.prototype.flatMap.call(src, (x, i) => {
            for (let j = 0; j < 20; j++) {
                const o = { x, i, j };
                if (o.j < 0) throw new Error("unreachable");
            }
            return [x, i];
        });
        if (out.length !== 6 || out[0] !== 1 || out[1] !== 0 ||
            out[2] !== 2 || out[3] !== 1 || out[4] !== 3 ||
            out[5] !== 2) {
            throw new Error("flatMap result container corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_object_from_entries_result_container() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const key = {
            [Symbol.toPrimitive](hint) {
                for (let i = 0; i < 20; i++) {
                    const o = { hint, i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return "key";
            }
        };
        const iter = {
            [Symbol.iterator]() {
                let done = false;
                return {
                    next() {
                        for (let i = 0; i < 20; i++) {
                            const o = { done, i };
                            if (o.i < 0) throw new Error("unreachable");
                        }
                        if (done) return { done: true };
                        done = true;
                        return { done: false, value: [key, "value"] };
                    }
                };
            }
        };
        const out = Object.fromEntries(iter);
        if (out.key !== "value") {
            throw new Error("Object.fromEntries result corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_group_by_result_containers() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const values = [1, 2, 3, 4];
        const map = Map.groupBy(values, (x, i) => {
            for (let j = 0; j < 20; j++) {
                const o = { x, i, j };
                if (o.j < 0) throw new Error("unreachable");
            }
            return x % 2 === 0 ? "even" : "odd";
        });
        const obj = Object.groupBy(values, (x, i) => {
            for (let j = 0; j < 20; j++) {
                const o = { x, i, j };
                if (o.j < 0) throw new Error("unreachable");
            }
            return x % 2 === 0 ? "even" : "odd";
        });
        if (map.get("even").length !== 2 || map.get("even")[0] !== 2 ||
            map.get("odd").length !== 2 || map.get("odd")[1] !== 3 ||
            obj.even.length !== 2 || obj.even[1] !== 4 ||
            obj.odd.length !== 2 || obj.odd[0] !== 1) {
            throw new Error("groupBy result containers corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_promise_combinator_element_functions() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        let seen = 0;
        Promise.all([1, 2]).then(values => {
            if (values[0] !== 1 || values[1] !== 2) {
                throw new Error("Promise.all values corrupted");
            }
            seen += 1;
        });
        Promise.allSettled([1, Promise.reject(2)]).then(values => {
            if (values[0].status !== "fulfilled" || values[0].value !== 1 ||
                values[1].status !== "rejected" || values[1].reason !== 2) {
                throw new Error("Promise.allSettled values corrupted");
            }
            seen += 1;
        });
        Promise.any([Promise.reject("x"), 3]).then(value => {
            if (value !== 3) {
                throw new Error("Promise.any value corrupted");
            }
            seen += 1;
        });
        Promise.race([4]).then(value => {
            if (value !== 4) {
                throw new Error("Promise.race value corrupted");
            }
            seen += 1;
        });
        "#,
    );
}

#[test]
fn gc_stress_preserves_keyed_promise_combinator_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const marker = {};
        const input = new Proxy({ key: 1 }, {
            getOwnPropertyDescriptor() { throw marker; }
        });
        Promise.allKeyed(input).then(
            () => { throw new Error("allKeyed unexpectedly fulfilled"); },
            reason => {
                if (reason !== marker) {
                    throw new Error("allKeyed rejection corrupted");
                }
            }
        );
        Promise.allSettledKeyed({
            a: Promise.resolve(1),
            b: Promise.reject(marker)
        }).then(out => {
            if (out.a.status !== "fulfilled" || out.a.value !== 1 ||
                out.b.status !== "rejected" || out.b.reason !== marker) {
                throw new Error("allSettledKeyed result corrupted");
            }
        });
        Promise.try(function () { throw marker; }).then(
            () => { throw new Error("Promise.try unexpectedly fulfilled"); },
            reason => {
                if (reason !== marker) {
                    throw new Error("Promise.try rejection corrupted");
                }
            }
        );
        "#,
    );
}

#[test]
fn gc_stress_preserves_promise_constructor_executor_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const p = new Promise(() => {});
        if (p.then !== Promise.prototype.then) {
            throw new Error("Promise prototype method lookup corrupted");
        }
        const f = p.then;
        try {
            new f();
            throw new Error("Promise.prototype.then constructed");
        } catch (e) {
            if (!(e instanceof TypeError)) {
                throw e;
            }
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_object_rest_destructuring_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const marker = {};
        const source = {
            get a() {
                for (let i = 0; i < 20; i++) {
                    const o = { i };
                    if (o.i < 0) throw marker;
                }
                return 1;
            },
            get b() {
                for (let i = 0; i < 20; i++) {
                    const o = { i };
                    if (o.i < 0) throw marker;
                }
                return 2;
            }
        };
        for (const { a, ...rest } of [source]) {
            if (a !== 1 || rest.b !== 2 || "a" in rest) {
                throw new Error("object rest destructuring corrupted");
            }
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_object_spread_helper_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 25; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("unreachable");
            }
        }

        const source = new Proxy({ a: 1, b: 2, hidden: 3 }, {
            ownKeys(target) {
                churn("ownKeys");
                return ["a", "b", "hidden"];
            },
            getOwnPropertyDescriptor(target, key) {
                churn("desc-" + key);
                if (key === "hidden") {
                    return { value: 3, enumerable: false, configurable: true };
                }
                return { value: target[key], enumerable: true, configurable: true };
            },
            get(target, key) {
                churn("get-" + key);
                return target[key] * 10;
            }
        });

        const out = { z: 0, ...source };
        if (out.z !== 0 || out.a !== 10 || out.b !== 20 || "hidden" in out) {
            throw new Error("object spread proxy copy corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_destructuring_assignment_putvalue_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 30; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("unreachable");
            }
        }

        let log = [];
        function sourceIter() {
            log.push("source");
            const iterator = {
                next() {
                    log.push("iterator-step");
                    churn("step");
                    return {
                        get done() {
                            log.push("iterator-done");
                            churn("done");
                            return true;
                        },
                        get value() {
                            throw new Error("value should not be read");
                        }
                    };
                }
            };
            return {
                [Symbol.iterator]() {
                    log.push("iterator");
                    churn("iterator");
                    return iterator;
                }
            };
        }
        function target() {
            log.push("target");
            churn("target");
            return {
                set q(v) {
                    log.push("set");
                    churn("set");
                }
            };
        }
        function targetKey() {
            log.push("target-key");
            churn("target-key");
            return {
                toString() {
                    log.push("target-key-tostring");
                    churn("target-key-tostring");
                    return "q";
                }
            };
        }

        [target()[targetKey()]] = sourceIter();
        const iterOrder = log.join(",");
        if (iterOrder !== "source,iterator,target,target-key,iterator-step,iterator-done,target-key-tostring,set") {
            throw new Error("iterator destructuring assignment order corrupted: " + iterOrder);
        }

        log = [];
        function sourceObj() {
            log.push("source");
            return {
                get p() {
                    log.push("get");
                    churn("get");
                    return 7;
                }
            };
        }
        function sourceKey() {
            log.push("source-key");
            return {
                toString() {
                    log.push("source-key-tostring");
                    churn("source-key-tostring");
                    return "p";
                }
            };
        }

        ({ [sourceKey()]: target()[targetKey()] } = sourceObj());
        const keyedOrder = log.join(",");
        if (keyedOrder !== "source,source-key,source-key-tostring,target,target-key,get,target-key-tostring,set") {
            throw new Error("keyed destructuring assignment order corrupted: " + keyedOrder);
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_collection_constructor_iterable_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
	            const marker = {};
	            function churn(seed) {
	                for (let i = 0; i < 20; i++) {
	                    const o = { seed, i };
	                    if (o.i < 0) throw marker;
	                }
	            }
	            function iterable(value) {
	                let done = false;
	                let closed = false;
	                return {
	                    get closed() { return closed; },
	                    [Symbol.iterator]() {
	                        return {
	                            next() {
	                                churn(value);
	                                if (done) return { done: true };
	                                done = true;
	                                return { done: false, value };
	                            },
	                            return() {
	                                churn(value);
	                                closed = true;
	                                return {};
	                            }
	                        };
	                    }
	                };
	            }

	            const oldMapSet = Map.prototype.set;
	            const mapIter = iterable([{ k: 1 }, "v"]);
	            Map.prototype.set = function () { throw marker; };
	            try {
	                new Map(mapIter);
	                throw new Error("Map constructor unexpectedly completed");
	            } catch (e) {
	                if (e !== marker || !mapIter.closed) {
	                    throw new Error("Map IteratorClose abrupt value corrupted");
	                }
	            }
	            Map.prototype.set = oldMapSet;

	            const oldSetAdd = Set.prototype.add;
	            const setIter = iterable({ v: 1 });
	            Set.prototype.add = function () { throw marker; };
	            try {
	                new Set(setIter);
	                throw new Error("Set constructor unexpectedly completed");
	            } catch (e) {
	                if (e !== marker || !setIter.closed) {
	                    throw new Error("Set IteratorClose abrupt value corrupted");
	                }
	            }
	            Set.prototype.add = oldSetAdd;

	            const objectValue = { weak: 1 };
	            const symbolValue = Symbol("weak");
	            const weakSet = new WeakSet(iterable(objectValue));
	            const symbolWeakSet = new WeakSet(iterable(symbolValue));
	            if (!weakSet.has(objectValue) || !symbolWeakSet.has(symbolValue)) {
	                throw new Error("WeakSet iterable values corrupted");
	            }
	            const weakMapKey = { key: 1 };
	            const weakMap = new WeakMap(iterable([weakMapKey, marker]));
	            if (weakMap.get(weakMapKey) !== marker) {
	                throw new Error("WeakMap iterable entry corrupted");
	            }
	            "#,
    );
}

#[test]
fn gc_stress_preserves_regexp_replace_and_call_boundary_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const marker = {};
        function churn(seed) {
            for (let i = 0; i < 20; i++) {
                const o = { seed, i };
                if (o.i < 0) throw marker;
            }
        }

        const replaced = "abc12 def34".replace(/([a-z]+)([0-9]+)/g, function () {
            churn(arguments[0]);
            return arguments[2] + arguments[1];
        });
        if (replaced !== "12abc 34def") {
            throw new Error("RegExp replace result corrupted: " + replaced);
        }

        delete Symbol.prototype[Symbol.toPrimitive];
        let valueOfGets = 0;
        let valueOfCalls = 0;
        const valueOfFunction = function () {
            valueOfCalls++;
            churn("symbol-valueOf");
            return 123;
        };
        Object.defineProperty(Symbol.prototype, "valueOf", {
            get() {
                valueOfGets++;
                churn("symbol-getter");
                return valueOfFunction;
            }
        });
        if (Object(Symbol()) != 123 || valueOfGets !== 1 || valueOfCalls !== 1) {
            throw new Error("Symbol ordinary ToPrimitive corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_regexp_split_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 20; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("unreachable");
            }
        }

        const rx = /([a-z]+)([0-9]?)/y;
        Object.defineProperty(rx, "flags", {
            get() {
                churn("flags");
                return "y";
            }
        });

        const originalExec = rx.exec;
        rx.exec = function (s) {
            churn("exec");
            const result = originalExec.call(this, s);
            if (result && result.length > 1) {
                return new Proxy(result, {
                    get(target, key, receiver) {
                        churn("result-" + String(key));
                        return Reflect.get(target, key, receiver);
                    }
                });
            }
            return result;
        };

        const out = RegExp.prototype[Symbol.split].call(rx, "ab1cd2e", 20);
        if (out.length !== 10 || out[0] !== "" || out[1] !== "ab" ||
            out[2] !== "1" || out[3] !== "" || out[4] !== "cd" ||
            out[5] !== "2" || out[6] !== "" || out[7] !== "e" ||
            out[8] !== "" || out[9] !== "") {
            throw new Error("RegExp split result corrupted: " + out.join("|"));
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_getprop_receiver_after_pop() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const cases = [
            ["'.'.split(/(.?)(.?)/)", 4],
            ["'.'.split(/(((.((.??)))))/)", 7],
            ["'tesst'.split(/(s)*?/)", 9],
            ["'A<B>bold</B>and<CODE>coded</CODE>'.split(/<(\\/)?([^<>]+)>/)", 13]
        ];
        for (let i = 0; i < cases.length; i++) {
            const actual = eval(cases[i][0]);
            if (actual.length !== cases[i][1]) {
                throw new Error("split length corrupted: " + cases[i][0]);
            }
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_generator_resume_snapshot_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function* leaves() {
            for (let i = 0; i < 24; i++) {
                const payload = [{ marker: i }, i, i + 1];
                yield payload;
            }
        }
        function* nest(depth) {
            if (depth === 0) {
                yield* leaves();
            } else {
                yield* nest(depth - 1);
            }
        }
        let seen = 0;
        for (const item of nest(5)) {
            if (item.length !== 3 || item[0].marker !== seen) {
                throw new Error("generator resume payload corrupted");
            }
            seen++;
        }
        if (seen !== 24) {
            throw new Error("generator resume count corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_regexp_match_and_constructor_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 20; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("unreachable");
            }
        }

        const rx = /a*/g;
        Object.defineProperty(rx, "flags", {
            get() {
                churn("match-flags");
                return "g";
            }
        });
        const oldExec = rx.exec;
        rx.exec = function (s) {
            churn("match-exec");
            return oldExec.call(this, s);
        };
        const matches = RegExp.prototype[Symbol.match].call(rx, "baac");
        if (matches.length !== 4 || matches[0] !== "" || matches[1] !== "aa") {
            throw new Error("RegExp match result corrupted: " + matches.join("|"));
        }

        const matchAllRx = /a/g;
        Object.defineProperty(matchAllRx, "flags", {
            get() {
                churn("matchAll-flags");
                return "g";
            }
        });
        matchAllRx.constructor = function (pattern, flags) {
            churn("matchAll-species");
            return new RegExp(pattern, flags);
        };
        matchAllRx.constructor[Symbol.species] = matchAllRx.constructor;
        matchAllRx.lastIndex = 1;
        const iter = RegExp.prototype[Symbol.matchAll].call(matchAllRx, "baac");
        const first = iter.next().value;
        if (!first || first[0] !== "a" || first.index !== 1) {
            throw new Error("RegExp matchAll iterator corrupted");
        }

        const newTarget = new Proxy(function () {}, {
            get(target, key, receiver) {
                if (key === "prototype") {
                    churn("newTarget-prototype");
                    return RegExp.prototype;
                }
                return Reflect.get(target, key, receiver);
            }
        });
        const pattern = {
            toString() {
                churn("pattern");
                return "ab+";
            }
        };
        const flags = {
            toString() {
                churn("flags");
                return "g";
            }
        };
        const constructed = Reflect.construct(RegExp, [pattern, flags], newTarget);
        if (!constructed.test("abbb")) {
            throw new Error("RegExp constructor result corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_array_proxy_species_tail_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 20; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("impossible");
            }
        }

        const flatSource = new Proxy([1, [2], 3], {
            has(target, key) {
                churn("flat-has-" + key);
                return key in target;
            },
            get(target, key, receiver) {
                churn("flat-get-" + key);
                return Reflect.get(target, key, receiver);
            }
        });
        const flat = Array.prototype.flat.call(flatSource, 1);
        if (flat.length !== 3 || flat[0] !== 1 || flat[1] !== 2 || flat[2] !== 3) {
            throw new Error("flat result corrupted");
        }

        const sliceSource = new Proxy([4, 5, 6], {
            has(target, key) {
                churn("slice-has-" + key);
                return key in target;
            },
            get(target, key, receiver) {
                churn("slice-get-" + key);
                return Reflect.get(target, key, receiver);
            }
        });
        const sliced = Array.prototype.slice.call(sliceSource, 1);
        if (sliced.length !== 2 || sliced[0] !== 5 || sliced[1] !== 6) {
            throw new Error("slice result corrupted");
        }

        let log = [];
        const a = [7, 8];
        a.constructor = {};
        a.constructor[Symbol.species] = function(len) {
            return new Proxy(new Array(len), {
                defineProperty(target, key, desc) {
                    log.push("define:" + key);
                    churn("splice-define-" + key);
                    return Reflect.defineProperty(target, key, desc);
                },
                getOwnPropertyDescriptor(target, key) {
                    log.push("gopd:" + key);
                    churn("splice-gopd-" + key);
                    return Reflect.getOwnPropertyDescriptor(target, key);
                }
            });
        };
        const removed = a.splice(0);
        if (removed.length !== 2 || removed[0] !== 7 || removed[1] !== 8 || a.length !== 0) {
            throw new Error("splice result corrupted");
        }
        if (log.length < 3) {
            throw new Error("splice proxy traps not observed");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_object_assign_source_loop_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 20; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("impossible");
            }
        }

        const sym = Symbol("assign");
        const source = {};
        Object.defineProperty(source, "a", {
            enumerable: true,
            get() {
                churn("get-a");
                return 1;
            }
        });
        Object.defineProperty(source, sym, {
            enumerable: true,
            get() {
                churn("get-symbol");
                return 2;
            }
        });
        const target = new Proxy({}, {
            set(obj, key, value, receiver) {
                churn("set-" + String(key));
                return Reflect.set(obj, key, value, receiver);
            }
        });
        const out = Object.assign(target, source);
        if (out !== target || out.a !== 1 || out[sym] !== 2) {
            throw new Error("Object.assign result corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_iterator_terminal_helper_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 20; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("impossible");
            }
        }
        function iter(values) {
            let index = 0;
            let closed = false;
            return {
                __proto__: Iterator.prototype,
                get closed() { return closed; },
                next() {
                    churn("next-" + index);
                    if (index >= values.length) return { done: true };
                    const value = values[index++];
                    return {
                        get done() { churn("done-" + index); return false; },
                        get value() { churn("value-" + index); return value; }
                    };
                },
                return() {
                    churn("return");
                    closed = true;
                    return {};
                }
            };
        }

        const foundIter = iter([1, 2, 3]);
        const found = foundIter.find((v, i) => {
            churn("find-" + i);
            return v === 2;
        });
        if (found !== 2 || !foundIter.closed) {
            throw new Error("find corrupted");
        }
        const sum = iter([1, 2, 3]).reduce((acc, v, i) => {
            churn("reduce-" + i);
            return acc + v;
        }, 0);
        if (sum !== 6) throw new Error("reduce corrupted");

        const seen = [];
        iter([4, 5]).forEach((v, i) => {
            churn("forEach-" + i);
            seen.push(v);
        });
        if (seen.join(",") !== "4,5") throw new Error("forEach corrupted");
        if (!iter([1, 2]).every((v, i) => {
            churn("every-" + i);
            return v < 3;
        })) {
            throw new Error("every corrupted");
        }
        if (!iter([1, 2]).some((v, i) => {
            churn("some-" + i);
            return v === 2;
        })) {
            throw new Error("some corrupted");
        }
        const arr = iter([7, 8]).toArray();
        if (arr.length !== 2 || arr[0] !== 7 || arr[1] !== 8) {
            throw new Error("toArray corrupted");
        }

        let dropClosed = false;
        const badDrop = {
            __proto__: Iterator.prototype,
            return() {
                dropClosed = true;
                return {};
            }
        };
        try {
            badDrop.drop({
                get valueOf() {
                    churn("drop-limit");
                    throw new RangeError("limit");
                }
            });
            throw new Error("drop completed");
        } catch (e) {
            if (!(e instanceof RangeError) || !dropClosed) throw e;
        }

        let takeClosed = false;
        const badTake = {
            __proto__: Iterator.prototype,
            return() {
                takeClosed = true;
                return {};
            }
        };
        try {
            badTake.take({
                get valueOf() {
                    churn("take-limit");
                    throw new RangeError("limit");
                }
            });
            throw new Error("take completed");
        } catch (e) {
            if (!(e instanceof RangeError) || !takeClosed) throw e;
        }

        "#,
    );
}

#[test]
fn gc_stress_preserves_iterator_zip_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 20; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("impossible");
            }
        }

        const zipped = Iterator.zip([[1, 2], [3, 4]]);
        const first = zipped.next();
        if (first.done || first.value[0] !== 1 || first.value[1] !== 3) {
            throw new Error("zip first row corrupted");
        }

        const keyed = Iterator.zipKeyed({
            get a() { churn("keyed-a"); return [1, 2]; },
            get b() { churn("keyed-b"); return [3, 4]; }
        });
        const keyedFirst = keyed.next();
        if (keyedFirst.done || keyedFirst.value.a !== 1 || keyedFirst.value.b !== 3) {
            throw new Error("zipKeyed first row corrupted");
        }

        const log = [];
        const iterables = {
            [Symbol.iterator]() { return this; },
            next() {
                log.push("outer-next");
                throw new TypeError("outer step");
            },
            return() {
                log.push("unexpected outer close");
                throw new Error("outer close");
            }
        };
        try {
            Iterator.zip(iterables);
            throw new Error("zip completed");
        } catch (e) {
            if (!(e instanceof TypeError)) throw e;
        }
        if (log.join(",") !== "outer-next") {
            throw new Error("outer iterator closed on outer step abrupt");
        }

        class ExpectedError extends Error {}
        const closeLog = [];
        const firstIter = {
            next() { closeLog.push("unexpected first next"); },
            return() { closeLog.push("close first"); throw new Error("ignored first"); }
        };
        const secondIter = {
            next() { closeLog.push("unexpected second next"); },
            return() { closeLog.push("close second"); throw new Error("ignored second"); }
        };
        const bad = {
            get [Symbol.iterator]() { throw new ExpectedError("bad iterator"); }
        };
        try {
            Iterator.zip([firstIter, secondIter, bad]);
            throw new Error("zip completed");
        } catch (e) {
            if (!(e instanceof ExpectedError)) throw e;
        }
        if (closeLog.join(",") !== "close second,close first") {
            throw new Error("zip close order corrupted: " + closeLog.join(","));
        }

        const optionsLog = [];
        const options = {
            get mode() { optionsLog.push("mode"); return "longest"; },
            get padding() { optionsLog.push("padding"); return []; }
        };
        Iterator.zip([], options);
        if (optionsLog.join(",") !== "mode,padding") {
            throw new Error("zip options read order corrupted");
        }

        const keyedOptions = {
            get mode() { churn("keyed-mode"); return "longest"; },
            get padding() { churn("keyed-padding"); return { a: 0, b: 0 }; }
        };
        const keyedLongest = Iterator.zipKeyed({ a: [1], b: [2] }, keyedOptions);
        const keyedRow = keyedLongest.next();
        if (keyedRow.done || keyedRow.value.a !== 1 || keyedRow.value.b !== 2) {
            throw new Error("zipKeyed longest row corrupted");
        }
        "#,
    );
}

#[test]
fn forof_fastnext_mirrors_script_var_for_closure_capture() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        __cruft_run_script(`
            var invalidOptions = [null, true];
            for (var options of invalidOptions) {
                try {
                    Iterator.zip([], options);
                    throw new Error("direct did not throw");
                } catch (e) {
                    if (!(e instanceof TypeError)) throw e;
                }
                try {
                    (function() { Iterator.zip([], options); })();
                    throw new Error("closure did not throw");
                } catch (e) {
                    if (!(e instanceof TypeError)) throw e;
                }
            }
        `, "file:///forof-fastnext-script-var-capture.js");
        "#,
    );
}

#[test]
fn forof_fastnext_respects_mutated_array_iterator_next() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        __cruft_run_script(`
            Object.getPrototypeOf([][Symbol.iterator]()).next = function() {
                return { value: 41, done: false };
            };
            let observed = 0;
            for (const value of [1]) {
                observed += value;
                break;
            }
            if (observed !== 41) throw new Error("for-of ignored mutated iterator next");
        `, "file:///forof-fastnext-mutated-next.js");
        "#,
    );
}

#[test]
fn forof_fastnext_rejects_forged_array_iterator_provenance() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        __cruft_run_script(`
            const arrayIteratorPrototype = Object.getPrototypeOf([][Symbol.iterator]());
            const forged = Object.create(arrayIteratorPrototype);
            forged.__arr = [9];
            forged.__i = 0;
            const source = { [Symbol.iterator]() { return forged; } };
            let threw = false;
            try {
                for (const value of source) {
                    throw new Error("for-of accepted forged iterator: " + value);
                }
            } catch (error) {
                if (!(error instanceof TypeError)) throw error;
                threw = true;
            }
            if (!threw) throw new Error("for-of accepted forged iterator");
        `, "file:///forof-fastnext-forged-iterator.js");
        "#,
    );
}

#[test]
fn gc_stress_preserves_set_difference_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const other = {
            size: 10,
            has(v) {
                for (let i = 0; i < 20; i++) {
                    const o = { v, i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return v === 2;
            },
            keys() {
                return [2][Symbol.iterator]();
            }
        };
        const out = new Set([1, 2, 3]).difference(other);
        if (out.has(2) || !out.has(1) || !out.has(3) || out.size !== 2) {
            throw new Error("Set.prototype.difference result corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_set_intersection_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        const other = {
            size: 10,
            has(v) {
                for (let i = 0; i < 20; i++) {
                    const o = { v, i };
                    if (o.i < 0) throw new Error("unreachable");
                }
                return v !== 2;
            },
            keys() {
                return [1, 3][Symbol.iterator]();
            }
        };
        const out = new Set([1, 2, 3]).intersection(other);
        if (out.has(2) || !out.has(1) || !out.has(3) || out.size !== 2) {
            throw new Error("Set.prototype.intersection result corrupted");
        }
        "#,
    );
}

#[test]
fn gc_stress_preserves_set_has_predicate_transients() {
    run_js_runtime_gc_stress_on_large_stack(
        r#"
        function churn(seed) {
            for (let i = 0; i < 20; i++) {
                const o = { seed, i };
                if (o.i < 0) throw new Error("unreachable");
            }
        }

        const subsetReceiver = new Set([42, 43, 44]);
        const subsetOther = {
            size: 5,
            has(v) {
                churn("subset-" + v);
                if (v === 42) {
                    subsetReceiver.clear();
                }
                return true;
            },
            keys() {
                return [1, 2, 3, 4, 5].keys();
            }
        };
        if (subsetReceiver.isSubsetOf(subsetOther) !== true || subsetReceiver.size !== 0) {
            throw new Error("Set.prototype.isSubsetOf table transition corrupted");
        }

        const disjointReceiver = new Set([7, 8, 9]);
        const disjointOther = {
            size: 5,
            has(v) {
                churn("disjoint-" + v);
                if (v === 7) {
                    disjointReceiver.clear();
                }
                return false;
            },
            keys() {
                return [1, 2, 3, 4, 5].keys();
            }
        };
        if (disjointReceiver.isDisjointFrom(disjointOther) !== true || disjointReceiver.size !== 0) {
            throw new Error("Set.prototype.isDisjointFrom table transition corrupted");
        }
        "#,
    );
}
