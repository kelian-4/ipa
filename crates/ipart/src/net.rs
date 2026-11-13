use crate::hle::{alloc, rd_u32, rd_u64, wr_u64, x, Action, Handler, Uc};
use unicorn_engine::RegisterARM64 as R;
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

pub fn nw_report(uc: &mut Uc, f: u64, c: u64, ok: bool) -> Action {
    let st = alloc(uc, 32, 16);
    uc.mem_write(st, &[if ok { 4u8 } else { 1u8 }]).ok();
    Action::Call { target: f, args: [st, 0, 0, 0, 0, 0], x8: 0, x20: c, then: Some(crate::hle::after_tap) }
}

pub fn lookup(name: &str) -> Option<Handler> {
    if let Some(h) = crate::swiftlib::lookup(name) { return Some(h); }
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
        "_$sSd5write2toyxz_ts16TextOutputStreamRzlF" => |uc| {
            let d = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            let slf = x(uc, 0);
            let a = swift_string(uc, rd_u64(uc, slf), rd_u64(uc, slf + 8));
            let (w0, w1) = crate::hle::make_swift_string(uc, &(a + &crate::swiftlib::fmt_double(d)));
            wr_u64(uc, slf, w0);
            wr_u64(uc, slf + 8, w1);
            Action::Void
        },
        "_$sSS10FoundationE6format_S2Sh_s7CVarArg_pdtcfC" => |uc| {
            let fmt = swift_string(uc, x(uc, 0), x(uc, 1));
            let arr = x(uc, 2);
            let count = if arr > 0x1_0000 { rd_u64(uc, arr + 16) } else { 0 };
            let mut args: Vec<(String, u64)> = Vec::new();
            for i in 0..count {
                let e = arr + 32 + i * 40;
                let w = rd_u64(uc, e);
                let m = rd_u64(uc, e + 24);
                let name = uc.get_data_mut().data_names.get(&m).cloned().unwrap_or_default();
                args.push((name, w));
            }
            let out = c_format(&fmt, &args);
            if std::env::var("IPART_EV").is_ok() { eprintln!("[format] {fmt:?} {args:x?} arr={arr:#x} count={count} -> {out}"); }
            let (w0, w1) = crate::hle::make_swift_string(uc, &out);
            Action::Ret2(w0, w1)
        },
        "_swift_isUniquelyReferenced_nonNull_bridgeObject" => |_| Action::Ret(1),
        "_swift_arrayDestroy" => |_| Action::Void,
        "_$sScP8rawValues5UInt8Vvg" => |_| Action::Ret(0x19),
        "_$sScM6sharedScMvgZ" => |uc| { let p = alloc(uc, 32, 16); Action::Ret(p) },
        "_swift_task_alloc" => |uc| { let s = x(uc, 0); let p = alloc(uc, s + 16, 16); Action::Ret(p) },
        "_swift_task_dealloc" => |_| Action::Void,
        "_swift_task_switch" => |uc| {
            Action::Tail(x(uc, 0))
        },
        "_$sScTss5NeverORszABRs_rlE5sleep11nanosecondsys6UInt64V_tYaKFZ" => |uc| {
            let (ns, ctx) = (x(uc, 0), x(uc, 22));
            let resume = rd_u64(uc, ctx + 8);
            let h = uc.get_data_mut();
            let deadline = h.now_ns + ns;
            if std::env::var("IPART_EV").is_ok() { eprintln!("[sleep] ns={ns}"); }
            h.timers.push((deadline, ctx, resume));
            Action::Tail(crate::emu::STUB_BASE)
        },
        "_swift_task_create" => |uc| {
            let (afp, cl) = (x(uc, 3), x(uc, 4));
            let task = alloc(uc, 128, 16);
            uc.get_data_mut().last_task = task;
            let rel = rd_u32(uc, afp) as i32 as i64;
            let size = rd_u32(uc, afp + 4) as u64;
            let ctx = alloc(uc, size + 64, 16);
            wr_u64(uc, ctx, 0);
            wr_u64(uc, ctx + 8, crate::emu::STUB_BASE);
            let old = x(uc, 22);
            uc.get_data_mut().saved22.push(old);
            uc.reg_write(unicorn_engine::RegisterARM64::X22, ctx).ok();
            let actor = alloc(uc, 32, 16);
            Action::Call { target: (afp as i64 + rel) as u64, args: [actor, 0, 0, 0, 0, 0], x8: 0, x20: cl, then: Some(|uc| { let t = uc.get_data_mut().last_task; let o = uc.get_data_mut().saved22.pop().unwrap_or(0); uc.reg_write(unicorn_engine::RegisterARM64::X22, o).ok(); Action::Ret2(t, 0) }) }
        },
        "_$s7Network12NWConnectionC2to5usingAcA10NWEndpointO_AA12NWParametersCtcfc" => |uc| {
            let ep = x(uc, 0);
            let mut raw = [0u8; 64];
            uc.mem_read(ep, &mut raw).ok();
            eprintln!("[nw-endpoint] {raw:02x?}");
            Action::Ret(x(uc, 20))
        },
        "_$s7Network12NWConnectionC18stateUpdateHandleryAC5StateOcSgvs" => |uc| {
            let (f, c, s) = (x(uc, 0), x(uc, 1), x(uc, 20));
            uc.get_data_mut().nw_state.insert(s, (f, c));
            Action::Void
        },
        "_$s7Network12NWConnectionC5start5queueySo012OS_dispatch_D0C_tF" => |uc| {
            let s = x(uc, 20);
            let Some((f, c)) = uc.get_data_mut().nw_state.get(&s).copied() else { return Action::Void };
            if f == 0 { return Action::Void; }
            let (host, port) = { let fl = &uc.get_data_mut().fields; (fl.first().cloned().unwrap_or_default(), fl.get(1).and_then(|p| p.trim().parse::<u16>().ok())) };
            if let (false, Some(port)) = (host.is_empty(), port) {
                let (tx, rx) = std::sync::mpsc::channel();
                let hn = host.trim().to_string();
                std::thread::spawn(move || { tx.send(crate::ws::Ws::connect(&hn, port)).ok(); });
                let h = uc.get_data_mut();
                h.ws_pending = Some(rx);
                h.server_msgs.clear();
                h.nw_conn = (f, c);
                return Action::Void;
            }
            nw_report(uc, f, c, true)
        },
        "_$s7Network12NWConnectionC4send7content0D7Context10isComplete10completiony10Foundation4DataVSg_AC07ContentE0CSbAC14SendCompletionOtF" => |uc| {
            let sc = x(uc, 4);
            let (d0, d1) = (x(uc, 0), x(uc, 1));
            let sent = crate::swiftlib::data_bytes(uc, d0, d1);
            if std::env::var("IPART_NET").is_ok() { eprintln!("[réseau →] {}", String::from_utf8_lossy(&sent)); }
            uc.get_data_mut().net_out.push(String::from_utf8_lossy(&sent).into_owned());
            if let Some(w) = &uc.get_data().ws { w.send_text(&sent); }
            let mut w = [0u8; 32];
            uc.mem_read(sc, &mut w).ok();
            if std::env::var("IPART_EV").is_ok() { eprintln!("[send] completion={w:02x?}"); }
            let (f, c) = (u64::from_le_bytes(w[0..8].try_into().unwrap()), u64::from_le_bytes(w[8..16].try_into().unwrap()));
            if f > 0x1_0000_0000 && f < 0x2_0000_0000 {
                return Action::Call { target: f, args: [0, 0, 0, 0, 0, 0], x8: 0, x20: c, then: Some(|_| Action::Void) };
            }
            Action::Void
        },
        "_$s7Network12NWConnectionC14receiveMessage10completionyy10Foundation4DataVSg_AC14ContentContextCSgSbAA7NWErrorOSgtc_tF" => |uc| {
            let (f, c) = (x(uc, 0), x(uc, 1));
            uc.get_data_mut().nw_recv.push((f, c));
            Action::Void
        },
        "_swift_weakInit" => |uc| { let (r, o) = (x(uc, 0), x(uc, 1)); wr_u64(uc, r, o); Action::Ret(r) },
        "_swift_weakAssign" => |uc| { let (r, o) = (x(uc, 0), x(uc, 1)); wr_u64(uc, r, o); Action::Ret(r) },
        "_swift_weakLoadStrong" => |uc| { let r = x(uc, 0); let v = rd_u64(uc, r); Action::Ret(v) },
        "_swift_weakDestroy" => |_| Action::Void,
        "_$s10Foundation3URLV6stringACSgSSh_tcfC" => |uc| { let p = alloc(uc, 64, 16); Action::Ret(p) },
        "_swift_getObjectType" => |uc| { let o = x(uc, 0); let m = if o > 0x1_0000_0000 { rd_u64(uc, o) } else { 0 }; Action::Ret(m) },
        "_$sScA15unownedExecutorScevgTj" => |_| Action::Ret2(0, 0),
        "_$ss5ErrorP10FoundationE20localizedDescriptionSSvg" => |_| Action::Ret2(0, 0xe000_0000_0000_0000),
        "_$sScT6cancelyyF" => |_| Action::Void,
        "_os_log_type_enabled" => |_| Action::Ret(0),
        "_swift_getAtKeyPath" => |uc| {
            let (dest, vm) = (x(uc, 0), x(uc, 4));
            let sz = if vm > 0x2_0000_0000 { crate::hle::size_of_meta(uc, vm) } else { 8 }.min(256) as usize;
            uc.mem_write(dest, &vec![0u8; sz]).ok();
            Action::Void
        },
        "_$sSo13os_log_type_ta0A0E5faultABvgZ" => |_| Action::Ret(17),
        "_$sScTss5NeverORszABRs_rlE11isCancelledSbvgZ" => |_| Action::Ret(0),
        "_$s8Dispatch0A4TimeV3nowACyFZ" => |uc| { let (o, n) = (x(uc, 8), uc.get_data_mut().now_ns); wr_u64(uc, o, n); Action::Ret(n) },
        "_$s8Dispatch0A4TimeV17uptimeNanosecondss6UInt64Vvg" => |uc| { let p = x(uc, 20); Action::Ret(rd_u64(uc, p)) },
        "_$sSQ2eeoiySbx_xtFZTj" => |uc| {
            let (a, b, m) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let sz = if m > 0x2_0000_0000 { crate::hle::size_of_meta(uc, m) } else { 8 }.min(256) as usize;
            let (mut p, mut q) = (vec![0u8; sz], vec![0u8; sz]);
            uc.mem_read(a, &mut p).ok();
            uc.mem_read(b, &mut q).ok();
            Action::Ret((p == q) as u64)
        },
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
            static START: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
            let base = *START.get_or_init(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0));
            let virt = uc.get_data_mut().now_ns.saturating_sub(1_000_000_000_000) as f64 / 1e9;
            let t = base + virt - 978_307_200.0;
            uc.reg_write(unicorn_engine::RegisterARM64::D0, t.to_bits()).ok();
            Action::Void
        },
        "_$s10Foundation4DateV19_bridgeToObjectiveCSo6NSDateCyF" => object,
        "_$sSS10FoundationE36_unconditionallyBridgeFromObjectiveCySSSo8NSStringCSgFZ" => |uc| {
            let o = x(uc, 0);
            let s = if o == 0 { String::new() } else { crate::foundation::str_of(uc, o).unwrap_or_default() };
            let (a, b) = crate::hle::make_swift_string(uc, &s);
            Action::Ret2(a, b)
        },
        "_$ss23CustomStringConvertibleP11descriptionSSvgTj" => |uc| {
            let (m, p) = (uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X20).unwrap_or(0));
            let name = uc.get_data_mut().data_names.get(&m).cloned().unwrap_or_default();
            let mut raw = [0u8; 8];
            uc.mem_read(p, &mut raw).ok();
            let u = u64::from_le_bytes(raw);
            let text = match name.as_str() {
                "_$sSiN" | "_$ss5Int64VN" => (u as i64).to_string(),
                "_$ss5Int32VN" => (u as u32 as i32).to_string(),
                "_$ss5Int16VN" => (u as u16 as i16).to_string(),
                "_$ss4Int8VN" => (u as u8 as i8).to_string(),
                "_$ss4UIntVN" | "_$ss6UInt64VN" => u.to_string(),
                "_$ss6UInt32VN" => (u as u32).to_string(),
                "_$ss6UInt16VN" => (u as u16).to_string(),
                "_$ss5UInt8VN" => (u as u8).to_string(),
                "_$sSbN" => (if u & 1 != 0 { "true" } else { "false" }).to_string(),
                "_$sSdN" => crate::swiftlib::fmt_double(f64::from_bits(u)),
                "_$sSfN" => crate::swiftlib::fmt_double(f32::from_bits(u as u32) as f64),
                "_$sSSN" => {
                    let mut r = [0u8; 16];
                    uc.mem_read(p, &mut r).ok();
                    let (a, b) = (u64::from_le_bytes(r[..8].try_into().unwrap()), u64::from_le_bytes(r[8..].try_into().unwrap()));
                    swift_string(uc, a, b)
                }
                _ => { eprintln!("[desc] type inconnu {name} m={m:#x} val={u:#x}"); String::new() }
            };
            let (w0, w1) = crate::hle::make_swift_string(uc, &text);
            Action::Ret2(w0, w1)
        },
        n if n.starts_with("_$s7Network") && !n.ends_with("Ma") && !n.ends_with("Mn") && !n.ends_with("Mc") => {
            if n.ends_with("MTj") { modify } else if n.ends_with("vsTj") { |_| Action::Void } else { object }
        }
        _ => return None,
    })
}

