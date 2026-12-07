use super::{Runtime, RuntimeError};
use crate::value::Value;

const BUNDLE_SCAN_SOURCE: &str = r#"
var source = "";
for (var i = 0; i < 900; i++) {
  source += "export function f" + i + "(x){ const y=x*" + (i % 13 + 1) + "; return y+" + i + "; }\n";
}

var exports = 0;
var functions = 0;
var constants = 0;
var checksum = 0;
var token = "";
for (var p = 0; p < source.length; p++) {
  var code = source.charCodeAt(p);
  var isWord = code === 95 || (code >= 48 && code <= 57) || (code >= 65 && code <= 90) || (code >= 97 && code <= 122);
  if (isWord) {
    token += source[p];
  } else if (token.length) {
    if (token === "export") exports++;
    else if (token === "function") functions++;
    else if (token === "const") constants++;
    for (var j = 0; j < token.length; j++) checksum = (checksum + token.charCodeAt(j) * (j + 17)) >>> 0;
    token = "";
  }
}
globalThis.bundleScanExports = exports;
globalThis.bundleScanFunctions = functions;
globalThis.bundleScanConstants = constants;
globalThis.bundleScanChecksum = checksum;
"#;

fn run_bundle_scan_source() -> Result<Runtime, RuntimeError> {
    let mut rt = Runtime::new();
    rt.install_intrinsics();
    rt.evaluate_script(
        BUNDLE_SCAN_SOURCE,
        "file://lejit-runtime-payload-policy-bundle-scan.js",
    )?;
    Ok(rt)
}

fn run_on_large_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(f)
        .expect("spawn large-stack runtime-payload policy witness")
        .join()
        .expect("runtime-payload policy witness must not panic");
}

