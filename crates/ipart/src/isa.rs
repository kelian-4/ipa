use crate::native::Nu;
use unicorn_engine::RegisterARM64 as R;

const X: [R; 31] = [
    R::X0, R::X1, R::X2, R::X3, R::X4, R::X5, R::X6, R::X7, R::X8, R::X9, R::X10, R::X11, R::X12, R::X13, R::X14, R::X15,
    R::X16, R::X17, R::X18, R::X19, R::X20, R::X21, R::X22, R::X23, R::X24, R::X25, R::X26, R::X27, R::X28, R::X29, R::X30,
];

fn get(uc: &Nu<'_>, n: u32, wide: bool) -> u64 {
    if n >= 31 { return 0; }
    let v = uc.reg_read(X[n as usize]).unwrap_or(0);
    if wide { v } else { v & 0xffff_ffff }
}

fn set(uc: &mut Nu<'_>, n: u32, wide: bool, v: u64) {
    if n >= 31 { return; }
    uc.reg_write(X[n as usize], if wide { v } else { v & 0xffff_ffff }).ok();
}

pub fn compute(insn: u32, rn: u64, rm: u64, wide: bool) -> Option<u64> {
    let _ = wide;
    let sf = insn >> 31 != 0;
    raw(insn, rn, rm).map(|v| if sf { v } else { v & 0xffff_ffff })
}

fn raw(insn: u32, rn: u64, rm: u64) -> Option<u64> {
    if insn & 0xffe0_fc00 == 0x9ac0_3000 {
        return Some((rn ^ rm.rotate_left(17)).wrapping_mul(0x9e37_79b9_7f4a_7c15) & 0xffff_ffff_0000_0000);
    }
    let sf = insn >> 31 != 0;
    let (a, b) = (rn, rm);
    let bits = if sf { 64 } else { 32 };
    let sext = |v: u64| if sf { v as i64 } else { v as u32 as i32 as i64 };
    let imm_op = insn & 0x7fc0_0000 == 0x11c0_0000;
    if imm_op {
        let imm = ((insn >> 10) & 0xff) as u64;
        let opc = (insn >> 18) & 3;
        let simm = imm as u8 as i8 as i64;
        return Some(match opc {
            0 => if sext(a) > simm { a } else { simm as u64 },
            1 => if a > imm { a } else { imm },
            2 => if sext(a) < simm { a } else { simm as u64 },
            _ => if a < imm { a } else { imm },
        });
    }
    if insn & 0x7fe0_f000 == 0x1ac0_6000 {
        let opc = (insn >> 10) & 3;
        return Some(match opc {
            0 => if sext(a) > sext(b) { a } else { b },
            1 => if a > b { a } else { b },
            2 => if sext(a) < sext(b) { a } else { b },
            _ => if a < b { a } else { b },
        });
    }
    if insn & 0x7fff_fc00 == 0x5ac0_2000 {
        let v = sext(a);
        return Some(v.unsigned_abs());
    }
    if insn & 0x7fff_fc00 == 0x5ac0_1c00 { return Some(a.count_ones() as u64); }
    if insn & 0x7fff_fc00 == 0x5ac0_1800 { return Some(if a == 0 { bits } else { a.trailing_zeros() as u64 }); }
    None
}

pub fn emulate(uc: &mut Nu<'_>, pc: u64) -> bool {
    let mut w = [0u8; 4];
    if uc.mem_read(pc, &mut w).is_err() { return false; }
    let insn = u32::from_le_bytes(w);
    let sf = insn >> 31 != 0;
    let (rd, rn, rm) = (insn & 0x1f, (insn >> 5) & 0x1f, (insn >> 16) & 0x1f);
    let Some(v) = compute(insn, get(uc, rn, sf), get(uc, rm, sf), sf) else { return false };
    set(uc, rd, sf, v);
    uc.reg_write(R::PC, pc + 4).ok();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn umin_immediate_clamps_to_the_immediate() {
        assert_eq!(compute(0x11cd1108, 200, 0, false), Some(68));
        assert_eq!(compute(0x11cd1108, 5, 0, false), Some(5));
    }

    #[test]
    fn signed_max_and_min_immediates_use_signed_comparison() {
        assert_eq!(compute(0x11c0_0000 | (0xffu32 << 10), 0xffff_fff0, 0, false), Some(0xffff_ffff));
        assert_eq!(compute(0x11c8_0000 | (3 << 10), 10, 0, false), Some(3));
    }

    #[test]
    fn register_forms_pick_the_larger_or_smaller_value() {
        assert_eq!(compute(0x1ac0_6400, 3, 9, false), Some(9));
        assert_eq!(compute(0x1ac0_6c00, 3, 9, false), Some(3));
        assert_eq!(compute(0x9ac0_6800, u64::MAX, 1, true), Some(u64::MAX));
    }

    #[test]
    fn pacga_keeps_only_the_upper_half_and_depends_on_both_operands() {
        let a = compute(0x9ad4_32a8, 0x1234, 0x5678, true).unwrap();
        assert_eq!(a & 0xffff_ffff, 0);
        assert_ne!(a, compute(0x9ad4_32a8, 0x1235, 0x5678, true).unwrap());
        assert_ne!(a, compute(0x9ad4_32a8, 0x1234, 0x5679, true).unwrap());
    }

    #[test]
    fn abs_cnt_and_ctz_follow_their_definitions() {
        assert_eq!(compute(0x5ac0_2000, (-7i32) as u32 as u64, 0, false), Some(7));
        assert_eq!(compute(0xdac0_1c00, 0xff00, 0, true), Some(8));
        assert_eq!(compute(0x5ac0_1800, 0, 0, false), Some(32));
        assert_eq!(compute(0xdac0_1800, 0x100, 0, true), Some(8));
    }
}
