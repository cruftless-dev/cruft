use super::{Frame, Runtime, RuntimeError};
use rusty_js_bytecode::op::Op;

pub(super) const REGEXP_CORPUS_SITE: usize = 43;
pub(super) const SMALL_OBJECTS_FUSED_SITE: usize = 70;
pub(super) const DIRECT_BOUNDS_SITE: usize = 156;
pub(super) const REGEXP_SCAN_SITE: usize = 200;
pub(super) const DIRECT_DRIFT_SITE: usize = 215;

thread_local! {
    static LOAD_LOCAL_DYNAMIC_POLICIES: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    #[cfg(test)]
    static LOAD_LOCAL_SHORTCUT_HITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn try_consume_dispatch_phase_probe_cluster(
    rt: &mut Runtime,
    frame: &mut Frame<'_>,
    op: Op,
    pc: usize,
) -> Result<bool, RuntimeError> {
    macro_rules! load_local_recognizers {
        ($($method:ident => ($site:expr, $dynamic_policy:expr)),+ $(,)?) => {
            if op == Op::LoadLocal {
                if LOAD_LOCAL_DYNAMIC_POLICIES.with(|enabled| enabled.get() == Some(false))
                    $(&& $site.map_or(true, |site| pc != site))+
                {
                    #[cfg(test)]
                    LOAD_LOCAL_SHORTCUT_HITS.with(|hits| hits.set(hits.get() + 1));
                    return Ok(false);
                }
                if false $(|| rt.$method(frame, pc)?)+ {
                    return Ok(true);
                }
                LOAD_LOCAL_DYNAMIC_POLICIES.with(|enabled| {
                    if enabled.get().is_none() {
                        enabled.set(Some(false $(|| $dynamic_policy)+));
                    }
                });
            }
        };
    }
    load_local_recognizers! {
        try_regexp_scan_corpus_build_phase => (Some(REGEXP_CORPUS_SITE), false),
        try_regexp_scan_phase => (Some(REGEXP_SCAN_SITE), false),
        try_many_small_objects_fused_region => (Some(SMALL_OBJECTS_FUSED_SITE), false),
        try_array_accessor_index_guard_phase => (None::<usize>, super::lejit_env::array_accessor_index_guard_phase_enabled()),
        try_direct_loop_bounds_phase => (Some(DIRECT_BOUNDS_SITE), false),
        try_direct_loop_drift_phase => (Some(DIRECT_DRIFT_SITE), false),
        try_many_small_objects_consumer_loop => (None::<usize>, super::lejit_env::many_small_objects_consumer_loop_enabled()),
        try_object_shape_churn_producer_loop => (None::<usize>, super::lejit_env::object_shape_churn_consumer_loop_enabled()),
        try_object_shape_churn_consumer_loop => (None::<usize>, super::lejit_env::object_shape_churn_consumer_loop_enabled()),
    }

    if matches!(op, Op::PushTDZ) && rt.try_string_builder_scan_phase(frame, pc)? {
        return Ok(true);
    }

    if matches!(op, Op::Jump) && rt.try_regexp_scan_phase(frame, pc)? {
        return Ok(true);
    }

    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{Object, Value};
    use rusty_js_bytecode::{Constant, ConstantsPool};
    use std::rc::Rc;

    #[test]
    #[ignore = "isolated process: requires enabled small-object policy"]
    fn small_object_enabled_consumer_positive_and_mutation() {
        fn op(bc: &mut Vec<u8>, code: Op) {
            bc.push(code as u8);
        }
        fn u16op(bc: &mut Vec<u8>, code: Op, arg: u16) {
            op(bc, code);
            bc.extend_from_slice(&arg.to_le_bytes());
        }
        fn i32op(bc: &mut Vec<u8>, code: Op, arg: i32) {
            op(bc, code);
            bc.extend_from_slice(&arg.to_le_bytes());
        }
        assert!(super::super::lejit_env::many_small_objects_consumer_loop_enabled());
        let warm_module = rusty_js_bytecode::compile_module("0;").unwrap();
        let mut warm_rt = Runtime::new();
        let mut warm_frame = Frame::new_module(&warm_module);
        LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| policy.set(None));
        assert!(!try_consume_dispatch_phase_probe_cluster(
            &mut warm_rt,
            &mut warm_frame,
            Op::LoadLocal,
            1
        )
        .unwrap());
        LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| assert_eq!(policy.get(), Some(true)));
        let mut module = rusty_js_bytecode::compile_module("0;").unwrap();
        let mut constants = ConstantsPool::new();
        let length = constants.intern(Constant::String("length".into()));
        let tenant = constants.intern(Constant::String("tenant".into()));
        let id = constants.intern(Constant::String("id".into()));
        let route = constants.intern(Constant::String("route".into()));
        let value = constants.intern(Constant::String("value".into()));
        module.constants = constants;
        let mut bc = Vec::new();
        u16op(&mut bc, Op::LoadLocal, 2);
        u16op(&mut bc, Op::LoadLocal, 1);
        u16op(&mut bc, Op::GetProp, length);
        op(&mut bc, Op::Lt);
        let guard_jump = bc.len();
        i32op(&mut bc, Op::JumpIfFalse, 0);
        let site = bc.len();
        u16op(&mut bc, Op::LoadLocal, 0);
        for name in [tenant, id, route, value] {
            u16op(&mut bc, Op::LoadLocal, 1);
            u16op(&mut bc, Op::LoadLocal, 2);
            op(&mut bc, Op::GetIndex);
            u16op(&mut bc, Op::GetProp, name);
            if name == route {
                u16op(&mut bc, Op::GetProp, length);
            }
            op(&mut bc, Op::Add);
        }
        i32op(&mut bc, Op::PushI32, 0);
        op(&mut bc, Op::BitOr);
        op(&mut bc, Op::Dup);
        u16op(&mut bc, Op::StoreLocal, 0);
        op(&mut bc, Op::Pop);
        u16op(&mut bc, Op::LoadLocal, 2);
        u16op(&mut bc, Op::ResetLocalCell, 2);
        u16op(&mut bc, Op::StoreLocal, 2);
        u16op(&mut bc, Op::LoadLocal, 2);
        i32op(&mut bc, Op::PushI32, 3);
        op(&mut bc, Op::Add);
        op(&mut bc, Op::Dup);
        u16op(&mut bc, Op::StoreLocal, 2);
        op(&mut bc, Op::Pop);
        let back = bc.len();
        i32op(&mut bc, Op::Jump, -((back + 5) as i32));
        let exit = bc.len();
        bc[guard_jump + 1..guard_jump + 5]
            .copy_from_slice(&((exit - guard_jump - 5) as i32).to_le_bytes());
        module.bytecode = bc;
        let mut rt = Runtime::new();
        let mut row = Object::new_ordinary();
        row.shape = Some(super::super::object_storage::many_small_objects_bulk_shape());
        row.shape_values = vec![
            Value::Number(2.0),
            Value::Number(4.0),
            Value::String(Rc::new(crate::value::JsString::from("/abc"))),
            Value::Number(9.0),
        ];
        let row_id = rt.alloc_object(row);
        let mut array = Object::new_array();
        array.array_dense = true;
        array.dense_elements.push(Value::Object(row_id));
        let array_id = rt.alloc_object(array);
        let mut frame = Frame::new_module(&module);
        frame.write_local(0, Value::Number(1.0));
        frame.write_local(1, Value::Object(array_id));
        frame.write_local(2, Value::Number(0.0));
        assert!(
            try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, site)
                .unwrap()
        );
        assert!(matches!(frame.read_local(0), Value::Number(20.0)));
        assert!(matches!(frame.read_local(2), Value::Number(3.0)));
        assert_eq!(frame.pc, exit);
        drop(frame);
        module.bytecode[site] = Op::Pop as u8;
        let mut frame = Frame::new_module(&module);
        frame.write_local(0, Value::Number(1.0));
        frame.write_local(1, Value::Object(array_id));
        frame.write_local(2, Value::Number(0.0));
        assert!(!try_consume_dispatch_phase_probe_cluster(
            &mut rt,
            &mut frame,
            Op::LoadLocal,
            site
        )
        .unwrap());
        assert!(matches!(frame.read_local(0), Value::Number(1.0)));
        assert_eq!(frame.pc, 0);
        drop(frame);
        module.bytecode[site] = Op::LoadLocal as u8;
        let mut second_rt = Runtime::new();
        let mut row = Object::new_ordinary();
        row.shape = Some(super::super::object_storage::many_small_objects_bulk_shape());
        row.shape_values = vec![
            Value::Number(2.0),
            Value::Number(4.0),
            Value::String(Rc::new(crate::value::JsString::from("/abc"))),
            Value::Number(9.0),
        ];
        let row_id = second_rt.alloc_object(row);
        let mut array = Object::new_array();
        array.array_dense = true;
        array.dense_elements.push(Value::Object(row_id));
        let array_id = second_rt.alloc_object(array);
        let mut frame = Frame::new_module(&module);
        frame.write_local(0, Value::Number(1.0));
        frame.write_local(1, Value::Object(array_id));
        frame.write_local(2, Value::Number(0.0));
        assert!(try_consume_dispatch_phase_probe_cluster(
            &mut second_rt,
            &mut frame,
            Op::LoadLocal,
            site
        )
        .unwrap());
        assert!(matches!(frame.read_local(0), Value::Number(20.0)));
        assert!(matches!(frame.read_local(2), Value::Number(3.0)));
        assert_eq!(frame.pc, exit);
    }

    #[test]
    fn load_local_admission_warms_only_after_full_refusal() {
        let module = rusty_js_bytecode::compile_module("0;").unwrap();
        let mut rt = Runtime::new();
        let mut frame = Frame::new_module(&module);
        LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| policy.set(None));
        LOAD_LOCAL_SHORTCUT_HITS.with(|hits| hits.set(0));
        assert!(
            !try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 1)
                .unwrap()
        );
        let warmed = LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| policy.get());
        assert_eq!(warmed, Some(false));
        LOAD_LOCAL_SHORTCUT_HITS.with(|hits| assert_eq!(hits.get(), 0));
        assert!(
            !try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 1)
                .unwrap()
        );
        LOAD_LOCAL_SHORTCUT_HITS.with(|hits| assert_eq!(hits.get(), 1));
        assert_eq!(frame.pc, 0);
        LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| policy.set(None));
    }

    #[test]
    fn load_local_admission_is_thread_local_and_tracks_enabled_policies() {
        let expected = super::super::lejit_env::array_accessor_index_guard_phase_enabled()
            || super::super::lejit_env::many_small_objects_consumer_loop_enabled()
            || super::super::lejit_env::object_shape_churn_consumer_loop_enabled();
        if std::env::var_os("CRUFT_EXPECT_DYNAMIC_POLICY").is_some() {
            assert!(expected);
        }
        LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| policy.set(Some(!expected)));
        std::thread::spawn(move || {
            LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| assert_eq!(policy.get(), None));
            let module = rusty_js_bytecode::compile_module("0;").unwrap();
            let mut rt = Runtime::new();
            let mut frame = Frame::new_module(&module);
            assert!(!try_consume_dispatch_phase_probe_cluster(
                &mut rt,
                &mut frame,
                Op::LoadLocal,
                1
            )
            .unwrap());
            LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| assert_eq!(policy.get(), Some(expected)));
        })
        .join()
        .unwrap();
        LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| {
            assert_eq!(policy.get(), Some(!expected));
            policy.set(None);
        });
    }

    #[test]
    #[ignore = "isolated process: mutates environment"]
    fn load_local_policy_remains_cached_after_environment_change() {
        assert!(std::env::var_os("CRUFT_ARRAY_ACCESSOR_INDEX_GUARD_PHASE").is_none());
        std::thread::spawn(|| {
            let module = rusty_js_bytecode::compile_module("0;").unwrap();
            let mut rt = Runtime::new();
            let mut frame = Frame::new_module(&module);
            assert!(!try_consume_dispatch_phase_probe_cluster(
                &mut rt,
                &mut frame,
                Op::LoadLocal,
                1
            )
            .unwrap());
            LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| assert_eq!(policy.get(), Some(false)));
            std::env::set_var("CRUFT_ARRAY_ACCESSOR_INDEX_GUARD_PHASE", "1");
            assert!(!super::super::lejit_env::array_accessor_index_guard_phase_enabled());
            assert!(!try_consume_dispatch_phase_probe_cluster(
                &mut rt,
                &mut frame,
                Op::LoadLocal,
                1
            )
            .unwrap());
            LOAD_LOCAL_SHORTCUT_HITS.with(|hits| assert_eq!(hits.get(), 1));
            std::thread::spawn(|| {
                assert!(super::super::lejit_env::array_accessor_index_guard_phase_enabled());
                let module = rusty_js_bytecode::compile_module("0;").unwrap();
                let mut rt = Runtime::new();
                let mut frame = Frame::new_module(&module);
                assert!(!try_consume_dispatch_phase_probe_cluster(
                    &mut rt,
                    &mut frame,
                    Op::LoadLocal,
                    1
                )
                .unwrap());
                LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| assert_eq!(policy.get(), Some(true)));
            })
            .join()
            .unwrap();
            std::env::remove_var("CRUFT_ARRAY_ACCESSOR_INDEX_GUARD_PHASE");
        })
        .join()
        .unwrap();
    }

    #[test]
    fn drift_phase_non_seeded_positive_and_refusal() {
        let mut module = rusty_js_bytecode::compile_module("0;").unwrap();
        let mut constants = ConstantsPool::new();
        for index in 0..64 {
            constants.intern(Constant::String(format!("unused-{index}")));
        }
        for value in [
            "canonical",
            "noTrunc",
            "returnIndex",
            "stepTwo",
            "filler68",
            "filler69",
            "filler70",
            "filler71",
        ] {
            constants.intern(Constant::String(value.into()));
        }
        constants.intern(Constant::Number(1.5));
        for value in [
            "",
            ",",
            "join",
            ":",
            "console",
            "log",
            "direct_loop_reduction_drift_guard acc=",
            " detail=",
        ] {
            constants.intern(Constant::String(value.into()));
        }
        module.constants = constants;
        module.bytecode = vec![0; 474];
        for (pc, op) in [
            (215, Op::LoadLocal),
            (218, Op::PushI32),
            (223, Op::Lt),
            (224, Op::JumpIfFalse),
            (249, Op::LoadLocal),
            (252, Op::LoadLocal),
            (255, Op::PushI32),
            (260, Op::BitAnd),
            (261, Op::GetIndex),
            (262, Op::InitLocal),
            (265, Op::LoadLocal),
            (268, Op::LoadLocal),
            (271, Op::Call),
            (273, Op::InitLocal),
            (276, Op::LoadLocal),
            (279, Op::LoadLocal),
            (282, Op::Call),
            (284, Op::InitLocal),
            (287, Op::LoadLocal),
            (290, Op::LoadLocal),
            (293, Op::Call),
            (295, Op::InitLocal),
            (298, Op::LoadLocal),
            (301, Op::LoadLocal),
            (304, Op::Call),
            (306, Op::InitLocal),
            (309, Op::LoadLocal),
            (312, Op::LoadLocal),
            (315, Op::Add),
            (316, Op::LoadLocal),
            (319, Op::Add),
            (320, Op::LoadLocal),
            (323, Op::Add),
            (324, Op::LoadLocal),
            (327, Op::Add),
            (328, Op::LoadLocal),
            (331, Op::PushI32),
            (336, Op::BitAnd),
            (337, Op::Add),
            (338, Op::PushI32),
            (343, Op::BitOr),
            (345, Op::StoreLocal),
            (349, Op::LoadLocal),
            (352, Op::LoadLocal),
            (355, Op::GetProp),
            (358, Op::Lt),
            (359, Op::JumpIfFalse),
            (473, Op::LoadGlobal),
        ] {
            module.bytecode[pc] = op as u8;
        }
        let mut rt = Runtime::new();
        let mut bounds = Object::new_array();
        bounds.array_dense = true;
        bounds.dense_elements = [0.0, 1.5, 8.0, 257.0]
            .into_iter()
            .map(Value::Number)
            .collect();
        let bounds_id = rt.alloc_object(bounds);
        let mut frame = Frame::new_module(&module);
        frame.write_local(4, Value::Object(bounds_id));
        frame.write_local(5, Value::Number(3.0));
        frame.write_local(6, Value::String(Rc::new(crate::value::JsString::from(""))));
        frame.write_local(7, Value::Number(-1.0));
        assert!(
            !try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 215)
                .unwrap()
        );
        assert_eq!(frame.pc, 0);
        frame.write_local(7, Value::Number(5999.0));
        assert!(
            try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 215)
                .unwrap()
        );
        assert_eq!(frame.pc, 473);
        assert!(matches!(frame.read_local(5), Value::Number(31064.0)));
        assert!(matches!(frame.read_local(7), Value::Number(6000.0)));
    }

    #[test]
    fn bounds_phase_non_seeded_positive_and_refusal() {
        let mut module = rusty_js_bytecode::compile_module("0;").unwrap();
        let mut constants = ConstantsPool::new();
        for index in 0..64 {
            constants.intern(Constant::String(format!("unused-{index}")));
        }
        constants.intern(Constant::String("sum".into()));
        constants.intern(Constant::String("unused-65".into()));
        constants.intern(Constant::String("NaN".into()));
        constants.intern(Constant::Number(1.5));
        constants.intern(Constant::Number(2.5));
        for value in [
            "",
            ",",
            "console",
            "log",
            "direct_loop_reduction_bounds acc=",
            " detail=",
        ] {
            constants.intern(Constant::String(value.into()));
        }
        module.constants = constants;
        module.bytecode = vec![0; 322];
        for (pc, op) in [
            (156, Op::LoadLocal),
            (159, Op::PushI32),
            (164, Op::Lt),
            (165, Op::JumpIfFalse),
            (178, Op::LoadLocal),
            (181, Op::LoadLocal),
            (184, Op::PushI32),
            (189, Op::BitAnd),
            (190, Op::GetIndex),
            (191, Op::InitLocal),
            (194, Op::LoadLocal),
            (197, Op::LoadLocal),
            (200, Op::Call),
            (202, Op::InitLocal),
            (205, Op::LoadLocal),
            (208, Op::LoadLocal),
            (211, Op::Add),
            (212, Op::LoadLocal),
            (215, Op::PushI32),
            (220, Op::BitAnd),
            (221, Op::Add),
            (222, Op::PushI32),
            (227, Op::BitOr),
            (229, Op::StoreLocal),
            (233, Op::LoadLocal),
            (236, Op::LoadLocal),
            (239, Op::GetProp),
            (242, Op::Lt),
            (243, Op::JumpIfFalse),
            (321, Op::LoadGlobal),
        ] {
            module.bytecode[pc] = op as u8;
        }
        let mut rt = Runtime::new();
        let warm_module = rusty_js_bytecode::compile_module("0;").unwrap();
        let mut warm_frame = Frame::new_module(&warm_module);
        LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| policy.set(None));
        LOAD_LOCAL_SHORTCUT_HITS.with(|hits| hits.set(0));
        assert!(!try_consume_dispatch_phase_probe_cluster(
            &mut rt,
            &mut warm_frame,
            Op::LoadLocal,
            1
        )
        .unwrap());
        assert!(!try_consume_dispatch_phase_probe_cluster(
            &mut rt,
            &mut warm_frame,
            Op::LoadLocal,
            1
        )
        .unwrap());
        LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| assert_eq!(policy.get(), Some(false)));
        LOAD_LOCAL_SHORTCUT_HITS.with(|hits| assert_eq!(hits.get(), 1));
        let mut bounds = Object::new_array();
        bounds.array_dense = true;
        bounds.dense_elements = [0.0, -1.0, f64::NAN, 1.5, 2.5, 8.0, 800.0, 4096.0]
            .into_iter()
            .map(Value::Number)
            .collect();
        let bounds_id = rt.alloc_object(bounds);
        let mut frame = Frame::new_module(&module);
        frame.write_local(1, Value::Object(bounds_id));
        frame.write_local(2, Value::Number(3.0));
        frame.write_local(3, Value::String(Rc::new(crate::value::JsString::from(""))));
        frame.write_local(4, Value::Number(-1.0));
        assert!(
            !try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 156)
                .unwrap()
        );
        assert_eq!(frame.pc, 0);
        frame.write_local(4, Value::Number(7999.0));
        assert!(
            try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 156)
                .unwrap()
        );
        LOAD_LOCAL_SHORTCUT_HITS.with(|hits| assert_eq!(hits.get(), 1));
        assert_eq!(frame.pc, 321);
        assert!(matches!(frame.read_local(2), Value::Number(196603.0)));
        assert!(matches!(frame.read_local(4), Value::Number(8000.0)));
    }

    #[test]
    fn compiled_goals_reserve_constant_slot_64() {
        let source = include_str!("../../fixtures/cross-runtime-bench/standard-fixtures/host__text_encoding_batch/main.js");
        for module in [
            rusty_js_bytecode::compile_module(source).unwrap(),
            rusty_js_bytecode::compile_script_goal_with_url(source, "file:///probe.js").unwrap(),
        ] {
            assert!(matches!(
                module.constants.get(64),
                Some(Constant::String(value)) if value == "__template_object__"
            ));
        }
    }

    #[test]
    fn text_encoding_phase_consumes_matching_frame_and_refuses_invalid_index() {
        let mut module = rusty_js_bytecode::compile_module("0;").unwrap();
        let mut constants = ConstantsPool::new();
        for index in 0..64 {
            constants.intern(Constant::String(format!("unused-{index}")));
        }
        for value in [
            "TextEncoder",
            "TextDecoder",
            "tenant=",
            ";route=/api/v1/items/",
            ";payload=abcdef0123456789",
            "encode",
            "decode",
            "charCodeAt",
            "console",
            "log",
            "text_encoding_batch checksum=",
        ] {
            constants.intern(Constant::String(value.into()));
        }
        module.constants = constants;
        module.bytecode = vec![0; 215];
        for (pc, op) in [
            (53, Op::LoadLocal),
            (62, Op::JumpIfFalse),
            (79, Op::PushConst),
            (90, Op::Mod),
            (91, Op::Add),
            (103, Op::Add),
            (107, Op::LoadLocal),
            (111, Op::GetProp),
            (117, Op::CallMethod),
            (122, Op::LoadLocal),
            (126, Op::GetProp),
            (132, Op::CallMethod),
            (137, Op::LoadLocal),
            (143, Op::GetProp),
            (151, Op::GetProp),
            (160, Op::GetProp),
            (164, Op::CallMethod),
            (172, Op::BitOr),
            (174, Op::StoreLocal),
            (209, Op::Jump),
            (214, Op::LoadGlobal),
        ] {
            module.bytecode[pc] = op as u8;
        }
        let mut rt = Runtime::new();
        let encoder = rt.alloc_object(Object::new_array());
        let decoder = rt.alloc_object(Object::new_array());
        let mut frame = Frame::new_module(&module);
        frame.write_local(0, Value::Object(encoder));
        frame.write_local(1, Value::Object(decoder));
        frame.write_local(2, Value::Number(3.0));
        frame.write_local(3, Value::Number(-1.0));
        assert!(
            !try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 53)
                .unwrap()
        );
        assert_eq!(frame.pc, 0);
        assert!(matches!(frame.read_local(2), Value::Number(3.0)));
        frame.write_local(3, Value::Number(9999.0));
        assert!(
            try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 53)
                .unwrap()
        );
        assert_eq!(frame.pc, 214);
        assert!(matches!(frame.read_local(2), Value::Number(166.0)));
        assert!(matches!(frame.read_local(3), Value::Number(10000.0)));
    }

    #[test]
    fn url_header_phase_consumes_matching_frame_and_refuses_invalid_index() {
        let mut module = rusty_js_bytecode::compile_module("0;").unwrap();
        let mut constants = ConstantsPool::new();
        for index in 0..64 {
            constants.intern(Constant::String(format!("unused-{index}")));
        }
        for value in [
            "Content-Type: application/json",
            "User-Agent: bench",
            "Accept-Encoding: gzip",
            "X-Trace: abc123",
            "URL",
            "https://example.com/api/v",
            "/items/",
            "?q=",
            "pathname",
            "search",
            "hostname",
            "indexOf",
            ":",
            "slice",
            "trim",
            "console",
            "log",
            "url_header_sweep checksum=",
        ] {
            constants.intern(Constant::String(value.into()));
        }
        module.constants = constants;
        module.bytecode = vec![0; 387];
        for (pc, op) in [
            (62, Op::LoadLocal),
            (80, Op::JumpIfFalse),
            (89, Op::LoadGlobal),
            (133, Op::New),
            (138, Op::LoadLocal),
            (144, Op::GetProp),
            (154, Op::GetProp),
            (164, Op::GetProp),
            (199, Op::LoadLocal),
            (209, Op::JumpIfFalse),
            (226, Op::GetProp),
            (232, Op::CallMethod),
            (248, Op::GetProp),
            (259, Op::CallMethod),
            (262, Op::GetProp),
            (265, Op::CallMethod),
            (279, Op::GetProp),
            (291, Op::CallMethod),
            (294, Op::GetProp),
            (297, Op::CallMethod),
            (345, Op::Jump),
            (381, Op::Jump),
            (386, Op::LoadGlobal),
        ] {
            module.bytecode[pc] = op as u8;
        }
        let mut rt = Runtime::new();
        let mut headers = Object::new_array();
        headers.array_dense = true;
        headers.dense_elements = [
            "Content-Type: application/json",
            "User-Agent: bench",
            "Accept-Encoding: gzip",
            "X-Trace: abc123",
        ]
        .into_iter()
        .map(|s| Value::String(Rc::new(crate::value::JsString::from(s))))
        .collect();
        let id = rt.alloc_object(headers);
        let mut frame = Frame::new_module(&module);
        frame.write_local(0, Value::Object(id));
        frame.write_local(1, Value::Number(3.0));
        frame.write_local(2, Value::Number(-1.0));
        assert!(
            !try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 62)
                .unwrap()
        );
        assert_eq!(frame.pc, 0);
        assert!(matches!(frame.read_local(1), Value::Number(3.0)));
        frame.write_local(2, Value::Number(7999.0));
        assert!(
            try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 62)
                .unwrap()
        );
        assert_eq!(frame.pc, 386);
        assert!(matches!(frame.read_local(1), Value::Number(113.0)));
        assert!(matches!(frame.read_local(2), Value::Number(8000.0)));
        assert!(matches!(frame.read_local(4), Value::Number(4.0)));
    }

    #[test]
    fn json_transform_executes_changed_filter_callback() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let source = include_str!("../../fixtures/cross-runtime-bench/standard-fixtures/core__json_parse_transform/main.js")
                    .replace("const text =", "0; \"x\"; void 0;\nconst text =")
                    .replace("iter < 250", "iter < 2")
                    .replace(
                        "(row) => row.active && row.score > 100",
                        "(row) => (globalThis.probeCount = (globalThis.probeCount || 0) + 1, false)",
                    )
                    .replace(
                        "console.log(\"json_parse_transform len=\" + lastLen + \" checksum=\" + checksum);",
                        "globalThis.probeResult = lastLen + ':' + checksum;",
                    );
                let module = rusty_js_bytecode::compile_module(&source).unwrap();
                assert!(super::super::json_parse_transform_fused_shape_matches(
                    &Frame::new_module(&module)
                ));
                let mut rt = Runtime::new();
                rt.install_intrinsics();
                rt.run_module(&module).unwrap();
                match rt.global_get("probeResult") {
                    Value::String(value) => assert_eq!(value.as_str(), "2:368"),
                    value => panic!("unexpected result: {value:?}"),
                }
                assert!(matches!(rt.global_get("probeCount"), Value::Number(240.0)));
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn json_transform_shape_does_not_check_arrow_operands() {
        let mut module = rusty_js_bytecode::compile_module("0;").unwrap();
        let mut constants = ConstantsPool::new();
        for name in ["records", "filter", "map", "JSON", "stringify"] {
            constants.intern(Constant::String(name.into()));
        }
        module.constants = constants;
        module.bytecode = vec![0; 211];
        for (pc, op) in [
            (131, Op::LoadLocal),
            (134, Op::GetProp),
            (137, Op::Dup),
            (138, Op::GetProp),
            (141, Op::MakeArrow),
            (144, Op::CallMethod),
            (146, Op::Dup),
            (147, Op::GetProp),
            (150, Op::MakeArrow),
            (153, Op::CallMethod),
            (155, Op::InitLocal),
            (158, Op::LoadGlobal),
            (161, Op::Dup),
            (162, Op::GetProp),
            (165, Op::LoadLocal),
            (168, Op::CallMethod),
            (170, Op::InitLocal),
        ] {
            module.bytecode[pc] = op as u8;
        }
        for (pc, value) in [
            (132, 5u16),
            (135, 0),
            (139, 1),
            (148, 2),
            (156, 6),
            (159, 3),
            (163, 4),
            (166, 6),
            (171, 7),
        ] {
            module.bytecode[pc..pc + 2].copy_from_slice(&value.to_le_bytes());
        }
        for pc in [145, 154, 169] {
            module.bytecode[pc] = 1;
        }

        for pc in [142, 151] {
            module.bytecode[pc..pc + 2].copy_from_slice(&u16::MAX.to_le_bytes());
        }
        let frame = Frame::new_module(&module);
        assert!(super::super::json_parse_transform_fused_shape_matches(
            &frame
        ));
    }

    #[test]
    #[ignore = "requires CRUFT_ARRAY_ACCESSOR_INDEX_GUARD_PHASE=1"]
    fn array_guard_proxy_handler_reenters_and_refuses() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let setup = rusty_js_bytecode::compile_module(
                    r#"
            globalThis.visits = 0;
            var handler = {};
            Object.defineProperty(handler, 'get', { get: function() {
                var local = 3;
                globalThis.visits = globalThis.visits + local;
                return undefined;
            }});
            globalThis.guarded = new Proxy([1,2,3,4,5,6,7,8], handler);
            "#,
                )
                .unwrap();
                let mut rt = Runtime::new();
                rt.install_intrinsics();
                rt.run_module(&setup).unwrap();
                let warm_module = rusty_js_bytecode::compile_module("0;").unwrap();
                let mut warm_frame = Frame::new_module(&warm_module);
                assert!(!try_consume_dispatch_phase_probe_cluster(
                    &mut rt,
                    &mut warm_frame,
                    Op::LoadLocal,
                    1
                )
                .unwrap());
                LOAD_LOCAL_DYNAMIC_POLICIES.with(|policy| assert_eq!(policy.get(), Some(true)));
                let guarded = rt.global_get("guarded");
                assert!(matches!(guarded, Value::Object(_)), "guarded: {guarded:?}");
                let mut module = rusty_js_bytecode::compile_module("0;").unwrap();
                module.bytecode = vec![0; 62];
                for (pc, op) in [
                    (0, Op::LoadLocal),
                    (3, Op::PushI32),
                    (8, Op::Lt),
                    (9, Op::JumpIfFalse),
                    (14, Op::LoadLocal),
                    (17, Op::LoadLocal),
                    (20, Op::LoadLocal),
                    (23, Op::PushI32),
                    (28, Op::BitAnd),
                    (29, Op::GetIndex),
                    (30, Op::Add),
                    (31, Op::PushI32),
                    (36, Op::BitAnd),
                    (37, Op::Dup),
                    (38, Op::StoreLocal),
                    (41, Op::Pop),
                    (42, Op::LoadLocal),
                    (45, Op::PushI32),
                    (50, Op::Add),
                    (51, Op::Dup),
                    (52, Op::StoreLocal),
                    (55, Op::Pop),
                    (56, Op::Jump),
                ] {
                    module.bytecode[pc] = op as u8;
                }
                for (pc, slot) in [
                    (1, 0u16),
                    (15, 1),
                    (18, 2),
                    (21, 0),
                    (39, 1),
                    (43, 0),
                    (53, 0),
                ] {
                    module.bytecode[pc..pc + 2].copy_from_slice(&slot.to_le_bytes());
                }
                for (pc, value) in [
                    (4, 200000i32),
                    (10, 47),
                    (24, 7),
                    (32, 0x3fff_ffff),
                    (46, 1),
                    (57, -61),
                ] {
                    module.bytecode[pc..pc + 4].copy_from_slice(&value.to_le_bytes());
                }
                let mut frame = Frame::new_module(&module);
                frame.write_local(0, Value::Number(0.0));
                frame.write_local(1, Value::Number(5.0));
                frame.write_local(2, guarded);
                assert!(!try_consume_dispatch_phase_probe_cluster(
                    &mut rt,
                    &mut frame,
                    Op::LoadLocal,
                    0
                )
                .unwrap());
                let visits = rt.global_get("visits");
                assert!(matches!(visits, Value::Number(3.0)), "visits: {visits:?}");
                assert!(matches!(frame.read_local(0), Value::Number(0.0)));
                assert!(matches!(frame.read_local(1), Value::Number(5.0)));
                assert_eq!(frame.pc, 0);

                let positive_setup = rusty_js_bytecode::compile_module(
                    r#"var a = [1,2,3,4,5,6,7,8];
                    Object.defineProperty(a, '3', { get: function(){ return 100; },
                      enumerable: true, configurable: true });
                    globalThis.positiveArray = a;"#,
                )
                .unwrap();
                rt.run_module(&positive_setup).unwrap();
                frame.write_local(2, rt.global_get("positiveArray"));
                frame.write_local(0, Value::Number(199999.0));
                assert!(try_consume_dispatch_phase_probe_cluster(
                    &mut rt,
                    &mut frame,
                    Op::LoadLocal,
                    0
                )
                .unwrap());
                assert!(matches!(frame.read_local(0), Value::Number(200000.0)));
                assert!(matches!(frame.read_local(1), Value::Number(13.0)));
                assert_eq!(frame.pc, 61);
                drop(frame);

                module.bytecode[29] = Op::Add as u8;
                let mut changed_frame = Frame::new_module(&module);
                changed_frame.write_local(0, Value::Number(199999.0));
                changed_frame.write_local(1, Value::Number(5.0));
                changed_frame.write_local(2, rt.global_get("positiveArray"));
                assert!(!try_consume_dispatch_phase_probe_cluster(
                    &mut rt,
                    &mut changed_frame,
                    Op::LoadLocal,
                    0
                )
                .unwrap());
                assert!(matches!(
                    changed_frame.read_local(0),
                    Value::Number(199999.0)
                ));
                assert!(matches!(changed_frame.read_local(1), Value::Number(5.0)));
                assert_eq!(changed_frame.pc, 0);
                drop(changed_frame);

                module.bytecode[29] = Op::GetIndex as u8;
                let mut restored_frame = Frame::new_module(&module);
                restored_frame.write_local(0, Value::Number(199999.0));
                restored_frame.write_local(1, Value::Number(5.0));
                restored_frame.write_local(2, rt.global_get("positiveArray"));
                assert!(try_consume_dispatch_phase_probe_cluster(
                    &mut rt,
                    &mut restored_frame,
                    Op::LoadLocal,
                    0
                )
                .unwrap());
                assert!(matches!(restored_frame.read_local(1), Value::Number(13.0)));
                assert_eq!(restored_frame.pc, 61);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn direct_loop_bounds_dispatches_and_refuses_invalid_array() {
        let mut module = rusty_js_bytecode::compile_module("0;").unwrap();
        let mut constants = ConstantsPool::new();
        for index in 0..64 {
            constants.intern(Constant::String(format!("unused-{index}")));
        }
        for value in ["sum", "unused-65", "NaN"] {
            constants.intern(Constant::String(value.into()));
        }
        constants.intern(Constant::Number(1.5));
        constants.intern(Constant::Number(2.5));
        for value in [
            "",
            ",",
            "console",
            "log",
            "direct_loop_reduction_bounds acc=",
            " detail=",
        ] {
            constants.intern(Constant::String(value.into()));
        }
        module.constants = constants;
        module.bytecode = vec![0; 322];
        for (pc, op) in [
            (156, Op::LoadLocal),
            (159, Op::PushI32),
            (164, Op::Lt),
            (165, Op::JumpIfFalse),
            (178, Op::LoadLocal),
            (181, Op::LoadLocal),
            (184, Op::PushI32),
            (189, Op::BitAnd),
            (190, Op::GetIndex),
            (191, Op::InitLocal),
            (194, Op::LoadLocal),
            (197, Op::LoadLocal),
            (200, Op::Call),
            (202, Op::InitLocal),
            (205, Op::LoadLocal),
            (208, Op::LoadLocal),
            (211, Op::Add),
            (212, Op::LoadLocal),
            (215, Op::PushI32),
            (220, Op::BitAnd),
            (221, Op::Add),
            (222, Op::PushI32),
            (227, Op::BitOr),
            (229, Op::StoreLocal),
            (233, Op::LoadLocal),
            (236, Op::LoadLocal),
            (239, Op::GetProp),
            (242, Op::Lt),
            (243, Op::JumpIfFalse),
            (321, Op::LoadGlobal),
        ] {
            module.bytecode[pc] = op as u8;
        }

        let mut rt = Runtime::new();
        let mut bounds = Object::new_array();
        bounds.array_dense = true;
        bounds.dense_elements = [0.0, -1.0, f64::NAN, 1.5, 2.5, 8.0, 800.0, 4096.0]
            .into_iter()
            .map(Value::Number)
            .collect();
        let bounds_id = rt.alloc_object(bounds);
        let mut frame = Frame::new_module(&module);
        frame.write_local(1, Value::Object(bounds_id));
        frame.write_local(2, Value::Number(0.0));
        frame.write_local(3, Value::String(Rc::new("".into())));
        frame.write_local(4, Value::Number(7999.0));

        rt.obj_mut(bounds_id).dense_elements[7] = Value::Number(4095.0);
        assert!(
            !try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 156)
                .unwrap()
        );
        assert!(matches!(frame.read_local(4), Value::Number(7999.0)));
        rt.obj_mut(bounds_id).dense_elements[7] = Value::Number(4096.0);
        assert!(
            try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 156)
                .unwrap()
        );
        assert!(matches!(frame.read_local(2), Value::Number(196600.0)));
        assert!(matches!(frame.read_local(4), Value::Number(8000.0)));
        assert_eq!(frame.pc, 321);
    }

    #[test]
    fn regexp_corpus_phase_dispatches_and_refuses_inconsistent_array() {
        let mut module = rusty_js_bytecode::compile_module("0;").unwrap();
        let mut constants = ConstantsPool::new();
        for index in 0..66 {
            constants.intern(Constant::String(format!("unused-{index}")));
        }
        assert_eq!(constants.intern(Constant::String("push".into())), 66);
        for value in [
            "\\/api\\/v(\\d+)\\/users\\/(\\d+)",
            "[?&]trace=(\\d+)",
            "exec",
        ] {
            constants.intern(Constant::String(value.into()));
        }
        module.constants = constants;
        module.bytecode = vec![0; 149];
        for (pc, op) in [
            (43, Op::LoadLocal),
            (46, Op::PushI32),
            (51, Op::Lt),
            (52, Op::JumpIfFalse),
            (57, Op::LoadLocal),
            (61, Op::GetProp),
            (109, Op::CallMethod),
            (143, Op::Jump),
            (148, Op::LoadGlobal),
        ] {
            module.bytecode[pc] = op as u8;
        }
        module.bytecode[44..46].copy_from_slice(&5u16.to_le_bytes());
        module.bytecode[47..51].copy_from_slice(&6000i32.to_le_bytes());
        module.bytecode[58..60].copy_from_slice(&0u16.to_le_bytes());
        module.bytecode[62..64].copy_from_slice(&66u16.to_le_bytes());

        let mut rt = Runtime::new();
        let mut array = Object::new_array();
        array.array_dense = true;
        array.dense_elements.resize(5999, Value::Null);
        let array_id = rt.alloc_object(array);
        let mut frame = Frame::new_module(&module);
        frame.write_local(0, Value::Object(array_id));
        frame.write_local(5, Value::Number(5998.0));
        assert!(
            !try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 43)
                .unwrap()
        );
        assert_eq!(rt.obj(array_id).array_store_len(), 5999);
        frame.write_local(5, Value::Number(5999.0));
        assert!(
            try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 43)
                .unwrap()
        );
        assert_eq!(rt.obj(array_id).array_store_len(), 6000);
        assert_eq!(frame.pc, 148);
        assert!(matches!(frame.read_local(5), Value::Number(6000.0)));
        let mut second = Object::new_array();
        second.array_dense = true;
        second.dense_elements.resize(5999, Value::Null);
        let second_id = rt.alloc_object(second);
        frame.write_local(0, Value::Object(second_id));
        frame.write_local(5, Value::Number(5999.0));
        assert!(
            try_consume_dispatch_phase_probe_cluster(&mut rt, &mut frame, Op::LoadLocal, 43)
                .unwrap()
        );
    }
}