#[test]
fn bundle_scan_dynamic_call_object_payload_source_witness() {
    if std::env::var_os("CRUFT_TEST_RUNTIME_PAYLOAD_POLICY_MODE").is_none() {
        let tagged_direct_probe = std::env::var("CRUFT_TEST_TAGGED_DIRECT_PROBE")
            .map(|value| value != "0")
            .unwrap_or(true);
        let output = std::process::Command::new(
            std::env::current_exe().expect("test executable"),
        )
        .args([
            "--exact",
            "interp::lejit_runtime_payload_policy_tests::bundle_scan_dynamic_call_object_payload_source_witness",
            "--nocapture",
        ])
        .env("CRUFT_TEST_RUNTIME_PAYLOAD_POLICY_MODE", "witness")
        .env("CRUFT_OSR_THRESHOLD", "1")
        .env("CRUFT_OSR_TRACE", "1")
        .env("CRUFT_LEJIT_DYNAMIC_CALL_OBJECT_PAYLOAD_PHASE_WITNESS", "1")
        .env("CRUFT_LEJIT_DYNAMIC_CALL_EFFECT_DESCRIPTOR_SOURCE_WITNESS", "1")
        .env("CRUFT_LEJIT_DYNAMIC_CALL_EFFECT_DESCRIPTOR_SOURCE_PCS", "593")
        .env("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_CONTRACT_PARTITION_WITNESS", "1")
        .env("CRUFT_LEJIT_DYNAMIC_CALL_MIXED_PAYLOAD_ABI_COMPILE_WITNESS", "1")
        .env("CRUFT_LEJIT_DYNAMIC_CALL_TAGGED_ENTRY_COMPILE_PROBE", "1")
        .env(
            "CRUFT_LEJIT_TAGGED_NUMERIC_STOREBACK_NORMAL_RETURN_EXECUTE_PROBE",
            if tagged_direct_probe { "1" } else { "0" },
        )
        .env("CRUFT_LEJIT_TAGGED_NUMERIC_STOREBACK_NORMAL_RETURN_TRACE", "1")
        .env("CRUFT_LEJIT_TAGGED_NUMERIC_STOREBACK_NORMAL_RETURN_TIMING", "1")
        .env("CRUFT_LEJIT_TAGGED_NUMERIC_STOREBACK_CARRIER_DETAIL_TRACE", "1")
        .env("CRUFT_LEJIT_TAGGED_NUMERIC_STOREBACK_ROOTED_CALL_DETAIL_TRACE", "1")
        .env("CRUFT_LEJIT_TAGGED_NORMAL_RETURN_SITE_FILTER", "593")
        .env("CRUFT_LEJIT_TAGGED_TLS_REQUIREMENT_TRACE", "1")
        .output()
        .expect("run isolated runtime-payload policy source witness");
        assert!(
            output.status.success(),
            "runtime-payload policy source witness failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        for line in stderr.lines().filter(|line| {
            line.contains("[tagged-normal-return-tls-requirements]")
                || line.contains("[osr-tagged-numeric-storeback-carrier-detail]")
                || line.contains("[osr-tagged-numeric-storeback-rooted-call-detail]")
        }) {
            eprintln!("[bundle-tagged-tls-inventory] {line}");
        }
        assert!(
            stderr.lines().any(|line| {
                line.contains("[tagged-normal-return-tls-requirements]")
                    && line.contains("payload_slots=[0, 4, 5, 10]")
                    && line.contains("runtime=false proto=false deopt=false")
                    && line.contains("may_synthetic_deopt: false")
                    && line.contains("helper: \"ic_string_len\"")
                    && line.contains("helper: \"ic_string_char_code_at\"")
                    && !line.contains("jit_setglobal_var")
                    && line.contains("IcPropertyGet")
                    && line.contains("IcMethodResolve")
                    && line.contains("IcMethodCall")
                    && line.contains("ScriptGlobalBindAssign")
            }),
            "bundle control must distinguish emitted IC helpers from the post-store script-global effect:\n{stderr}"
        );
        assert!(
            stderr.lines().any(|line| {
                line.contains("[tagged-normal-return-tls-consumption]")
                    && line.contains("scoped_deopt=false")
                    && line.contains("may_synthetic_deopt=false")
                    && line.contains("deopt_sites=0")
            }),
            "bundle control must consume the compiler's no-deopt-TLS fact:\n{stderr}"
        );
        assert!(
            stderr.lines().any(|line| {
                line.contains("[osr-tagged-numeric-storeback-carrier-detail]")
                    && line.contains("typed_lanes=4")
                    && line.contains("roots=2")
                    && line.contains("deopt_lane_values=false")
            }),
            "bundle control must expose its carrier shape:\n{stderr}"
        );
        assert!(
            stderr.lines().any(|line| {
                line.contains("[osr-tagged-numeric-storeback-rooted-call-detail]")
                    && line.contains("outcome=returned")
                    && line.contains("deopt_setup_ns=")
                    && line.contains("stale_deopt_clear_skipped=true")
                    && line.contains("generated_call_ns=")
            }),
            "bundle control must expose its rooted-call phase split:\n{stderr}"
        );
        assert!(
            stderr.lines().any(|line| {
                line.contains("[dynamic-call-object-payload-phase-witness]")
                    && line.contains("deopt_sites=0")
                    && line.contains("first_missing=dynamic-call-object-payload-effect-model")
                    && line.contains("execute=false")
            }),
            "bundle control must witness the current dynamic-call payload refusal:\n{stderr}"
        );
        assert!(
            !stderr.lines().any(|line| {
                line.contains("[dynamic-call-effect-descriptor-source-witness]")
                    && line.contains("site_pc=593")
            }),
            "payload refusal must precede effect-descriptor publication at site 593:\n{stderr}"
        );
        assert!(
            stderr.lines().any(|line| {
                line.contains("[dynamic-call-mixed-payload-contract-partition]")
                    && line.contains("contract_payload_slots=[0, 4, 5, 10]")
                    && line.contains("string_payload_slots=[0, 5]")
                    && line.contains("effect_owned_numeric_return_slots=[10]")
                    && line.contains("effective_storeback_slots=[4, 10]")
                    && line.contains("dropped_untouched_nonnumeric_slots=[9]")
            }),
            "bundle control must publish the reduced two-string packet:\n{stderr}"
        );
        assert!(
            stderr.lines().any(|line| {
                line.contains("[dynamic-call-mixed-payload-abi-compile-witness]")
                    && line.contains("status=compiled-admissible")
                    && line.contains("payload_slots=[0, 4, 5, 10]")
                    && line.contains("string_payload_slots=[0, 5]")
                    && line.contains("contract_storeback_slots=Some([4, 10])")
                    && line.contains("deopt_sites=0")
            }),
            "bundle control must publish the effect-owned normal-return lane:\n{stderr}"
        );
        assert!(
            stderr.lines().any(|line| {
                line.contains("[osr-runtime-payload-typed-contract]")
                    && line.contains("tagged_vector_mouth_matches=true")
                    && line.contains("temporary_roots_installed=true")
                    && line.contains("executable=false")
            }),
            "bundle control must withhold tagged runtime invocation pending its direct dispatch contract:\n{stderr}"
        );
        let tagged_entry_fired = stderr.lines().any(|line| {
            line.contains("[osr-tagged-numeric-storeback-normal-return]")
                && line.contains("site=593")
                && line.contains("fired=true")
                && line.contains("execute_probe=true")
        });
        assert_eq!(
            tagged_entry_fired, tagged_direct_probe,
            "bundle control must make tagged direct-entry selection explicit:\n{stderr}"
        );
        if tagged_direct_probe {
            let timing = stderr
                .lines()
                .rev()
                .find(|line| {
                    line.contains("[osr-tagged-numeric-storeback-normal-return]")
                        && line.contains("site=593")
                        && line.contains("fired=true")
                })
                .expect("tagged direct-entry witness must publish a timing row");
            eprintln!("[bundle-tagged-normal-return-phase] {timing}");
        }
        return;
    }

    run_on_large_stack(|| {
        let rt = run_bundle_scan_source().expect("bundle control must complete");
        for (name, expected) in [
            ("bundleScanExports", 900.0),
            ("bundleScanFunctions", 900.0),
            ("bundleScanConstants", 900.0),
            ("bundleScanChecksum", 64_172_145.0),
        ] {
            assert_eq!(
                rt.global_get(name),
                Value::Number(expected),
                "bundle control must preserve the Node-observed {name} value"
            );
        }
    });
}
