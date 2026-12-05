
use crate::compiler::{CompiledModule, FunctionProto};
use crate::constants::Constant;
use crate::op::*;

pub fn disassemble(m: &CompiledModule) -> String {
    let mut out = disassemble_bytecode(&m.bytecode, &m.constants);
    disassemble_nested_constants(&mut out, &m.constants, 0);
    out
}

pub fn disassemble_function_proto(proto: &FunctionProto) -> String {
    let mut out = disassemble_bytecode(&proto.bytecode, &proto.constants);
    disassemble_nested_constants(&mut out, &proto.constants, 0);
    out
}

fn disassemble_bytecode(bytecode: &[u8], constants: &crate::constants::ConstantsPool) -> String {
    let mut out = String::new();
    let mut off = 0;
    while off < bytecode.len() {
        let op_byte = bytecode[off];
        let op = match op_from_byte(op_byte) {
            Some(op) => op,
            None => {
                out.push_str(&format!("{:5}  <invalid 0x{:02X}>\n", off, op_byte));
                off += 1;
                continue;
            }
        };
        let opname = format!("{:?}", op);
        if op == Op::CallMethodThenInlineArrow {
            if let Some((payload, next)) =
                decode_call_method_then_inline_arrow_payload(bytecode, off + 1)
            {
                let captures = payload
                    .captures
                    .iter()
                    .map(|capture| {
                        let source = match capture.source {
                            LazyArrowCaptureSource::Local => "local",
                            LazyArrowCaptureSource::Upvalue => "upvalue",
                        };
                        format!("{}:{}", source, capture.slot)
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                out.push_str(&format!(
                    "{:5}  {} proto={} captures=[{}]\n",
                    off, opname, payload.proto_idx, captures
                ));
                off = next;
                continue;
            }
            out.push_str(&format!("{:5}  {} <truncated>\n", off, opname));
            break;
        }
        let osize = op.operand_size();
        let operand_str = match op {
            Op::LocalI32PredicateJump | Op::LocalI32PredicateJumpKeep => {
                let slot = decode_u16(bytecode, off + 1);
                let literal = decode_i32(bytecode, off + 3);
                let cmp = op_from_byte(bytecode[off + 7])
                    .map(|op| format!("{:?}", op))
                    .unwrap_or_else(|| format!("invalid({:#04x})", bytecode[off + 7]));
                let jump_off = off + 9;
                let disp_off = off + 10;
                let jump = op_from_byte(bytecode[jump_off])
                    .map(|op| format!("{:?}", op))
                    .unwrap_or_else(|| format!("invalid({:#04x})", bytecode[jump_off]));
                let disp = decode_i32(bytecode, disp_off);
                format!(
                    " local={} literal={} cmp={} jump={} disp={}",
                    slot, literal, cmp, jump, disp
                )
            }
            Op::IncLocalNoResultJump | Op::DecLocalNoResultJump => {
                let slot = decode_u16(bytecode, off + 1);
                let jump = op_from_byte(bytecode[off + 3])
                    .map(|op| format!("{:?}", op))
                    .unwrap_or_else(|| format!("invalid({:#04x})", bytecode[off + 3]));
                let disp = decode_i32(bytecode, off + 4);
                format!(" local={} jump={} disp={}", slot, jump, disp)
            }
            Op::LocalI32MaskInit => {
                let slot = decode_u16(bytecode, off + 1);
                let mul_rhs = decode_i32(bytecode, off + 3);
                let and_rhs = decode_i32(bytecode, off + 7);
                let init_slot = decode_u16(bytecode, off + 11);
                format!(
                    " local={} mul_rhs={} and_rhs={} init_local={}",
                    slot, mul_rhs, and_rhs, init_slot
                )
            }
            Op::LocalChecksumChainStore => {
                let acc_slot = decode_u16(bytecode, off + 1);
                let add_slot_1 = decode_u16(bytecode, off + 3);
                let add_slot_2 = decode_u16(bytecode, off + 5);
                let add_slot_3 = decode_u16(bytecode, off + 7);
                let ushr_rhs = decode_i32(bytecode, off + 9);
                let store_slot = decode_u16(bytecode, off + 13);
                format!(
                    " acc={} add1={} add2={} add3={} ushr_rhs={} store={}",
                    acc_slot, add_slot_1, add_slot_2, add_slot_3, ushr_rhs, store_slot
                )
            }
            Op::LocalRelationalJump => {
                let lhs_slot = decode_u16(bytecode, off + 1);
                let rhs_slot = decode_u16(bytecode, off + 3);
                let cmp = op_from_byte(bytecode[off + 5])
                    .map(|op| format!("{:?}", op))
                    .unwrap_or_else(|| format!("invalid({:#04x})", bytecode[off + 5]));
                let jump = op_from_byte(bytecode[off + 6])
                    .map(|op| format!("{:?}", op))
                    .unwrap_or_else(|| format!("invalid({:#04x})", bytecode[off + 6]));
                let disp = decode_i32(bytecode, off + 7);
                format!(
                    " lhs={} rhs={} cmp={} jump={} disp={}",
                    lhs_slot, rhs_slot, cmp, jump, disp
                )
            }
            Op::LocalI32AddStorePop | Op::LocalI32AddStorePopJump => {
                let slot = decode_u16(bytecode, off + 1);
                let rhs = decode_i32(bytecode, off + 3);
                let store_slot = decode_u16(bytecode, off + 7);
                if op == Op::LocalI32AddStorePopJump {
                    let jump = op_from_byte(bytecode[off + 14])
                        .map(|op| format!("{:?}", op))
                        .unwrap_or_else(|| format!("invalid({:#04x})", bytecode[off + 14]));
                    let disp = decode_i32(bytecode, off + 15);
                    format!(
                        " local={} rhs={} store={} jump={} disp={}",
                        slot, rhs, store_slot, jump, disp
                    )
                } else {
                    format!(" local={} rhs={} store={}", slot, rhs, store_slot)
                }
            }
            Op::ScriptGlobalBind => format!(
                " name={} local={} mode={}",
                decode_u16(bytecode, off + 1),
                decode_u16(bytecode, off + 3),
                bytecode[off + 5],
            ),
            _ => match osize {
                0 => String::new(),
                1 => format!(" {}", bytecode[off + 1]),
                2 => format!(" {}", decode_u16(bytecode, off + 1)),
                4 => match op {
                    Op::PushI32 => format!(" {}", decode_i32(bytecode, off + 1)),
                    _ => format!(" {}", decode_i32(bytecode, off + 1)),
                },
                _ => String::new(),
            },
        };

        let const_resolved = match op {
            Op::PushConst
            | Op::LoadWithName
            | Op::StoreWithName
            | Op::ResolveWithName
            | Op::LoadWithNameRef
            | Op::StoreWithNameRef
            | Op::LoadGlobal
            | Op::StoreGlobal
            | Op::GetProp
            | Op::SetProp
            | Op::SetPropStrict
            | Op::InitProp
            | Op::InitPropStaticSlot
            | Op::LoadLocal
            | Op::StoreLocal
            | Op::LoadArg
            | Op::StoreArg
            | Op::EnterPrivateHomeLocal
            | Op::LoadUpvalue
            | Op::StoreUpvalue
            | Op::DefineLocal => {
                let idx = decode_u16(bytecode, off + 1) as usize;
                constants
                    .entries()
                    .get(idx)
                    .map(|c| format!("  ; {}", render_constant(c)))
            }
            _ => None,
        };
        out.push_str(&format!(
            "{:5}  {}{}{}\n",
            off,
            opname,
            operand_str,
            const_resolved.unwrap_or_default()
        ));
        off += instruction_len_at(bytecode, off).unwrap_or(1 + osize);
    }
    out
}

fn disassemble_nested_constants(
    out: &mut String,
    constants: &crate::constants::ConstantsPool,
    depth: usize,
) {
    for (idx, constant) in constants.entries().iter().enumerate() {
        let proto = match constant {
            Constant::Function(proto) => Some(proto.clone()),
            Constant::LazyFunction(lazy) => Some(lazy.proto_rc()),
            _ => None,
        };
        let Some(proto) = proto else {
            continue;
        };
        out.push_str(&format!(
            "\n[function-constant depth={} index={} name={:?}]\n",
            depth, idx, proto.display_name
        ));
        out.push_str(&disassemble_bytecode(&proto.bytecode, &proto.constants));
        disassemble_nested_constants(out, &proto.constants, depth + 1);
    }
}

fn render_constant(c: &crate::constants::Constant) -> String {
    use crate::constants::Constant::*;
    match c {
        Number(v) => format!("{}", v),
        BigInt(s) => format!("{}n", s),
        String(s) => format!("{:?}", s),
        WtfString(u) => format!("{:?}", std::string::String::from_utf16_lossy(u)),
        Regex { body, flags } => format!("/{}/{}", body, flags),
        Function(_) => "<function>".to_string(),
        LazyFunction(_) => "<lazy-function>".to_string(),
    }
}
