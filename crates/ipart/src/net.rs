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

fn parse_url(s: &str) -> Option<(String, u16, String, bool)> {
    let (scheme, rest) = s.split_once("://")?;
    let (auth, path) = match rest.find('/') { Some(i) => (&rest[..i], rest[i..].to_string()), None => (rest, "/".to_string()) };
    let auth = auth.rsplit('@').next().unwrap_or(auth);
    let (host, port) = if let Some(r) = auth.strip_prefix('[') {
        let (h, tail) = r.split_once(']')?;
        (h.to_string(), tail.strip_prefix(':').and_then(|p| p.parse().ok()))
    } else {
        match auth.rsplit_once(':') { Some((h, p)) => (h.to_string(), p.parse().ok()), None => (auth.to_string(), None) }
    };
    let secure = matches!(scheme, "wss" | "https");
    let ws = matches!(scheme, "ws" | "wss");
    Some((host, port.unwrap_or(if secure { 443 } else { 80 }), path, ws))
}

fn register(uc: &mut Uc, obj: u64, ep: u64, params: u64) {
    let (udp, mut ws) = uc.get_data_mut().nw_params.get(&params).copied().unwrap_or((false, false));
    if std::env::var("IPART_NET").is_ok() { let mut d = [0u8; 48]; uc.mem_read(ep, &mut d).ok(); eprintln!("[nw-endpoint] {d:02x?}"); }
    let (w0, w1) = (rd_u64(uc, ep), rd_u64(uc, ep + 8));
    let text = swift_string(uc, w0, w1);
    let mut pb = [0u8; 2];
    uc.mem_read(ep + 16, &mut pb).ok();
    let (host, port, path) = match parse_url(&text) {
        Some((h, p, path, is_ws)) => { ws = ws || is_ws; (h, p, path) }
        None => (text, u16::from_le_bytes(pb), "/".to_string()),
    };
    if std::env::var("IPART_NET").is_ok() { eprintln!("[réseau] NWConnection {host}:{port}{path} udp={udp} websocket={ws}"); }
    uc.get_data_mut().conns.insert(obj, crate::conn::Conn::new(host, port, path, udp, ws));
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
        "_swift_task_alloc" => |uc| { let s = x(uc, 0); let p = alloc(uc, s + 64, 16); Action::Ret(p) },
        "_swift_task_dealloc" => |_| Action::Void,
        "_swift_task_switch" => |uc| {
            Action::Tail(x(uc, 0))
        },
        "_pthread_cond_signal" => |_| Action::Ret(0),
        "_swift_continuation_init" => |uc| {
            let cont = x(uc, 0);
            if cont > 0x1000 { wr_u64(uc, cont, x(uc, 22)); }
            Action::Ret(cont)
        },
        "_$sScC12continuation8functionScCyxq_GSccyxq_G_SStcfC" => |uc| Action::Ret(x(uc, 0)),
        "_swift_continuation_await" => |_| Action::Tail(crate::emu::STUB_BASE),
        "_swift_task_future_wait_throwing" => |_| Action::Tail(crate::emu::STUB_BASE),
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
            uc.get_data_mut().task_stack.push(task);
            let rel = rd_u32(uc, afp) as i32 as i64;
            let size = rd_u32(uc, afp + 4) as u64;
            let ctx = alloc(uc, size + 64, 16);
            wr_u64(uc, ctx, 0);
            wr_u64(uc, ctx + 8, crate::emu::STUB_BASE);
            const CALLEE_REGS: [R; 11] = [R::X19, R::X20, R::X21, R::X22, R::X23, R::X24, R::X25, R::X26, R::X27, R::X28, R::X29];
            let mut saved = [0u64; 11];
            for (slot, reg) in saved.iter_mut().zip(CALLEE_REGS) { *slot = uc.reg_read(reg).unwrap_or(0); }
            uc.get_data_mut().saved_task_regs.push(saved);
            uc.reg_write(R::X22, ctx).ok();
            let res_buf = alloc(uc, 256, 16);
            wr_u64(uc, task, res_buf);
            uc.get_data_mut().task_results.insert(task, res_buf);
            Action::Call { target: (afp as i64 + rel) as u64, args: [res_buf, 0, 0, 0, 0, 0], x8: 0, x20: cl, then: Some(|uc| {
                let t = uc.get_data_mut().task_stack.pop().unwrap_or(uc.get_data().last_task);
                if let Some(saved) = uc.get_data_mut().saved_task_regs.pop() {
                    const CALLEE_REGS: [R; 11] = [R::X19, R::X20, R::X21, R::X22, R::X23, R::X24, R::X25, R::X26, R::X27, R::X28, R::X29];
                    for (val, reg) in saved.into_iter().zip(CALLEE_REGS) { uc.reg_write(reg, val).ok(); }
                }
                Action::Ret2(t, 0)
            }) }
        },
        n if n.starts_with("_$sScs_15bufferingPolicy_") => |uc| {
            let out = x(uc, 8);
            if out > 0x1000 { wr_u64(uc, out, 0); }
            Action::Ret(0)
        },
        "_$sScs17makeAsyncIteratorScs0C0Vyxq__GyF" => |uc| {
            let out = x(uc, 8);
            if out > 0x1000 { wr_u64(uc, out, 0); }
            Action::Ret(0)
        },
        n if n.starts_with("_$sScs8IteratorV4next9isolation") => |uc| {
            let (ctx, out) = (x(uc, 22), x(uc, 8));
            let resume = if ctx > 0x1000 { rd_u64(uc, ctx + 8) } else { 0 };
            if out > 0x1000 && out != ctx { uc.mem_write(out, &[0u8; 32]).ok(); }
            uc.reg_write(R::X20, 0).ok();
            uc.reg_write(R::X21, 0).ok();
            uc.reg_write(R::X0, 0).ok();
            if resume > 0x1000 { Action::Tail(resume) } else { Action::Ret(0) }
        },
        n if n.starts_with("_$sScT") && n.ends_with("5valuexvg") => |uc| {
            let (ctx, out0, out8, arg1, arg2, arg20) = (x(uc, 22), x(uc, 0), x(uc, 8), x(uc, 1), x(uc, 2), x(uc, 20));
            let resume = if ctx > 0x1000 { rd_u64(uc, ctx + 8) } else { 0 };
            let res_buf = uc.get_data().task_results.get(&arg1).copied()
                .or_else(|| uc.get_data().task_results.get(&arg20).copied())
                .unwrap_or(0);
            let out = if out0 > 0x1000 && out0 != ctx { out0 } else if out8 > 0x1000 && out8 != ctx { out8 } else { 0 };
            if res_buf > 0x1000 {
                let sz = if arg2 > 0x2_0000_0000 {
                    crate::hle::size_of_meta(uc, arg2).clamp(1, 256) as usize
                } else { 64 };
                let mut raw = vec![0u8; sz];
                uc.mem_read(res_buf, &mut raw).ok();
                if out != 0 { uc.mem_write(out, &raw).ok(); }
                uc.reg_write(R::X0, rd_u64(uc, res_buf)).ok();
                uc.reg_write(R::X1, rd_u64(uc, res_buf + 8)).ok();
            } else {
                if out != 0 { uc.mem_write(out, &[0u8; 32]).ok(); }
                uc.reg_write(R::X0, 0).ok();
            }
            if !uc.get_data().cur_name.contains("5NeverO") {
                uc.reg_write(R::X21, 0).ok();
            }
            if resume > 0x1000 { Action::Tail(resume) } else { Action::Ret(0) }
        },
        "_$sScT2eeoiySbScTyxq_G_ABtFZ" => |uc| Action::Ret((x(uc, 0) == x(uc, 1)) as u64),
        "_$s7Network10NWEndpointO4HostOyAESScfC" => |uc| {
            let (w0, w1, o) = (x(uc, 0), x(uc, 1), x(uc, 8));
            wr_u64(uc, o, w0);
            wr_u64(uc, o + 8, w1);
            Action::Void
        },
        "_$s7Network10NWEndpointO4PortV8rawValueAESgs6UInt16V_tcfC" => |uc| {
            let (v, o) = (x(uc, 0) & 0xffff, x(uc, 8));
            uc.mem_write(o, &[v as u8, (v >> 8) as u8, 0]).ok();
            Action::Void
        },
        "_$s7Network10NWEndpointO4PortV8rawValues6UInt16Vvg" => |uc| {
            let p = x(uc, 20);
            let mut b = [0u8; 2];
            uc.mem_read(p, &mut b).ok();
            Action::Ret(u16::from_le_bytes(b) as u64)
        },
        "_$s7Network12NWParametersC3udpACvgZ" => |uc| { let o = alloc(uc, 128, 16); uc.get_data_mut().nw_params.insert(o, (true, false)); Action::Ret(o) },
        "_$s7Network12NWParametersC3tcpACvgZ" => |uc| { let o = alloc(uc, 128, 16); uc.get_data_mut().nw_params.insert(o, (false, false)); Action::Ret(o) },
        "_$s7Network12NWParametersC3tls3tcpAcA13NWProtocolTLSC7OptionsCSg_AA0E3TCPCAHCtcfC" => |uc| { let o = alloc(uc, 128, 16); uc.get_data_mut().nw_params.insert(o, (false, false)); Action::Ret(o) },
        "_$s7Network12NWParametersCACycfc" => |uc| { let o = x(uc, 20); uc.get_data_mut().nw_params.insert(o, (false, false)); Action::Ret(o) },
        "_$s7Network12NWParametersC20defaultProtocolStackAC0dE0Cvg" => |uc| {
            let p = x(uc, 20);
            let s = alloc(uc, 128, 16);
            uc.get_data_mut().nw_stacks.insert(s, p);
            Action::Ret(s)
        },
        "_$s7Network12NWParametersC13ProtocolStackC20applicationProtocolsSayAA17NWProtocolOptionsCGvMTj" => |uc| {
            let s = x(uc, 20);
            let h = uc.get_data_mut();
            if let Some(p) = h.nw_stacks.get(&s).copied() { if let Some(e) = h.nw_params.get_mut(&p) { e.1 = true; } }
            modify(uc)
        },
        "_$s7Network12NWConnectionC2to5usingAcA10NWEndpointO_AA12NWParametersCtcfc" => |uc| {
            let (ep, params, s) = (x(uc, 0), x(uc, 1), x(uc, 20));
            register(uc, s, ep, params);
            Action::Ret(s)
        },
        "_$s7Network12NWConnectionC4host4port5usingAcA10NWEndpointO4HostO_AH4PortVAA12NWParametersCtcfC" => |uc| {
            let (hp, pp, params) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let ep = alloc(uc, 64, 16);
            let (w0, w1) = (rd_u64(uc, hp), rd_u64(uc, hp + 8));
            wr_u64(uc, ep, w0);
            wr_u64(uc, ep + 8, w1);
            let mut pb = [0u8; 2];
            uc.mem_read(pp, &mut pb).ok();
            uc.mem_write(ep + 16, &pb).ok();
            let o = alloc(uc, 128, 16);
            register(uc, o, ep, params);
            Action::Ret(o)
        },
        "_$s7Network12NWConnectionC18stateUpdateHandleryAC5StateOcSgvs" => |uc| {
            let (f, c, s) = (x(uc, 0), x(uc, 1), x(uc, 20));
            if let Some(cn) = uc.get_data_mut().conns.get_mut(&s) { cn.state = (f, c); }
            Action::Void
        },
        "_$s7Network12NWConnectionC5start5queueySo012OS_dispatch_D0C_tF" => |uc| {
            let s = x(uc, 20);
            if let Some(cn) = uc.get_data_mut().conns.get_mut(&s) { cn.start(); }
            Action::Void
        },
        "_$s7Network12NWConnectionC4send7content0D7Context10isComplete10completiony10Foundation4DataVSg_AC07ContentE0CSbAC14SendCompletionOtF" => |uc| {
            let sc = x(uc, 4);
            let s = x(uc, 20);
            let (d0, d1) = (x(uc, 0), x(uc, 1));
            let sent = crate::swiftlib::data_bytes(uc, d0, d1);
            let h = uc.get_data_mut();
            if std::env::var("IPART_NET").is_ok() { let kind = h.conns.get(&s).map(|c| if c.udp { "udp" } else if c.ws { "ws" } else { "tcp" }).unwrap_or("?"); eprintln!("[réseau →{kind}] {}", String::from_utf8_lossy(&sent)); }
            h.net_out.push(String::from_utf8_lossy(&sent).into_owned());
            if let Some(l) = h.conns.get_mut(&s).and_then(|c| c.link.as_mut()) { (l.send)(&sent); }
            let mut w = [0u8; 32];
            uc.mem_read(sc, &mut w).ok();
            let (f, c) = (u64::from_le_bytes(w[0..8].try_into().unwrap()), u64::from_le_bytes(w[8..16].try_into().unwrap()));
            if f > 0x1_0000_0000 && f < 0x2_0000_0000 {
                return Action::Call { target: f, args: [0, 0, 0, 0, 0, 0], x8: 0, x20: c, then: Some(|_| Action::Void) };
            }
            Action::Void
        },
        "_$s7Network12NWConnectionC14receiveMessage10completionyy10Foundation4DataVSg_AC14ContentContextCSgSbAA7NWErrorOSgtc_tF" => |uc| {
            let (f, c, s) = (x(uc, 0), x(uc, 1), x(uc, 20));
            if let Some(cn) = uc.get_data_mut().conns.get_mut(&s) { cn.recv.push((f, c)); }
            Action::Void
        },
        "_swift_weakInit" => |uc| { let (r, o) = (x(uc, 0), x(uc, 1)); wr_u64(uc, r, o); Action::Ret(r) },
        "_swift_weakAssign" => |uc| { let (r, o) = (x(uc, 0), x(uc, 1)); wr_u64(uc, r, o); Action::Ret(r) },
        "_swift_weakLoadStrong" => |uc| { let r = x(uc, 0); let v = rd_u64(uc, r); Action::Ret(v) },
        "_swift_weakDestroy" => |_| Action::Void,
        "_$s10Foundation3URLV6stringACSgSSh_tcfC" => |uc| {
            let (w0, w1, o) = (x(uc, 0), x(uc, 1), x(uc, 8));
            if std::env::var("IPART_NET").is_ok() { eprintln!("[url] w0={w0:#x} w1={w1:#x} sret={o:#x} texte={:?}", swift_string(uc, w0, w1)); }
            wr_u64(uc, o, w0);
            wr_u64(uc, o + 8, w1);
            Action::Void
        },
        "_swift_getObjectType" => |uc| { let o = x(uc, 0); let m = if o > 0x1_0000_0000 { rd_u64(uc, o) } else { 0 }; Action::Ret(m) },
        "_$sScA15unownedExecutorScevgTj" => |_| Action::Ret2(0, 0),
        "_$ss5ErrorP10FoundationE20localizedDescriptionSSvg" => |_| Action::Ret2(0, 0xe000_0000_0000_0000),
        "_$sScT6cancelyyF" => |_| Action::Void,
        "_os_log_type_enabled" => |_| Action::Ret(0),
        "_swift_getAtKeyPath" => |uc| {
            let (root, kp, out) = (x(uc, 0), x(uc, 1), uc.reg_read(R::X8).unwrap_or(0));
            match crate::hle::computed_keypath_getter(uc, kp) {
                Some(getter) => Action::Call { target: getter, args: [root, 0, 0, 0, 0, 0], x8: out, x20: 0, then: None },
                None => {
                    uc.mem_write(out, &[0u8; 16]).ok();
                    Action::Void
                }
            }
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