fn c_format(fmt: &str, args: &[(String, u64)]) -> String {
    let mut out = String::new();
    let cs: Vec<char> = fmt.chars().collect();
    let mut i = 0;
    let mut ai = 0;
    while i < cs.len() {
        if cs[i] != '%' { out.push(cs[i]); i += 1; continue; }
        i += 1;
        if i >= cs.len() { break; }
        if cs[i] == '%' { out.push('%'); i += 1; continue; }
        let (mut left, mut zero, mut plus, mut space) = (false, false, false, false);
        while i < cs.len() && matches!(cs[i], '-' | '0' | '+' | ' ' | '#') {
            match cs[i] { '-' => left = true, '0' => zero = true, '+' => plus = true, ' ' => space = true, _ => {} }
            i += 1;
        }
        let mut width = 0usize;
        while i < cs.len() && cs[i].is_ascii_digit() { width = width * 10 + cs[i] as usize - 48; i += 1; }
        let mut prec: Option<usize> = None;
        if i < cs.len() && cs[i] == '.' {
            i += 1;
            let mut p = 0usize;
            while i < cs.len() && cs[i].is_ascii_digit() { p = p * 10 + cs[i] as usize - 48; i += 1; }
            prec = Some(p);
        }
        while i < cs.len() && matches!(cs[i], 'l' | 'h' | 'q' | 'z' | 'j' | 't' | 'L') { i += 1; }
        if i >= cs.len() { break; }
        let conv = cs[i];
        i += 1;
        let arg = args.get(ai).cloned().unwrap_or_default();
        ai += 1;
        let is_double = arg.0 == "_$sSdN" || arg.0 == "_$sSfN";
        let body = match conv {
            'd' | 'i' => (if is_double { f64::from_bits(arg.1) as i64 } else { arg.1 as i64 }).to_string(),
            'u' => arg.1.to_string(),
            'x' => format!("{:x}", arg.1),
            'X' => format!("{:X}", arg.1),
            'c' => char::from_u32(arg.1 as u32).map(|c| c.to_string()).unwrap_or_default(),
            'f' | 'F' => format!("{:.*}", prec.unwrap_or(6), if is_double { f64::from_bits(arg.1) } else { arg.1 as i64 as f64 }),
            'e' | 'E' => format!("{:.*e}", prec.unwrap_or(6), f64::from_bits(arg.1)),
            'g' | 'G' => format!("{}", f64::from_bits(arg.1)),
            _ => String::new(),
        };
        let signed = if (plus || space) && !body.starts_with('-') && matches!(conv, 'd' | 'i' | 'f' | 'F' | 'e' | 'g') {
            format!("{}{}", if plus { '+' } else { ' ' }, body)
        } else { body };
        let pad = width.saturating_sub(signed.chars().count());
        if left { out.push_str(&signed); out.push_str(&" ".repeat(pad)); }
        else if zero {
            let (sign, digits) = if signed.starts_with(['-', '+']) { signed.split_at(1) } else { ("", signed.as_str()) };
            out.push_str(sign); out.push_str(&"0".repeat(pad)); out.push_str(digits);
        } else { out.push_str(&" ".repeat(pad)); out.push_str(&signed); }
    }
    out
}
