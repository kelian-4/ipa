use crate::hle::{alloc, rd_u64, wr_u64, x, Action, Handler, Uc};
use crate::ui::swift_string;

fn ret_stub(uc: &mut Uc) -> u64 {
    uc.get_data_mut().ret_stub = 0x2_000f_0000;
    uc.get_data_mut().ret_stub
}

fn object(uc: &mut Uc) -> Action {
    let p = alloc(uc, 128, 16);
    Action::Ret(p)
}

fn modify(uc: &mut Uc) -> Action {
    let c = ret_stub(uc);
    let a = alloc(uc, 64, 16);
    let e = crate::foundation::empty_array_storage(uc);
    wr_u64(uc, a, e);
    Action::Ret2(c, a)
}

pub fn lookup(name: &str) -> Option<Handler> {
    Some(match name {
        "_$ss6StringV6appendyySSF" | "_$sSS6appendyySSF" => |uc| {
            let slf = x(uc, 20);
            let a = swift_string(uc, rd_u64(uc, slf), rd_u64(uc, slf + 8));
            let b = swift_string(uc, x(uc, 0), x(uc, 1));
            let (w0, w1) = crate::hle::make_swift_string(uc, &(a + &b));
            wr_u64(uc, slf, w0);
            wr_u64(uc, slf + 8, w1);
            Action::Void
        },
        "_swift_isUniquelyReferenced_nonNull_bridgeObject" => |_| Action::Ret(1),
        "_swift_arrayDestroy" => |_| Action::Void,
        "_$sScP8rawValues5UInt8Vvg" => |_| Action::Ret(0x19),
        "_$sScM6sharedScMvgZ" => |uc| { let p = alloc(uc, 32, 16); Action::Ret(p) },
        "_swift_task_create" => |uc| { let p = alloc(uc, 64, 16); Action::Ret2(p, 0) },
        "_swift_weakInit" => |uc| { let (r, o) = (x(uc, 0), x(uc, 1)); wr_u64(uc, r, o); Action::Ret(r) },
        "_swift_weakAssign" => |uc| { let (r, o) = (x(uc, 0), x(uc, 1)); wr_u64(uc, r, o); Action::Ret(r) },
        "_swift_weakLoadStrong" => |uc| { let r = x(uc, 0); let v = rd_u64(uc, r); Action::Ret(v) },
        "_swift_weakDestroy" => |_| Action::Void,
        "_$s10Foundation3URLV6stringACSgSSh_tcfC" => |uc| { let p = alloc(uc, 64, 16); Action::Ret(p) },
        "_swift_getObjectType" => |uc| { let o = x(uc, 0); let m = if o > 0x1_0000_0000 { rd_u64(uc, o) } else { 0 }; Action::Ret(m) },
        "_$sScA15unownedExecutorScevgTj" => |_| Action::Ret2(0, 0),
        "_$ss11_StringGutsV4growyySiF" => |_| Action::Void,
        "_swift_isUniquelyReferenced_nonNull_native" => |_| Action::Ret(1),
        "_malloc_size" => |uc| { let p = x(uc, 0); let n = uc.get_data_mut().sizes.get(&p).copied().unwrap_or(32); Action::Ret(n) },
        "_objc_release_x8" => |_| Action::Void,
        "_swift_arrayInitWithCopy" => |uc| {
            let (d, s, n, meta) = (x(uc, 0), x(uc, 1), x(uc, 2), x(uc, 3));
            let sz = crate::hle::size_of_meta(uc, meta).max(1) * n;
            let mut b = vec![0u8; sz.min(1 << 20) as usize];
            uc.mem_read(s, &mut b).ok();
            uc.mem_write(d, &b).ok();
            Action::Void
        },
        "_$s10Foundation4DateVACycfC" => |uc| {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) - 978_307_200.0;
            uc.reg_write(unicorn_engine::RegisterARM64::D0, t.to_bits()).ok();
            Action::Void
        },
        "_$s10Foundation4DateV19_bridgeToObjectiveCSo6NSDateCyF" => object,
        "_$sSS10FoundationE36_unconditionallyBridgeFromObjectiveCySSSo8NSStringCSgFZ" => |_| Action::Ret2(0, 0xe000_0000_0000_0000),
        "_$ss23CustomStringConvertibleP11descriptionSSvgTj" => |_| Action::Ret2(0, 0xe000_0000_0000_0000),
        n if n.starts_with("_$s7Network") && !n.ends_with("Ma") && !n.ends_with("Mn") && !n.ends_with("Mc") => {
            if n.ends_with("MTj") { modify } else if n.ends_with("vsTj") { |_| Action::Void } else { object }
        }
        _ => return None,
    })
}
