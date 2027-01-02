use crate::emu::Host;
use unicorn_engine::{RegisterARM64 as R, Unicorn};

pub type Uc<'a> = Unicorn<'a, Host>;

pub enum Action {
    Ret(u64),
    Ret2(u64, u64),
    Void,
    Tail(u64),
    Call { target: u64, args: [u64; 6], x8: u64, x20: u64, then: Option<Handler> },
}

pub type Handler = fn(&mut Uc) -> Action;

pub fn x(uc: &Uc, n: u32) -> u64 {
    uc.reg_read(R::X0 as i32 + n as i32).unwrap()
}
pub fn rd_u64(uc: &Uc, a: u64) -> u64 {
    let mut b = [0u8; 8];
    uc.mem_read(a, &mut b).unwrap_or(());
    u64::from_le_bytes(b)
}
pub fn wr_u64(uc: &mut Uc, a: u64, v: u64) {
    uc.mem_write(a, &v.to_le_bytes()).ok();
}
pub fn rd_cstr(uc: &Uc, mut a: u64) -> String {
    let mut s = Vec::new();
    while s.len() < 4096 {
        let mut b = [0u8; 1];
        if uc.mem_read(a, &mut b).is_err() || b[0] == 0 {
            break;
        }
        s.push(b[0]);
        a += 1;
    }
    String::from_utf8_lossy(&s).into_owned()
}

const KEYPATH_COMPUTED_KIND: u32 = 2;
const KEYPATH_COMPONENT_OFFSET: u64 = 32;
const KEYPATH_GETTER_OFFSET: u64 = 40;

pub fn computed_keypath_getter(uc: &mut Uc, kp: u64) -> Option<u64> {
    let pat = rd_u64(uc, kp + 0x10);
    if pat == 0 { return None; }
    let header = rd_u32(uc, pat + KEYPATH_COMPONENT_OFFSET);
    if (header >> 24) & 0x7f != KEYPATH_COMPUTED_KIND { return None; }
    let at = pat + KEYPATH_GETTER_OFFSET;
    let mut target = at.wrapping_add(rd_u32(uc, at) as i32 as i64 as u64);
    if target & 1 == 1 { target = rd_u64(uc, target & !1); }
    Some(target)
}

pub fn alloc(uc: &mut Uc, size: u64, align: u64) -> u64 {
    let h = uc.get_data_mut();
    if size > 0x100000 && std::env::var("IPART_BIG").is_ok() { eprintln!("[alloc énorme] {size:#x} depuis {}", h.cur_name); }
    let a = align.max(16);
    let p = (h.heap_next + a - 1) & !(a - 1);
    h.heap_next = p + size.max(1);
    h.sizes.insert(p, size);
    p
}

pub fn lookup(name: &str) -> Option<Handler> {
    Some(match name {
        "___chkstk_darwin" => |uc| { if uc.get_data_mut().trace { let sp = uc.reg_read(R::SP).unwrap_or(0); eprintln!("[chkstk] taille={:#x} sp={sp:#x} x8={:#x} lr={:#x}", x(uc, 9), x(uc, 8), uc.reg_read(R::LR).unwrap_or(0)); } Action::Void },
        "_malloc" => |uc| { let n = x(uc, 0); Action::Ret(alloc(uc, n, 16)) },
        "_calloc" => |uc| { let n = x(uc, 0) * x(uc, 1); Action::Ret(alloc(uc, n, 16)) },
        "_free" => |_| Action::Void,
        "_swift_slowAlloc" => |uc| {
            let (n, mask) = (x(uc, 0), x(uc, 1));
            let align = if mask == u64::MAX { 16 } else { (mask + 1).max(16) };
            Action::Ret(alloc(uc, n.max(1), align))
        },
        "_swift_slowDealloc" => |_| Action::Void,
        "_swift_willThrow" | "_swift_errorRelease" | "_swift_errorRetain" => |_| Action::Void,
        "_$ss22_minimumMergeRunLengthyS2iF" => |uc| Action::Ret(minimum_merge_run_length(x(uc, 0))),
        "_fmod" => |uc| {
            let a = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            let b = f64::from_bits(uc.reg_read(R::D1).unwrap_or(0));
            uc.reg_write(R::D0, (a % b).to_bits()).ok();
            Action::Void
        },
        "_cos" => |uc| {
            let a = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            uc.reg_write(R::D0, a.cos().to_bits()).ok();
            Action::Void
        },
        "_sin" => |uc| {
            let a = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            uc.reg_write(R::D0, a.sin().to_bits()).ok();
            Action::Void
        },
        "_tan" => |uc| {
            let a = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            uc.reg_write(R::D0, a.tan().to_bits()).ok();
            Action::Void
        },
        "_sqrt" => |uc| {
            let a = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            uc.reg_write(R::D0, a.sqrt().to_bits()).ok();
            Action::Void
        },
        "_exp" => |uc| {
            let a = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            uc.reg_write(R::D0, a.exp().to_bits()).ok();
            Action::Void
        },
        "_log" => |uc| {
            let a = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            uc.reg_write(R::D0, a.ln().to_bits()).ok();
            Action::Void
        },
        "_pow" => |uc| {
            let a = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            let b = f64::from_bits(uc.reg_read(R::D1).unwrap_or(0));
            uc.reg_write(R::D0, a.powf(b).to_bits()).ok();
            Action::Void
        },
        "_atan2" => |uc| {
            let a = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            let b = f64::from_bits(uc.reg_read(R::D1).unwrap_or(0));
            uc.reg_write(R::D0, a.atan2(b).to_bits()).ok();
            Action::Void
        },
        "_$s10Foundation4DateV21timeIntervalSince1970Sdvg" => |uc| {
            let v = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0)) + REFERENCE_DATE_UNIX;
            uc.reg_write(R::D0, v.to_bits()).ok();
            Action::Void
        },
        "_$s10Foundation4DateV17timeIntervalSinceySdACF" => |uc| {
            let autre = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            let soi = f64::from_bits(uc.reg_read(R::D1).unwrap_or(0));
            uc.reg_write(R::D0, (soi - autre).to_bits()).ok();
            Action::Void
        },
        "_$s8Dispatch0A3QoSV7utilityACvgZ" => |_| Action::Ret2(3, 0),
        "_$s10Foundation4UUIDVACycfC" => |uc| {
            let (a, b) = fresh_uuid(uc);
            let out = uc.reg_read(R::X8).unwrap_or(0);
            if out > 0x1000 {
                wr_u64(uc, out, a);
                wr_u64(uc, out + 8, b);
            }
            Action::Ret2(a, b)
        },
        "_$s10Foundation4UUIDV10uuidStringSSvg" => |uc| {
            let (a, b) = (x(uc, 0), x(uc, 1));
            let s = format_uuid(a, b);
            let (p, q) = make_swift_string(uc, &s);
            Action::Ret2(p, q)
        },
        "_$s10Foundation4UUIDV2eeoiySbAC_ACtFZ" => |uc| {
            let (p, q) = (x(uc, 0), x(uc, 1));
            let eq = if p > 0x1000 && q > 0x1000 {
                let mut a = [0u8; 16];
                let mut b = [0u8; 16];
                uc.mem_read(p, &mut a).ok();
                uc.mem_read(q, &mut b).ok();
                a == b
            } else {
                p == x(uc, 2) && q == x(uc, 3)
            };
            Action::Ret(eq as u64)
        },
        "_$s11Observation0A9RegistrarVACycfC" => |uc| {
            let p = alloc(uc, 32, 16);
            Action::Ret(p)
        },
        "_posix_memalign" => |uc| {
            let (out, align, n) = (x(uc, 0), x(uc, 1), x(uc, 2));
            if align < 8 || !align.is_power_of_two() { return Action::Ret(22); }
            let p = alloc(uc, n.max(1), align);
            wr_u64(uc, out, p);
            Action::Ret(0)
        },
        "_write" => |uc| {
            let (fd, buf, n) = (x(uc, 0), x(uc, 1), x(uc, 2).min(1 << 24));
            let mut b = vec![0u8; n as usize];
            uc.mem_read(buf, &mut b).ok();
            let h = uc.get_data_mut();
            match fd {
                1 => h.stdout.extend_from_slice(&b),
                2 => h.stderr.extend_from_slice(&b),
                _ => return Action::Ret(u64::MAX),
            }
            Action::Ret(n)
        },
        "_abort" => |uc| {
            let h = uc.get_data_mut();
            h.log.push("[abort] abort() appelé par l'app".into());
            h.exit = Some(134);
            uc.emu_stop().ok();
            Action::Void
        },
        "_pthread_mutexattr_init" | "_pthread_mutexattr_settype" | "_pthread_mutexattr_destroy" | "_pthread_mutex_init" | "_pthread_mutex_destroy" => |_| Action::Ret(0),
        "__tlv_bootstrap" | "_tlv_get_addr" => |uc| {
            let desc = x(uc, 0);
            let off = rd_u64(uc, desc + 16);
            let t = uc.get_data_mut().tls;
            if t.block == 0 {
                let block = alloc(uc, t.total.max(16), 16);
                if t.data_size > 0 {
                    let mut init = vec![0u8; t.data_size as usize];
                    uc.mem_read(t.data_addr, &mut init).ok();
                    uc.mem_write(block + (t.data_addr - t.start), &init).ok();
                }
                uc.get_data_mut().tls.block = block;
            }
            Action::Ret(uc.get_data_mut().tls.block + off)
        },
        "_setenv" => |uc| {
            let (k, v, over) = (rd_cstr(uc, x(uc, 0)), rd_cstr(uc, x(uc, 1)), x(uc, 2) as u32 != 0);
            if k.is_empty() || k.contains('=') { return Action::Ret(u64::MAX); }
            let env = &mut uc.get_data_mut().environ;
            if over || !env.contains_key(&k) { env.insert(k, v); }
            Action::Ret(0)
        },
        "_unsetenv" => |uc| {
            let k = rd_cstr(uc, x(uc, 0));
            uc.get_data_mut().environ.remove(&k);
            Action::Ret(0)
        },
        "_getenv" => |uc| {
            let k = rd_cstr(uc, x(uc, 0));
            match uc.get_data_mut().environ.get(&k).cloned() {
                Some(v) => {
                    let p = alloc(uc, v.len() as u64 + 1, 1);
                    uc.mem_write(p, v.as_bytes()).ok();
                    Action::Ret(p)
                }
                None => Action::Ret(0),
            }
        },
        "_realloc" => |uc| {
            let (old, n) = (x(uc, 0), x(uc, 1));
            let p = alloc(uc, n, 16);
            if old != 0 {
                let osz = uc.get_data_mut().sizes.get(&old).copied().unwrap_or(0).min(n);
                let mut buf = vec![0u8; osz as usize];
                uc.mem_read(old, &mut buf).ok();
                uc.mem_write(p, &buf).ok();
            }
            Action::Ret(p)
        },
        "_memcpy" | "_memmove" => |uc| {
            let (d, s, n) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let mut buf = vec![0u8; n as usize];
            uc.mem_read(s, &mut buf).ok();
            uc.mem_write(d, &buf).ok();
            Action::Ret(d)
        },
        "_memset" => |uc| {
            let (d, c, n) = (x(uc, 0), x(uc, 1) as u8, x(uc, 2));
            uc.mem_write(d, &vec![c; n as usize]).ok();
            Action::Ret(d)
        },
        "_strlen" => |uc| Action::Ret(rd_cstr(uc, x(uc, 0)).len() as u64),
        "_strcmp" => |uc| {
            let (a, b) = (rd_cstr(uc, x(uc, 0)), rd_cstr(uc, x(uc, 1)));
            Action::Ret(match a.cmp(&b) { std::cmp::Ordering::Less => -1i64 as u64, std::cmp::Ordering::Equal => 0, _ => 1 })
        },
        "_puts" => |uc| {
            let s = rd_cstr(uc, x(uc, 0));
            let h = uc.get_data_mut();
            h.stdout.extend_from_slice(s.as_bytes());
            h.stdout.push(b'\n');
            Action::Ret(1)
        },
        "_exit" => |uc| { let c = x(uc, 0) as i32; let h = uc.get_data_mut(); h.exit = Some(c); uc.emu_stop().ok(); Action::Void },
        "_swift_allocObject" => |uc| {
            let (meta, size, mask) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let size = if uc.get_data_mut().class_metas.values().any(|m| *m == meta) { size.max(rd_u32(uc, meta + 0x30) as u64) } else { size };
            let p = alloc(uc, size.max(16), mask + 1);
            wr_u64(uc, p, meta);
            wr_u64(uc, p + 8, 1);
            Action::Ret(p)
        },
        "_swift_retain" | "_swift_release" | "_swift_bridgeObjectRetain" | "_swift_bridgeObjectRelease"
        | "_swift_bridgeObjectRetain_n" | "_swift_bridgeObjectRelease_n"
        | "_swift_unknownObjectRetain" | "_swift_unknownObjectRelease" | "_swift_beginAccess" | "_swift_endAccess" => |uc| Action::Ret(x(uc, 0)),
        n if n.starts_with("_swift_retain_x") || n.starts_with("_swift_release_x") => |_| Action::Void,
        "___isPlatformVersionAtLeast" => |uc| {
            let want = (x(uc, 1), x(uc, 2), x(uc, 3));
            Action::Ret(u64::from(want <= ENGINE_OS_VERSION))
        },
        n if task_priority(n).is_some() => |uc| {
            let v = task_priority(&uc.get_data_mut().cur_name.clone()).unwrap_or(0x15);
            Action::Ret(v)
        },
        "_$s7SwiftUI9LazyStateV12wrappedValuexvs" => |uc| {
            let (val, lazy_meta, this) = (x(uc, 0), x(uc, 1), uc.reg_read(R::X20).unwrap());
            let value_meta = uc.get_data_mut().gargs.get(&lazy_meta).and_then(|a| a.first().copied()).unwrap_or(0);
            if value_meta < 0x2_0000_0000 { return Action::Void; }
            let sz = size_of_meta(uc, value_meta).min(65536);
            let mut tag = [0u8; 1];
            uc.mem_read(this + sz.max(16), &mut tag).ok();
            let mut b = vec![0u8; sz as usize];
            uc.mem_read(val, &mut b).ok();
            if tag[0] == LAZY_STATE_INLINE_TAG {
                uc.mem_write(this, &b).ok();
                return Action::Void;
            }
            let rec = rd_u64(uc, this);
            if rec == 0 { return Action::Void; }
            let mut cache = rd_u64(uc, rec + 16);
            if cache == 0 { cache = alloc(uc, sz.max(8), 16); wr_u64(uc, rec + 16, cache); }
            uc.mem_write(cache, &b).ok();
            Action::Void
        },
        "_$s7SwiftUI9LazyStateV12wrappedValuexvg" => |uc| {
            let (this, out) = (uc.reg_read(R::X20).unwrap(), uc.reg_read(R::X8).unwrap());
            let lazy_meta = x(uc, 0);
            let value_meta = uc.get_data_mut().gargs.get(&lazy_meta).and_then(|a| a.first().copied()).unwrap_or(0);
            if uc.get_data_mut().trace { let tn = type_name(uc, lazy_meta); eprintln!("[lazy-meta] {lazy_meta:#x} {tn} valeur={value_meta:#x}"); }
            if value_meta > 0x2_0000_0000 {
                let value_size = size_of_meta(uc, value_meta).min(65536);
                let mut tag = [0u8; 1];
                uc.mem_read(this + value_size.max(16), &mut tag).ok();
                if tag[0] == LAZY_STATE_INLINE_TAG {
                    let mut b = vec![0u8; value_size as usize];
                    uc.mem_read(this, &mut b).ok();
                    uc.mem_write(out, &b).ok();
                    return Action::Void;
                }
            }
            let rec = rd_u64(uc, this);
            if uc.get_data_mut().trace { let mots: Vec<u64> = (0..4).map(|k| rd_u64(uc, this + 8 * k)).collect(); let r: Vec<u64> = (0..4).map(|k| rd_u64(uc, rec + 8 * k)).collect(); eprintln!("[lazy] this={this:#x} mots={mots:x?} rec={r:x?}"); }
            let (f, ctx, cache, meta) = (rd_u64(uc, rec), rd_u64(uc, rec + 8), rd_u64(uc, rec + 16), rd_u64(uc, rec + 24));
            let sz = size_of_meta(uc, meta).min(65536);
            if cache != 0 {
                let mut b = vec![0u8; sz as usize];
                uc.mem_read(cache, &mut b).ok();
                uc.mem_write(out, &b).ok();
                return Action::Void;
            }
            let buf = alloc(uc, sz.max(8), 16);
            wr_u64(uc, rec + 16, buf);
            uc.get_data_mut().lazy_stack.push((rec, out));
            Action::Call { target: f, args: [0; 6], x8: buf, x20: ctx, then: Some(|uc| {
                let (rec, out) = uc.get_data_mut().lazy_stack.pop().unwrap_or((0, 0));
                let (cache, meta) = (rd_u64(uc, rec + 16), rd_u64(uc, rec + 24));
                let sz = size_of_meta(uc, meta).min(65536);
                let mut b = vec![0u8; sz as usize];
                uc.mem_read(cache, &mut b).ok();
                if uc.get_data_mut().trace { eprintln!("[lazy-fin] meta={meta:#x} octets={:x?} x0={:#x}", &b[..b.len().min(16)], x(uc, 0)); }
                uc.mem_write(out, &b).ok();
                Action::Void
            }) }
        },
        "_swift_once" => |uc| {
            let (pred, f, ctx) = (x(uc, 0), x(uc, 1), x(uc, 2));
            if rd_u64(uc, pred) as u32 == 0xffff_ffff || rd_u64(uc, pred) & 0xffff_ffff == 1 {
                return Action::Void;
            }
            wr_u64(uc, pred, 1);
            Action::Call { target: f, args: [ctx, 0, 0, 0, 0, 0], x8: 0, x20: 0, then: None }
        },
        "_dispatch_once_f" => |uc| {
            let (pred, ctx, f) = (x(uc, 0), x(uc, 1), x(uc, 2));
            if rd_u64(uc, pred) != 0 { return Action::Void; }
            wr_u64(uc, pred, !0u64);
            Action::Call { target: f, args: [ctx, 0, 0, 0, 0, 0], x8: 0, x20: 0, then: None }
        },
        "__vw_copy" => |uc| {
            let (d, s_, meta) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let sz = size_of_meta(uc, meta);
            let mut b = vec![0u8; sz as usize];
            uc.mem_read(s_, &mut b).ok();
            if uc.get_data_mut().trace { eprintln!("[vw copy] dst={d:#x} src={s_:#x} meta={meta:#x} taille={sz} {:02x?}", &b[..b.len().min(160)]); }
            uc.mem_write(d, &b).ok();
            Action::Ret(d)
        },
        "__vw_destroy" => |_| Action::Void,
        "__vw_enumtag" => |uc| {
            let (p, meta) = (x(uc, 0), x(uc, 1));
            let t = enum_tag(uc, p, meta);
            if std::env::var("IPART_EV").is_ok() { let n = type_name(uc, meta); eprintln!("[enumtag] {n} p={p:#x} -> {t}"); }
            Action::Ret(t)
        },
        "__vw_getsp" => |uc| {
            let (p, n, meta) = (x(uc, 0), x(uc, 1), x(uc, 2));
            if n == 0 { return Action::Ret(0); }
            if meta > 0x2_0000_0000 && !has_xi(uc, meta) {
                let sz = size_of_meta(uc, meta);
                return Action::Ret(byte_at(uc, p + sz) as u64);
            }
            let v = rd_u64(uc, p);
            Action::Ret(if v == 0 { 1 } else { 0 })
        },
        "__resume" => |uc| finish_walk(uc),
        "__rappel_reseau" => crate::urlsession::livrer,
        "_CACurrentMediaTime" => |uc| {
            let t = uc.get_data_mut().now_ns as f64 / 1e9;
            uc.reg_write(R::D0, t.to_bits()).ok();
            Action::Void
        },
        n if n.contains("OS_dispatch_source") && n.contains("8Dispatch") && !n.ends_with("Ma") => |uc| {
            let g: Vec<u64> = [R::X0, R::X1, R::X2, R::X3, R::X20, R::D0, R::D1].iter().map(|r| uc.reg_read(*r).unwrap_or(0)).collect();
            let nm = uc.get_data_mut().cur_name.clone();
            eprintln!("[src] {nm} {g:#x?}");
            Action::Ret(alloc(uc, 64, 16))
        },
        "_SecItemAdd" | "_SecItemCopyMatching" | "_SecItemUpdate" | "_SecItemDelete" => |uc| {
            if let Some(out) = (x(uc, 1) != 0 && uc.get_data_mut().cur_name == "_SecItemCopyMatching").then(|| x(uc, 1)) { wr_u64(uc, out, 0); }
            Action::Ret(ERR_SEC_NOT_AVAILABLE as u32 as u64)
        },
        "_swift_unknownObjectWeakLoadStrong" => |uc| { let r = x(uc, 0); Action::Ret(rd_u64(uc, r)) },
        "_$s8Dispatch1poiyAA0A4TimeVAD_SdtF" => |uc| {
            let (p, o) = (x(uc, 0), x(uc, 8));
            let d = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            let v = rd_u64(uc, p).wrapping_add((d * 1e9) as u64);
            wr_u64(uc, o, v);
            Action::Ret(v)
        },
        "_$s8Dispatch0A8WorkItemC5flags5blockAcA0abC5FlagsV_yyXBtcfc" => |uc| {
            let blk = heap_block(uc, x(uc, 1));
            let o = alloc(uc, 32, 16);
            wr_u64(uc, o + 8, 2);
            wr_u64(uc, o + 16, blk);
            Action::Ret(o)
        },
        n if n.starts_with("_$sSo17OS_dispatch_queueC8DispatchE10asyncAfter8deadline3qos5flags7execute") => |uc| {
            let deadline = rd_u64(uc, x(uc, 0));
            let blk = heap_block(uc, x(uc, 4));
            if blk != 0 { uc.get_data_mut().timers.push((deadline, blk, 0)); }
            Action::Void
        },
        n if n.starts_with("_$sSo17OS_dispatch_queueC8DispatchE10asyncAfter8deadline7execute") => |uc| {
            let (dp, item) = (x(uc, 0), x(uc, 1));
            let deadline = rd_u64(uc, dp);
            let blk = rd_u64(uc, item + 16);
            if std::env::var("IPART_EV").is_ok() { eprintln!("[asyncAfter] deadline={deadline} item={item:#x} blk={blk:#x} fn={:#x} x2={:#x} x20={:#x}", rd_u64(uc, blk + 16), x(uc, 2), x(uc, 20)); }
            uc.get_data_mut().timers.push((deadline, blk, 0));
            Action::Void
        },
        "_CGRectContainsPoint" => |uc| {
            let g = |uc: &Uc, r| f64::from_bits(uc.reg_read(r).unwrap_or(0));
            let (x0, y0, w, h, px, py) = (g(uc, R::D0), g(uc, R::D1), g(uc, R::D2), g(uc, R::D3), g(uc, R::D4), g(uc, R::D5));
            Action::Ret((px >= x0 && px < x0 + w && py >= y0 && py < y0 + h) as u64)
        },
        "_CGRectInset" => |uc| {
            let g = |uc: &Uc, r| f64::from_bits(uc.reg_read(r).unwrap_or(0));
            let (x0, y0, w, h, dx, dy) = (g(uc, R::D0), g(uc, R::D1), g(uc, R::D2), g(uc, R::D3), g(uc, R::D4), g(uc, R::D5));
            for (i, v) in [x0 + dx, y0 + dy, w - 2.0 * dx, h - 2.0 * dy].iter().enumerate() { uc.reg_write(R::D0 as i32 + i as i32, v.to_bits()).ok(); }
            Action::Void
        },
        "__vw_storesp" => |uc| {
            let (p, tag, meta) = (x(uc, 0), x(uc, 1), x(uc, 3));
            if meta > 0x2_0000_0000 && !has_xi(uc, meta) {
                let sz = size_of_meta(uc, meta);
                uc.mem_write(p + sz, &[tag as u8]).ok();
            } else if tag != 0 {
                wr_u64(uc, p, 0);
            }
            Action::Void
        },
        "__vw_inject" => |uc| {
            let (p, tag, meta) = (x(uc, 0), x(uc, 1), x(uc, 2));
            if std::env::var("IPART_EV").is_ok() { let n = type_name(uc, meta); let lr = uc.reg_read(R::LR).unwrap_or(0); eprintln!("[inject] {n} tag={tag} lr={lr:#x}"); }
            inject_tag(uc, p, meta, tag);
            Action::Void
        },
        "_swift_getSingletonMetadata" => |uc| {
            let d = x(uc, 1);
            if in_app(uc, d) && rd_u32(uc, d) & 0x1f == 16 && (rd_u32(uc, d) >> 16) & 3 == 1 {
                let key = format!("done:{d:x}");
                if uc.get_data_mut().gmetas.contains_key(&key) { let m = uc.get_data_mut().class_metas[&d]; return Action::Ret2(m, 0); }
                uc.get_data_mut().gmetas.insert(key, 1);
                let meta = rel32(uc, d + 0x30);
                let done = rel32(uc, d + 0x34);
                if uc.get_data_mut().trace { eprintln!("[singleton] classe {d:#x} meta={meta:#x} complétion={done:#x}"); }
                uc.get_data_mut().class_metas.insert(d, meta);
                let ctx = alloc(uc, 64, 16);
                uc.get_data_mut().cont_slot = meta;
                return Action::Call { target: done, args: [meta, ctx, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(|uc| { let m = uc.get_data_mut().cont_slot; Action::Ret2(m, 0) }) };
            }
            Action::Ret2(meta_for(uc, d), 0)
        },
        "_swift_initClassMetadata2" | "_swift_updateClassMetadata2" => |uc| {
            let (meta, n, types, offs) = (x(uc, 0), x(uc, 2), x(uc, 3), x(uc, 4));
            let ro = rd_u64(uc, meta + 0x20) & !7;
            let start = rd_u32(uc, ro + 4) as u64;
            let mut off = start.max(8);
            let mut al = 8u64;
            for i in 0..n {
                let lay = rd_u64(uc, types + i * 8);
                let (sz, a) = if lay == 0 { (8, 8) } else { (rd_u64(uc, lay), (rd_u32(uc, lay + 0x10) & 0xff) as u64 + 1) };
                off = align_up(off, a);
                wr_u64(uc, offs + i * 8, off);
                off += sz;
                al = al.max(a);
            }
            if uc.get_data_mut().trace { let v: Vec<u64> = (0..n).map(|i| rd_u64(uc, offs + i * 8)).collect(); eprintln!("[layout classe] meta={meta:#x} start={start:#x} offsets={v:x?}"); }
            let ivars = rd_u64(uc, ro + 0x30);
            if ivars != 0 {
                let cnt = rd_u32(uc, ivars + 4) as u64;
                let esz = (rd_u32(uc, ivars) & !3).max(32) as u64;
                for i in 0..cnt.min(n) {
                    let slot = rd_u64(uc, ivars + 8 + i * esz);
                    if slot != 0 {
                        let o = rd_u64(uc, offs + i * 8) as u32;
                        uc.mem_write(slot, &o.to_le_bytes()).ok();
                    }
                }
                if uc.get_data_mut().trace { eprintln!("[ivars] meta={meta:#x} ro={ro:#x} ivars={ivars:#x} count={cnt} fields={n}"); }
            }
            let end = align_up(off, al) as u32;
            uc.mem_write(meta + 0x30, &end.to_le_bytes()).ok();
            uc.mem_write(meta + 0x34, &((al - 1) as u16).to_le_bytes()).ok();
            Action::Ret2(0, 0)
        },
        "_swift_getWitnessTable" => |uc| { let (d, t) = (x(uc, 0), x(uc, 1)); Action::Ret(witness_table(uc, d, t)) },
        "_$s7SwiftUI3AppPAAE4mainyyFZ" => app_main,
        "_swift_getTypeByMangledNameInContextInMetadataState" | "_swift_getTypeByMangledNameInContextInMetadataState2" => |uc| {
            let (n, l) = (x(uc, 1), x(uc, 2));
            let l = if l > 0x1000 { 0x21 } else { l };
            Action::Ret(meta_from_mangled(uc, n, l))
        },
        "_swift_getTypeByMangledNameInContext" | "_swift_getTypeByMangledNameInContext2" => |uc| {
            let (n, l) = (x(uc, 0), x(uc, 1));
            let l = if l > 0x1000 { 0x21 } else { l };
            Action::Ret(meta_from_mangled(uc, n, l))
        },
        "_objc_opt_self" | "_objc_retain" | "_objc_autorelease" | "_objc_retainAutoreleasedReturnValue" | "_objc_autoreleaseReturnValue"
        | "_objc_retainAutorelease" | "_objc_retainAutoreleaseReturnValue" | "_objc_unsafeClaimAutoreleasedReturnValue" => |uc| Action::Ret(x(uc, 0)),
        "_objc_release" => |_| Action::Void,
        "_objc_msgSend" => crate::objc::msg_send,
        "_objc_msgSendSuper2" => crate::objc::msg_send_super,
        "_objc_msgSendSuper" => crate::objc::msg_send_super_direct,
        "_objc_allocateClassPair" => crate::objc::allocate_class_pair,
        "_objc_registerClassPair" | "_objc_enumerationMutation" | "_objc_release_x1" | "_objc_release_x9" => |_| Action::Void,
        "_class_addIvar" => crate::objc::class_add_ivar,
        "_class_getInstanceVariable" => crate::objc::class_get_instance_variable,
        "_ivar_getOffset" => crate::objc::ivar_get_offset,
        "_class_isMetaClass" => crate::objc::class_is_meta,
        "_class_getInstanceMethod" => crate::objc::class_get_instance_method,
        "_object_getClassName" => crate::objc::object_get_class_name,
        "_sel_getName" | "_objc_retainBlock" => |uc| Action::Ret(x(uc, 0)),
        "_protocol_getMethodDescription" => crate::objc::protocol_get_method_description,
        "_objc_storeWeak" => |uc| { let (l, o) = (x(uc, 0), x(uc, 1)); wr_u64(uc, l, o); Action::Ret(o) },
        "_objc_loadWeakRetained" => |uc| { let l = x(uc, 0); Action::Ret(rd_u64(uc, l)) },
        "_objc_destroyWeak" => |uc| { let l = x(uc, 0); wr_u64(uc, l, 0); Action::Void },
        "__ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE6appendEPKc" => crate::cxx::string_append_cstr,
        "__ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE6appendEPKcm" => crate::cxx::string_append_n,
        "__ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE9push_backEc" => crate::cxx::string_push_back,
        "__ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE7reserveEm" => crate::cxx::string_reserve,
        "_swift_getGenericMetadata" => get_generic_metadata,
        "_swift_checkMetadataState" => |uc| Action::Ret2(x(uc, 1), 0),
        "__ZNSt3__19to_stringEi" => crate::cxx::to_string_i32,
        "__ZNSt3__19to_stringEj" => crate::cxx::to_string_u32,
        "__ZNSt3__19to_stringEl" | "__ZNSt3__19to_stringEx" => crate::cxx::to_string_i64,
        "__ZNSt3__19to_stringEm" | "__ZNSt3__19to_stringEy" => crate::cxx::to_string_u64,
        "_vsnprintf" => crate::cxx::vsnprintf,
        "_snprintf" => crate::cxx::snprintf,
        "_sprintf" => crate::cxx::sprintf,
        "_memcmp" => |uc| {
            let n = x(uc, 2) as usize;
            let (mut a, mut b) = (vec![0u8; n], vec![0u8; n]);
            uc.mem_read(x(uc, 0), &mut a).ok();
            uc.mem_read(x(uc, 1), &mut b).ok();
            let r = a.iter().zip(&b).find(|(p, q)| p != q).map(|(p, q)| *p as i64 - *q as i64).unwrap_or(0);
            Action::Ret(r as u64)
        },
        "_$s7SwiftUI5ColorV_3red5green4blue7opacityA2C13RGBColorSpaceO_S4dtcfC" => crate::uikit::color_init_rgb,
        "_$sSo7UIColorC7SwiftUIEyAbC5ColorVcfC" => crate::uikit::uicolor_from_color,
        "_CGRectGetMidX" => |uc| crate::uikit::cg_rect(uc, 0),
        "_CGRectGetMidY" => |uc| crate::uikit::cg_rect(uc, 1),
        "_CGRectGetWidth" => |uc| crate::uikit::cg_rect(uc, 2),
        "_CGRectGetHeight" => |uc| crate::uikit::cg_rect(uc, 3),
        "_CGRectGetMinX" => |uc| crate::uikit::cg_rect(uc, 4),
        "_CGRectGetMinY" => |uc| crate::uikit::cg_rect(uc, 5),
        "_CGRectGetMaxX" => |uc| crate::uikit::cg_rect(uc, 6),
        "_CGRectGetMaxY" => |uc| crate::uikit::cg_rect(uc, 7),
        "_swift_getObjCClassFromMetadata" => |uc| Action::Ret(x(uc, 0)),
        "_swift_unknownObjectWeakInit" => |uc| { let (r, v) = (x(uc, 0), x(uc, 1)); wr_u64(uc, r, v); Action::Ret(r) },
        "_swift_unknownObjectWeakAssign" => |uc| { let (r, v) = (x(uc, 0), x(uc, 1)); wr_u64(uc, r, v); Action::Ret(r) },
        "__Block_copy" => |uc| { let b = x(uc, 0); Action::Ret(heap_block(uc, b)) },
        "__Block_release" => |_| Action::Void,
        "_$sSo17OS_dispatch_queueC8DispatchE4mainABvgZ" => |uc| { let q = crate::foundation::new_obj(uc, "OS_dispatch_queue", crate::foundation::HObj::FileManager); Action::Ret(q) },
        n if n.starts_with("_$sSo17OS_dispatch_queueC8DispatchE5async") => |uc| {
            let cands: Vec<u64> = (0..6).map(|i| x(uc, i)).collect();
            let mut blk = 0;
            for b in cands { if b > 0x2_0000_0000 { let f = rd_u64(uc, b + 16); if in_app(uc, f) { blk = b; break; } } }
            if blk == 0 { return Action::Void; }
            let f = rd_u64(uc, blk + 16);
            Action::Call { target: f, args: [blk, 0, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(|_| Action::Void) }
        },
        "_objc_alloc_init" => crate::objc::alloc_init,
        "_objc_opt_new" => crate::objc::alloc_init,
        "_objc_getClass" | "_objc_lookUpClass" => crate::objc::get_class,
        "_class_getName" => crate::objc::class_get_name,
        "_method_getName" => crate::objc::method_get_name,
        "_class_copyProtocolList" => crate::objc::copy_protocol_list,
        "_pthread_getspecific" => crate::objc::thread_specific_get,
        "_pthread_setspecific" => crate::objc::thread_specific_set,
        "_pthread_once" => |uc| {
            let (once, f) = (x(uc, 0), x(uc, 1));
            if rd_u64(uc, once) != 0 { return Action::Ret(0); }
            wr_u64(uc, once, 1);
            Action::Call { target: f, args: [0; 6], x8: 0, x20: 0, then: Some(|_| Action::Ret(0)) }
        },
        "_CFRetain" => |uc| Action::Ret(x(uc, 0)),
        "_CFStringGetFastestEncoding" => |_| Action::Ret(0x100),
        "_CFStringGetCharacters" => |uc| {
            let o = x(uc, 0);
            let (loc, len, buf) = (x(uc, 1) as usize, x(uc, 2) as usize, x(uc, 3));
            let u: Vec<u16> = crate::foundation::str_of(uc, o).unwrap_or_default().encode_utf16().skip(loc).take(len).collect();
            let bytes: Vec<u8> = u.iter().flat_map(|c| c.to_le_bytes()).collect();
            uc.mem_write(buf, &bytes).ok();
            Action::Void
        },
        "_CFStringCreateCopy" => |uc| Action::Ret(x(uc, 1)),
        "_CFStringGetLength" => |uc| { let o = x(uc, 0); Action::Ret(crate::foundation::str_of(uc, o).map(|s| s.encode_utf16().count() as u64).unwrap_or(0)) },
        "_CFRunLoopAddSource" | "_CFRunLoopAddTimer" | "__ZdlPvm" | "__ZdaPvm" => |_| Action::Void,
        "_objc_getProtocol" => crate::objc::get_protocol,
        "_object_getClass" => crate::objc::object_get_class,
        "_sel_registerName" | "_sel_getUid" => crate::objc::sel_register_name,
        "_class_getSuperclass" => crate::objc::class_get_superclass,
        "_class_getClassMethod" => crate::objc::class_get_class_method,
        "_method_getTypeEncoding" => crate::objc::method_get_type_encoding,
        "_class_addMethod" => crate::objc::class_add_method,
        "_class_copyMethodList" => crate::objc::class_copy_method_list,
        "_objc_getAssociatedObject" => crate::objc::get_associated_object,
        "_objc_setAssociatedObject" => crate::objc::set_associated_object,
        "__ZNSt3__112__next_primeEm" => |uc| {
            let mut n = x(uc, 0).max(2);
            loop {
                let mut d = 2u64;
                let mut prime = true;
                while d * d <= n { if n % d == 0 { prime = false; break; } d += 1; }
                if prime { break; }
                n += 1;
            }
            Action::Ret(n)
        },
        "__Znwm" | "__Znam" => |uc| { let n = x(uc, 0); Action::Ret(alloc(uc, n.max(1), 16)) },
        "__ZdlPv" | "__ZdaPv" => |_| Action::Void,
        "___cxa_atexit" => |_| Action::Ret(0),
        "_pthread_cond_init" | "__ZSt13set_terminatePFvvE" => |_| Action::Ret(0),
        "__ZNSt3__115recursive_mutexC1Ev" | "__ZNSt3__115__thread_structC1Ev" => |uc| Action::Ret(x(uc, 0)),
        "_bzero" => |uc| { let (p, n) = (x(uc, 0), x(uc, 1)); uc.mem_write(p, &vec![0u8; n as usize]).ok(); Action::Void },
        "_mmap" => |uc| { let n = x(uc, 1); Action::Ret(alloc(uc, n.max(1), 0x4000)) },
        "_class_addProtocol" => crate::objc::class_add_protocol,
        "_protocol_copyProtocolList" => crate::objc::protocol_copy_protocol_list,
        "_protocol_getName" => crate::objc::protocol_get_name,
        "__ZNSt3__16chrono12steady_clock3nowEv" => |uc| { uc.get_data_mut().now_ns += 1_000; Action::Ret(uc.get_data().now_ns) },
        "_CFAbsoluteTimeGetCurrent" => |uc| {
            let t = uc.get_data_mut().now_ns as f64 / 1e9;
            uc.reg_write(R::D0, t.to_bits()).ok();
            Action::Void
        },
        "_CFRunLoopGetMain" | "_CFRunLoopGetCurrent" | "_CFRunLoopSourceCreate" | "_CFRunLoopTimerCreate" => |uc| {
            let o = alloc(uc, 32, 16);
            Action::Ret(o)
        },
        "_CFRunLoopPerformBlock" => |uc| {
            let blk = x(uc, 2);
            if blk == 0 { return Action::Void; }
            let f = rd_u64(uc, blk + 16);
            Action::Call { target: f, args: [blk, 0, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(|_| Action::Void) }
        },
        "_dispatch_once" => |uc| {
            let (pred, blk) = (x(uc, 0), x(uc, 1));
            if rd_u64(uc, pred) != 0 { return Action::Void; }
            wr_u64(uc, pred, u64::MAX);
            let f = rd_u64(uc, blk + 16);
            Action::Call { target: f, args: [blk, 0, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(|_| Action::Void) }
        },
        "___cxa_guard_acquire" => |uc| {
            let g = x(uc, 0);
            let mut b = [0u8; 1];
            uc.mem_read(g, &mut b).ok();
            Action::Ret(if b[0] == 0 { 1 } else { 0 })
        },
        "___cxa_guard_release" => |uc| { let g = x(uc, 0); uc.mem_write(g, &[1]).ok(); Action::Void },
        "___cxa_guard_abort" => |_| Action::Void,
        "_os_log_create" => |uc| { let o = alloc(uc, 16, 16); Action::Ret(o) },
        "__ZNSt3__119__shared_mutex_baseC1Ev" => |uc| Action::Ret(x(uc, 0)),
        "_UIApplicationMain" => crate::objc::ui_application_main,
        "_MTLCreateSystemDefaultDevice" => |_| Action::Ret(0),
        "_objc_opt_class" => |uc| { let o = x(uc, 0); if o == 0 { Action::Ret(0) } else { Action::Ret(rd_u64(uc, o) & crate::objc::PTR_MASK) } },
        "_objc_autoreleasePoolPush" => |_| Action::Ret(0x1000),
        "_objc_autoreleasePoolPop" => |_| Action::Void,
        "_objc_claimAutoreleasedReturnValue" => |uc| Action::Ret(x(uc, 0)),
        "_NSStringFromClass" => |uc| { let c = x(uc, 0); let n = crate::objc::class_name(uc, c); Action::Ret(crate::foundation::new_str(uc, &n)) },
        "_dispatch_get_global_queue" => |uc| { let q = crate::foundation::new_obj(uc, "OS_dispatch_queue", crate::foundation::HObj::FileManager); Action::Ret(q) },
        "_dispatch_async" => |uc| {
            let blk = x(uc, 1);
            if blk == 0 { return Action::Void; }
            let f = rd_u64(uc, blk + 16);
            Action::Call { target: f, args: [blk, 0, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(|_| Action::Void) }
        },
        "_objc_alloc" => crate::objc::alloc_only,
        "_$sSS10FoundationE19_bridgeToObjectiveCSo8NSStringCyF" => crate::foundation::bridge_string,
        "_$sSa10FoundationE36_unconditionallyBridgeFromObjectiveCySayxGSo7NSArrayCSgFZ" => crate::foundation::bridge_array,
        "_swift_retain_n" | "_swift_release_n" => |uc| Action::Ret(x(uc, 0)),
        "_objc_release_x19" | "_objc_release_x20" | "_objc_release_x21" | "_objc_release_x22" | "_objc_release_x23" | "_objc_release_x24" | "_objc_release_x25" | "_objc_release_x26" | "_objc_release_x27" | "_objc_release_x28" => |_| Action::Void,
        "_swift_initStaticObject" => |uc| Action::Ret(x(uc, 1)),
        "_$s7SwiftUI11WindowGroupV2id5title11lazyContentACyxGSSSg_AA4TextVSgxyctcfC" => |uc| {
            let (f, ctx) = (x(uc, 6), x(uc, 7));
            let sp = uc.reg_read(R::SP).unwrap();
            let meta = rd_u64(uc, sp);
            let out = uc.reg_read(R::X8).unwrap();
            let a = &mut uc.get_data_mut().app;
            a.content_fn = f; a.content_ctx = ctx; a.content_meta = meta;
            wr_u64(uc, out, f);
            wr_u64(uc, out + 8, ctx);
            Action::Void
        },
        "_$s7SwiftUI12SceneBuilderV10buildBlockyxxAA0C0RzlFZ" => |uc| {
            let (src, meta) = (x(uc, 0), x(uc, 1));
            let out = uc.reg_read(R::X8).unwrap();
            let sz = size_of_meta(uc, meta);
            let mut b = vec![0u8; sz as usize];
            uc.mem_read(src, &mut b).ok();
            uc.mem_write(out, &b).ok();
            Action::Void
        },
        "__availability_version_check" => |_| Action::Ret(1),
        "_swift_getKeyPath" => |uc| {
            let p = alloc(uc, 0x20, 16);
            if uc.get_data_mut().trace { let mut raw = [0u8; 64]; uc.mem_read(x(uc, 0), &mut raw).ok(); eprintln!("[keypath] pattern {:#x} -> {p:#x}: {raw:02x?}", x(uc, 0)); }
            wr_u64(uc, p + 0x10, x(uc, 0));
            Action::Ret(p)
        },
        "_$s7Combine9PublishedV18_enclosingInstance7wrapped7storagexqd___s24ReferenceWritableKeyPathCyqd__xGAHyqd__ACyxGGtcRld__CluigZ" => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            if uc.get_data_mut().trace { eprintln!("[published] {:#x?}", (0..8).map(|i| x(uc, i)).collect::<Vec<_>>()); }
            let kf = keypath_field(uc, x(uc, 2), x(uc, 0));
            if uc.get_data_mut().trace { let vm = kf.and_then(|k| published_value_meta(uc, k.1)); let tn = vm.map(|m| type_name(uc, m)); let sz = vm.map(|m| size_of_meta(uc, m)); eprintln!("[published] field {kf:x?} vm {vm:x?} nom={tn:?} taille={sz:?}"); }
            if let Some((off, tref)) = kf {
                if let Some(vm) = published_value_meta(uc, tref) {
                    if std::env::var("IPART_EV").is_ok() { let ei = enum_info(uc, vm); eprintln!("[enum-info] {} {ei:?} {}", type_name(uc, vm), enum_case_names(uc, vm)); }
                    let sz = size_of_meta(uc, vm);
                    if sz > 0 && sz <= 65536 {
                        let mut b = vec![0u8; sz as usize];
                        let bx = rd_u64(uc, x(uc, 0) + off);
                        if bx != 0 { uc.mem_read(bx, &mut b).ok(); }
                        if uc.get_data_mut().trace { eprintln!("[published] instance={:#x} off={off:#x} valeur {b:02x?}", x(uc, 0)); }
                        uc.mem_write(out, &b).ok();
                        return Action::Void;
                    }
                }
            }
            let meta = x(uc, 3);
            let sz = if meta > 0x2_0000_0000 { size_of_meta(uc, meta) } else { 8 };
            if std::env::var("IPART_EV").is_ok() { let tn = type_name(uc, meta); eprintln!("[pub-get-fallback] meta={meta:#x} {tn} sz={sz} out={out:#x} kp={:#x}", x(uc, 2)); }
            let n = sz.min(65536) as usize;
            uc.mem_write(out, &vec![0u8; n]).ok();
            if sz == 8 {
                let e = crate::foundation::empty_array_storage(uc);
                wr_u64(uc, out, e);
            }
            Action::Void
        },
        "_$s7SwiftUI15SafeAreaRegionsV3allACvgZ" => |_| Action::Ret(0xffff_ffff),
        "_$s7SwiftUI4EdgeO3SetV3allAEvgZ" => |_| Action::Ret(0xf),
        n if n.starts_with("_$s7SwiftUI19_ConditionalContentVA2A") && n.contains("E7storageACyxq_GAC7StorageOyxq__G_tcfC") => |uc| {
            let (src, t, f) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let out = uc.reg_read(R::X8).unwrap();
            let sz = size_of_meta(uc, t).max(size_of_meta(uc, f)) + 1;
            if std::env::var("IPART_EV").is_ok() { let (a, b2) = (size_of_meta(uc, t), size_of_meta(uc, f)); let (n1, n2) = (type_name(uc, t), type_name(uc, f)); eprintln!("[cc] t={a} {n1} f={b2} {n2} out={out:#x}"); }
            let mut b = vec![0u8; sz.min(65536) as usize];
            uc.mem_read(src, &mut b).ok();
            uc.mem_write(out, &b).ok();
            Action::Void
        },
        "_objc_allocWithZone" => crate::objc::alloc_only,
        "_swift_getObjCClassMetadata" => |uc| Action::Ret(x(uc, 0)),
        n if n.starts_with("_objc_retain_x") => |uc| {
            let name = uc.get_data_mut().cur_name.clone();
            let r: u32 = name["_objc_retain_x".len()..].parse().unwrap_or(0);
            let v = uc.reg_read(R::X0 as i32 + r as i32).unwrap_or(0);
            Action::Ret(v)
        },
        "_$s7SwiftUI5StateV12wrappedValueACyxGx_tcfC" => |uc| {
            let (src, meta) = (x(uc, 0), x(uc, 1));
            let out = uc.reg_read(R::X8).unwrap();
            let sz = size_of_meta(uc, meta).min(65536);
            let mut b = vec![0u8; sz as usize];
            uc.mem_read(src, &mut b).ok();
            let bx = alloc(uc, sz + 16, 16);
            if std::env::var("IPART_EV").is_ok() { eprintln!("[state-init] out={out:#x} bx={bx:#x} sz={sz} meta={meta:#x}"); }
            uc.mem_write(bx, &b).ok();
            wr_u64(uc, out, bx);
            wr_u64(uc, out + 8, 0);
            Action::Void
        },
        "_$s7SwiftUI9LazyStateV12wrappedValueACyxGxyXA_tcfC" => |uc| {
            let (f, ctx, meta) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let out = uc.reg_read(R::X8).unwrap();
            let rec = alloc(uc, 32, 16);
            wr_u64(uc, rec, f);
            wr_u64(uc, rec + 8, ctx);
            wr_u64(uc, rec + 16, 0);
            wr_u64(uc, rec + 24, meta);
            let total = align_up(size_of_meta(uc, meta).min(65536).max(16) + 1, 8) + 8;
            uc.mem_write(out, &vec![0u8; total as usize]).ok();
            wr_u64(uc, out, rec);
            Action::Void
        },
        "_$s7SwiftUI11StateObjectV12wrappedValuexvg" => |uc| {
            let (f, ctx) = (x(uc, 0), x(uc, 1));
            if !in_app(uc, f) { return Action::Ret(f); }
            if let Some(o) = uc.get_data_mut().state_objects.get(&(f, ctx)).copied() { return Action::Ret(o); }
            uc.get_data_mut().cont_slot = f;
            uc.get_data_mut().cont_ctx = ctx;
            Action::Call { target: f, args: [ctx, 0, 0, 0, 0, 0], x8: 0, x20: ctx, then: Some(|uc| {
                let (f, ctx) = (uc.get_data_mut().cont_slot, uc.get_data_mut().cont_ctx);
                let obj = x(uc, 0);
                if uc.get_data_mut().trace { let mut raw = [0u8; 0x48]; uc.mem_read(obj, &mut raw).ok(); eprintln!("[stateobject] obj={obj:#x} {raw:02x?}"); }
                uc.get_data_mut().state_objects.insert((f, ctx), obj);
                Action::Ret(obj)
            }) }
        },
        "_$s7SwiftUI17EnvironmentObjectVACyxGycfC" => |_| Action::Ret2(0, 0),
        "_$s7Combine16ObservableObjectP7SwiftUIE16environmentStores15WritableKeyPathCyAD17EnvironmentValuesVxSgGvgZ" => |_| Action::Ret(0),
        "_$s7Combine9PublishedV12initialValueACyxGx_tcfC" => |uc| {
            let (src, meta) = (x(uc, 0), x(uc, 1));
            let out = uc.reg_read(R::X8).unwrap();
            let sz = size_of_meta(uc, meta).min(65536);
            let mut b = vec![0u8; sz as usize];
            uc.mem_read(src, &mut b).ok();
            if uc.get_data_mut().trace { eprintln!("[published init] dest={out:#x} meta={meta:#x} taille={sz} valeur={b:02x?}"); }
            let bx = alloc(uc, sz.max(8), 16);
            uc.mem_write(bx, &b).ok();
            wr_u64(uc, out, bx);
            wr_u64(uc, out + 8, 0);
            Action::Void
        },
        "_$s8Dispatch0A3QoSV11unspecifiedACvgZ" => |_| Action::Ret2(0, 0),
        "_$ss10SetAlgebraPyxqd__ncSTRd__7ElementQyd__ACRtzlufCTj" => |_| Action::Ret(0),
        "_$sSo17OS_dispatch_queueC8DispatchE5label3qos10attributes20autoreleaseFrequency6targetABSS_AC0D3QoSVAbCE10AttributesVAbCE011AutoreleaseI0OABSgtcfC" => |uc| { let p = alloc(uc, 64, 16); Action::Ret(p) },
        "_$s7Combine9PublishedV18_enclosingInstance7wrapped7storagexqd___s24ReferenceWritableKeyPathCyqd__xGAHyqd__ACyxGGtcRld__CluisZ" => |uc| {
            let (src, inst, kp) = (x(uc, 0), x(uc, 1), x(uc, 3));
            if let Some((off, tref)) = keypath_field(uc, kp, inst) {
                if let Some(vm) = published_value_meta(uc, tref) {
                    let sz = size_of_meta(uc, vm);
                    if sz > 0 && sz <= 65536 {
                        let mut b = vec![0u8; sz as usize];
                        uc.mem_read(src, &mut b).ok();
                        if std::env::var("IPART_EV").is_ok() { eprintln!("[pub set] inst={inst:#x} off={off:#x} {b:02x?}"); }
                        let mut bx = rd_u64(uc, inst + off);
                        if bx == 0 { bx = alloc(uc, sz.max(8), 16); wr_u64(uc, inst + off, bx); }
                        uc.mem_write(bx, &b).ok();
                    }
                }
            }
            Action::Void
        },
        "_$s7Combine9PublishedV18_enclosingInstance7wrapped7storagexqd___s24ReferenceWritableKeyPathCyqd__xGAHyqd__ACyxGGtcRld__CluiMZ" => |uc| {
            let (inst, kp) = (x(uc, 1), x(uc, 3));
            let mut cont = uc.get_data_mut().ret_stub;
            if cont == 0 {
                cont = 0x2_000f_0000;
                uc.mem_write(cont, &0xd65f03c0u32.to_le_bytes()).ok();
                uc.get_data_mut().ret_stub = cont;
            }
            let mut addr = alloc(uc, 64, 16);
            if let Some((off, tref)) = keypath_field(uc, kp, inst) {
                if let Some(vm) = published_value_meta(uc, tref) {
                    let sz = size_of_meta(uc, vm);
                    let mut bx = rd_u64(uc, inst + off);
                    if bx == 0 { bx = alloc(uc, sz.max(8), 16); wr_u64(uc, inst + off, bx); }
                    addr = bx;
                }
            }
            if std::env::var("IPART_EV").is_ok() { { let kf = keypath_field(uc, kp, inst); eprintln!("[pub modify] inst={inst:#x} kp={kp:#x} addr={addr:#x} kf={kf:x?}"); } }
            Action::Ret2(cont, addr)
        },
        "_$s7SwiftUI14ObservedObjectV12wrappedValueACyxGx_tcfC" => |uc| { let a = x(uc, 0); Action::Ret2(0, a) },
        "_swift_storeEnumTagMultiPayload" => |uc| {
            let (p, meta, tag) = (x(uc, 0), x(uc, 1), x(uc, 2));
            inject_tag(uc, p, meta, tag);
            Action::Void
        },
        "_swift_getEnumCaseMultiPayload" => |uc| {
            let (p, meta) = (x(uc, 0), x(uc, 1));
            if is_environment_content(uc, meta) { if let Some(tag) = crate::ui::resolve_environment_object(uc, p, meta) { return Action::Ret(tag); } }
            Action::Ret(enum_tag(uc, p, meta))
        },
        "_$s7SwiftUI10AppStorageV12wrappedValue_5storeACySSGSS_SSSo14NSUserDefaultsCSgtcSSRszlufC" => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let (a, b) = (x(uc, 0), x(uc, 1));
            wr_u64(uc, out, a);
            wr_u64(uc, out + 8, b);
            wr_u64(uc, out + 0x18, 0xA55A_0001);
            Action::Void
        },
        "_$s7SwiftUI10AppStorageV12wrappedValue_5storeACySdGSd_SSSo14NSUserDefaultsCSgtcSdRszlufC" => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let d = uc.reg_read(R::D0).unwrap_or(0);
            wr_u64(uc, out, d);
            wr_u64(uc, out + 0x18, 0xA55A_0002);
            Action::Void
        },
        "_$s10Foundation3URLV22appendingPathComponent_11isDirectoryACSS_SbtF" => |uc| {
            let (selfp, out, comp, dir) = (uc.reg_read(R::X20).unwrap(), uc.reg_read(R::X8).unwrap(), crate::foundation::swift_string(uc, x(uc, 0), x(uc, 1)), x(uc, 2) & 1 == 1);
            let base = rd_u64(uc, selfp);
            let made = crate::foundation::url_append(uc, base, &comp, dir);
            crate::foundation::write_url_value(uc, out, made);
            Action::Void
        },
        "_$s10Foundation3URLV4pathSSvg" => |uc| {
            let selfp = uc.reg_read(R::X20).unwrap();
            let text = crate::foundation::url_path(uc, rd_u64(uc, selfp));
            let (a, b) = make_swift_string(uc, &text);
            Action::Ret2(a, b)
        },
        n if n.starts_with("_$sSD10FoundationE36_unconditionallyBridgeFromObjectiveC") => |uc| Action::Ret(crate::foundation::empty_dictionary(uc)),
        "_$s10Foundation3URLV19_bridgeToObjectiveCSo5NSURLCyF" => |uc| { let s = uc.reg_read(R::X20).unwrap(); Action::Ret(rd_u64(uc, s)) },
        "_$s10Foundation22_convertNSErrorToErrorys0E0_pSo0C0CSgF" => |uc| { let e = x(uc, 0); Action::Ret(e) },
        n if n.starts_with("_$ss15_print_unlocked") => |_| Action::Void,
        "_$s10Foundation3URLV22appendingPathComponentyACSSF" => |uc| {
            let (selfp, out, comp) = (uc.reg_read(R::X20).unwrap(), uc.reg_read(R::X8).unwrap(), crate::foundation::swift_string(uc, x(uc, 0), x(uc, 1)));
            let base = rd_u64(uc, selfp);
            let made = crate::foundation::url_append(uc, base, &comp, false);
            crate::foundation::write_url_value(uc, out, made);
            Action::Void
        },
        "_$s10Foundation4DataV10contentsOf7optionsAcA3URLVh_So20NSDataReadingOptionsVtKcfC" => |uc| { uc.reg_write(R::X21, 0).ok(); Action::Ret2(0, 0xc000_0000_0000_0000) },
        "_$sSo7NSTimerC10FoundationE7publish5every9tolerance2on2in7optionsAbCE14TimerPublisherCSd_SdSgSo9NSRunLoopCSo0kL4ModeaAnCE16SchedulerOptionsVSgtFZ" => |uc| { let p = alloc(uc, 64, 16); Action::Ret(p) },
        "_$s7Combine20ConnectablePublisherPAAE11autoconnectAA10PublishersO11AutoconnectCy_xGyF" => |uc| { let p = alloc(uc, 64, 16); Action::Ret(p) },
        "_$s7SwiftUI28UIApplicationDelegateAdaptorVyACyxGxmcfC" => |uc| { let out = uc.reg_read(R::X8).unwrap(); uc.mem_write(out, &[0u8; 24]).ok(); Action::Void },
        _ => return crate::fils::lookup(name).or_else(|| crate::flux::lookup(name)).or_else(|| crate::net::lookup(name)).or_else(|| crate::ui::lookup(name)).or_else(|| crate::deroulement::lookup(name)),
    })
}

fn class_layout(uc: &mut Uc, desc: u64) -> Vec<(u64, u64, u64)> {
    let n = rd_u32(uc, desc + 0x24) as u64;
    let f = rel32(uc, desc + 16);
    let (mut off, mut res) = (16u64, vec![]);
    for i in 0..n {
        let rec = f + 16 + i * 12;
        let (tref, sz, a) = if rd_u32(uc, rec + 4) == 0 { (0, 8, 8) } else { let t = rel32(uc, rec + 4); let (sz, a) = info_of_mangled(uc, t); (t, sz, a) };
        off = align_up(off, a);
        res.push((off, tref, sz));
        off += sz;
    }
    res
}

fn class_fields(uc: &mut Uc, instance: u64) -> Option<(u64, Vec<(u64, u64)>)> {
    let meta = rd_u64(uc, instance);
    let desc = rd_u64(uc, meta + 0x40);
    if std::env::var("IPART_KP").is_ok() { eprintln!("[kp] instance={instance:#x} meta={meta:#x} desc={desc:#x}"); }
    if desc == 0 || !in_app(uc, desc) || rd_u32(uc, desc) & 0x1f != 16 { return None; }
    let vo = rd_u32(uc, desc + 0x28) as u64;
    let slots = meta + vo * 8;
    let res = class_layout(uc, desc).into_iter().map(|(o, t, _)| (o, t)).collect();
    Some((slots, res))
}

fn keypath_field(uc: &mut Uc, kp: u64, instance: u64) -> Option<(u64, u64)> {
    if std::env::var("IPART_KP").is_ok() { let w: Vec<u64> = (0..8).map(|i| rd_u64(uc, kp + i * 8)).collect(); eprintln!("[kp] mots {kp:#x}: {w:x?}"); }
    let pat = rd_u64(uc, kp + 0x10);
    if pat == 0 { return None; }
    let mut b = [0u8; 4];
    uc.mem_read(pat + 24, &mut b).ok()?;
    let h = u32::from_le_bytes(b);
    let kind = (h >> 24) & 0x7f;
    if kind != 1 && kind != 3 { return None; }
    let payload = h & 0x00ff_ffff;
    if std::env::var("IPART_KP").is_ok() { eprintln!("[kp] kp={kp:#x} pat={pat:#x} h={h:#x}"); }
    let (slots, fields) = class_fields(uc, instance)?;
    match payload {
        0xff_fffd => {
            uc.mem_read(pat + 28, &mut b).ok()?;
            let rel = i32::from_le_bytes(b) as i64;
            let mut target = (pat as i64 + 28 + rel) as u64;
            if target & 1 == 1 { target = rd_u64(uc, target & !1); }
            let meta = rd_u64(uc, instance);
            let ro = rd_u64(uc, meta + 0x20) & !7;
            let ivars = rd_u64(uc, ro + 0x30);
            if ivars != 0 {
                let cnt = rd_u32(uc, ivars + 4) as u64;
                let esz = (rd_u32(uc, ivars) & !3).max(32) as u64;
                for i in 0..cnt {
                    if rd_u64(uc, ivars + 8 + i * esz) == target {
                        let real = rd_u32(uc, target) as u64;
                        let tref = fields.get(i as usize).map(|f| f.1).unwrap_or(0);
                        return Some((real, tref));
                    }
                }
            }
            if std::env::var("IPART_KP").is_ok() { eprintln!("[kp] inst={instance:#x} target={target:#x} slots={slots:#x} n={}", fields.len()); }
            if in_app(uc, target) {
                let real = rd_u32(uc, target) as u64;
                if let Some(f) = fields.iter().find(|f| f.0 == real) { return Some((real, f.1)); }
            }
            if target < slots { return None; }
            fields.get(((target - slots) / 8) as usize).copied()
        }
        0xff_fffe => {
            uc.mem_read(pat + 28, &mut b).ok()?;
            let o = u32::from_le_bytes(b) as u64;
            fields.iter().find(|f| f.0 == o).copied()
        }
        0xff_ffff => None,
        n => fields.iter().find(|f| f.0 == n as u64).copied(),
    }
}

fn published_value_meta(uc: &mut Uc, typeref: u64) -> Option<u64> {
    if typeref == 0 { return None; }
    let gm = meta_from_mangled(uc, typeref, 0x4000);
    uc.get_data_mut().gargs.get(&gm).and_then(|a| a.first().copied())
}

fn enum_case_names(uc: &mut Uc, meta: u64) -> String {
    let d = desc_of(uc, meta);
    if d == 0 || !in_app(uc, d) { return String::new(); }
    let fd = (d as i64 + 0x10 + rd_u32(uc, d + 0x10) as i32 as i64) as u64;
    let n = rd_u32(uc, fd + 0xc) as u64;
    let mut out = vec![];
    for i in 0..n {
        let r = fd + 0x10 + i * 0xc;
        let fl = rd_u32(uc, r);
        let na = (r as i64 + 8 + rd_u32(uc, r + 8) as i32 as i64) as u64;
        let mut b = [0u8; 24];
        uc.mem_read(na, &mut b).ok();
        let e = b.iter().position(|c| *c == 0).unwrap_or(24);
        out.push(format!("{}{}", String::from_utf8_lossy(&b[..e]), if fl & 2 != 0 { "(indirect)" } else if rd_u32(uc, r + 4) != 0 { "(payload)" } else { "" }));
    }
    out.join(",")
}

fn enum_info(uc: &mut Uc, meta: u64) -> Option<(u64, u64)> {
    let d = desc_of(uc, meta);
    if d == 0 || !in_app(uc, d) || rd_u32(uc, d) & 0x1f != 18 { return None; }
    Some(((rd_u32(uc, d + 0x14) & 0xff_ffff) as u64, rd_u32(uc, d + 0x18) as u64))
}

fn inject_tag(uc: &mut Uc, p: u64, meta: u64, tag: u64) {
    let sz = size_of_meta(uc, meta);
    if uc.get_data_mut().trace { let tn = type_name(uc, meta); let ga = uc.get_data_mut().gargs.get(&meta).cloned(); eprintln!("[inject] meta={meta:#x} nom={tn} taille={sz} args={ga:x?} tag={tag}"); }
    match enum_info(uc, meta) {
        Some((np, _)) if np > 1 && sz > 1 && sz < 4096 => {
            if tag < np {
                uc.mem_write(p + sz - 1, &[tag as u8]).ok();
            } else {
                let mut b = vec![0u8; sz as usize];
                b[..4].copy_from_slice(&((tag - np) as u32).to_le_bytes());
                b[sz as usize - 1] = np as u8;
                uc.mem_write(p, &b).ok();
            }
        }
        _ if sz > 1 && sz < 4096 && is_cc_storage(uc, meta) => {
            uc.mem_write(p + sz - 1, &[tag as u8]).ok();
        }
        _ if meta == uc.get_data_mut().nw_endpoint_meta && sz > 1 => {
            uc.mem_write(p + sz - 1, &[tag as u8]).ok();
        }
        _ => {
            let n = sz.min(8) as usize;
            uc.mem_write(p, &tag.to_le_bytes()[..n]).ok();
        }
    }
}

fn is_cc_storage(uc: &mut Uc, meta: u64) -> bool {
    let d = desc_of(uc, meta);
    uc.get_data_mut().data_names.get(&d).map_or(false, |n| n.contains("_ConditionalContentV7StorageOMn") || n.contains("11EnvironmentV7ContentOMn") || n.contains("9LazyStateV7StorageOMn"))
}

pub fn is_environment_content(uc: &mut Uc, meta: u64) -> bool {
    let d = desc_of(uc, meta);
    uc.get_data_mut().data_names.get(&d).map_or(false, |n| n.contains("11EnvironmentV7ContentOMn"))
}

pub fn enum_tag(uc: &mut Uc, p: u64, meta: u64) -> u64 {
    let sz = size_of_meta(uc, meta);
    match enum_info(uc, meta) {
        Some((np, _)) if np > 1 && sz > 1 && sz < 4096 => {
            let mut t = [0u8; 1];
            uc.mem_read(p + sz - 1, &mut t).ok();
            if (t[0] as u64) < np { t[0] as u64 } else { np + rd_u32(uc, p) as u64 }
        }
        _ if sz > 1 && sz < 4096 && is_cc_storage(uc, meta) => {
            let mut t = [0u8; 1];
            uc.mem_read(p + sz - 1, &mut t).ok();
            t[0] as u64
        }
        _ if meta == uc.get_data_mut().nw_endpoint_meta && sz > 1 => {
            let mut t = [0u8; 1];
            uc.mem_read(p + sz - 1, &mut t).ok();
            t[0] as u64
        }
        _ => {
            let ext = meta == uc.get_data_mut().nw_state_meta;
            if ext { let mut t = [0u8; 1]; uc.mem_read(p, &mut t).ok(); if std::env::var("IPART_EV").is_ok() { eprintln!("[enumtag ext] p={p:#x} tag={}", t[0]); } t[0] as u64 } else { 0 }
        }
    }
}

pub fn align_of_meta(uc: &Uc, meta: u64) -> u64 {
    if is_class_meta(uc, meta) { return 8; }
    let vwt = rd_u64(uc, meta.wrapping_sub(8));
    (rd_u32(uc, vwt + 0x50) as u64 & 0xff) + 1
}

pub fn array_element_meta(uc: &mut Uc, m: u64) -> u64 {
    uc.get_data_mut().gargs.get(&m).and_then(|a| a.first().copied()).unwrap_or(m)
}

pub fn meta_stride(uc: &Uc, m: u64) -> u64 {
    if m < 0x1_0000_0000 || is_class_meta(uc, m) { return 8; }
    rd_u64(uc, rd_u64(uc, m - 8) + 0x48)
}

pub fn size_of_meta(uc: &Uc, meta: u64) -> u64 {
    if is_class_meta(uc, meta) { return 8; }
    let vwt = rd_u64(uc, meta.wrapping_sub(8));
    rd_u64(uc, vwt + 0x40)
}

pub fn rel32(uc: &Uc, a: u64) -> u64 {
    let mut b = [0u8; 4];
    uc.mem_read(a, &mut b).ok();
    a.wrapping_add(i32::from_le_bytes(b) as i64 as u64)
}
pub fn rd_u32(uc: &Uc, a: u64) -> u32 {
    let mut b = [0u8; 4];
    uc.mem_read(a, &mut b).ok();
    u32::from_le_bytes(b)
}
fn niveau_hierarchique(niveau: u8) -> &'static str {
    match niveau { 0 => "primary", 1 => "secondary", 2 => "tertiary", _ => "quaternary" }
}

pub fn align_up(v: u64, a: u64) -> u64 { (v + a - 1) & !(a - 1) }

pub fn in_app(uc: &mut Uc, a: u64) -> bool {
    let (b, l) = uc.get_data_mut().app_range;
    a >= b && a < b + l
}

fn info_of_import(name: &str) -> (u64, u64) {
    if name.contains("7CGPointV") || name.contains("6CGSizeV") || name.contains("8CGVectorV") { (16, 8) }
    else if name.contains("6CGRectV") { (32, 8) }
    else if name.contains("NWEndpointO4HostO") { (16, 8) }
    else if name.contains("NWEndpointO4PortV") { (2, 2) }
    else if name.contains("NWEndpointOM") { (64, 8) }
    else if name.contains("7CGFloatV")
        || name.contains("s5Int64V") || name.contains("s6UInt64V")
        || name.contains("s3IntVM") || name.contains("s4UIntVM")
        || name.contains("s6DoubleV") || name.contains("10Foundation4DateV")
        || matches!(name, "_$sSiN" | "_$sSuN" | "_$sSdN" | "_$sSiMn" | "_$sSuMn" | "_$sSdMn")
    { (8, 8) }
    else if name.contains("s5Int32V") || name.contains("s6UInt32V") || name.contains("s5FloatV") || matches!(name, "_$sSfN" | "_$sSfMn") { (4, 4) }
    else if name.contains("s5Int16V") || name.contains("s6UInt16V") { (2, 2) }
    else if name.contains("s4Int8V") || name.contains("s5UInt8V") || name.contains("s4BoolV") || matches!(name, "_$sSbN" | "_$sSbMn") { (1, 1) }
    else if name.contains("10Foundation4UUIDV") { (16, 1) }
    else if name.contains("12SHA256DigestV") || name.contains("6DigestV") { (32, 8) }
    else if name.contains("9CryptoKit6SHA256V") { (104, 8) }
    else if name.contains("16IndexingIteratorV") { (24, 8) }
    else if name.contains("StateObjectVMn") { (17, 8) }
    else if name.contains("ColorScheme") || name.contains("LayoutDirection") { (1, 1) }
    else if name.contains("StackLayoutVMn") { (17, 8) }
    else if name.contains("SwiftUI5ImageVMn") || name.contains("SwiftUI4FontVMn") || name.contains("SwiftUI5ColorVMn") { (8, 8) }
    else if name.contains("SwiftUI4TextVMn") { (32, 8) }
    else if name.contains("SwiftUI9RectangleVMn") || name.contains("SwiftUI6CircleVMn") || name.contains("SwiftUI7DividerVMn")
        || name.contains("TintShapeStyleVMn") || name.contains("SeparatorShapeStyleVMn")
        || name.contains("PlainButtonStyleVMn") || name.contains("BorderedButtonStyleVMn")
        || name.contains("SegmentedPickerStyleVMn") || name.contains("PlaceholderContentViewVMn") { (0, 1) }
    else if name.contains("SwiftUI7CapsuleVMn") || name.contains("SwiftUI8MaterialVMn") { (1, 1) }
    else if name.contains("SwiftUI14LinearGradientVMn") { (40, 8) }
    else if name.contains("SwiftUI5GlassVMn") || name.contains("SwiftUI4PathV") || name.contains("GraphicsContextV7ShadingV") || name.contains("GraphicsContextV6FilterV") { (8, 8) }
    else if name.contains("GradientV4StopV") { (16, 8) }
    else if name.contains("SwiftUI11StrokeStyleVMn") { (48, 8) }
    else if name.contains("SwiftUI16RoundedRectangleVMn") { (17, 8) }
    else if let Some(sz) = real_leaf_size(name) { (sz, 8) }
    else if name.contains("EmptyViewVMn") || name.contains("TextAlignmentOMn") { (1, 1) }
    else if name.contains("RoundedBorderTextFieldStyleVMn") || name.contains("BorderedProminentButtonStyleVMn") { (0, 1) }
    else if name.contains("_FlexFrameLayoutVMn") { (112, 8) }
    else if name.contains("21DeveloperToolsSupport13ImageResourceVMn") { (24, 8) }
    else if name.contains("_PaddingLayoutVMn") { (48, 8) }
    else if name.contains("_AppearanceActionModifierVMn") { (32, 8) }
    else { (16, 8) }
}

fn info_of_mangled(uc: &mut Uc, addr: u64) -> (u64, u64) {
    let mut b = [0u8; 2];
    uc.mem_read(addr, &mut b).ok();
    if uc.get_data_mut().trace { eprintln!("[mangled] at {addr:#x} first={:#x}", b[0]); }
    match b[0] {
        1 => { let d = rel32(uc, addr + 1); info_of_descriptor(uc, d) }
        2 => {
            let slot = rel32(uc, addr + 1);
            let p = rd_u64(uc, slot);
            if uc.get_data_mut().trace { eprintln!("[mangled]  slot={slot:#x} p={p:#x} name={:?}", uc.get_data_mut().data_names.get(&p)); }
            if in_app(uc, p) { return info_of_descriptor(uc, p); }
            match uc.get_data_mut().data_names.get(&p).cloned() { Some(n) => info_of_import(&n), None => (8, 8) }
        }
        b'S' => match b[1] { b'b' => (1, 1), b'i' | b'u' | b'd' => (8, 8), b'f' => (4, 4), b'S' => (16, 8), _ => (8, 8) },
        _ => (8, 8),
    }
}

fn info_of_descriptor(uc: &mut Uc, d: u64) -> (u64, u64) {
    if let Some(v) = uc.get_data_mut().layouts.get(&d) { return *v; }
    let r = struct_layout(uc, d).0;
    uc.get_data_mut().layouts.insert(d, r);
    r
}

fn struct_layout(uc: &mut Uc, d: u64) -> ((u64, u64), Vec<u32>) {
    let kind = rd_u32(uc, d) & 0x1f;
    if !in_app(uc, d) {
        let n = uc.get_data_mut().data_names.get(&d).cloned().unwrap_or_default();
        return (info_of_import(&n), vec![]);
    }
    match kind {
        17 => {
            let n = rd_u32(uc, d + 20) as u64;
            let f = rel32(uc, d + 16);
            let (mut off, mut al, mut offs) = (0u64, 1u64, vec![]);
            for i in 0..n {
                let rec = f + 16 + i * 12;
                let (sz, a) = if rd_u32(uc, rec + 4) == 0 { (8, 8) } else { let t = rel32(uc, rec + 4); let m = meta_from_mangled(uc, t, 0x4000); if m > 0x2_0000_0000 { meta_size_align(uc, m) } else { info_of_mangled(uc, t) } };
                off = align_up(off, a);
                offs.push(off as u32);
                off += sz;
                al = al.max(a);
            }
            ((off, al), offs)
        }
        18 => {
            let np = (rd_u32(uc, d + 0x14) & 0xff_ffff) as u64;
            let ne = rd_u32(uc, d + 0x18) as u64;
            let f = rel32(uc, d + 16);
            let (mut maxp, mut al) = (0u64, 1u64);
            for i in 0..np {
                let rec = f + 16 + i * 12;
                if rd_u32(uc, rec + 4) == 0 { continue; }
                let t = rel32(uc, rec + 4);
                let (sz, a) = info_of_mangled(uc, t);
                maxp = maxp.max(sz);
                al = al.max(a);
            }
            let size = if np == 0 { if ne > 1 { 1 } else { 0 } } else if np == 1 { maxp } else { maxp + 1 };
            ((size, al), vec![])
        }
        _ => ((8, 8), vec![]),
    }
}

pub fn make_meta(uc: &mut Uc, desc: u64, size: u64, align: u64, offs: &[u32]) -> u64 {
    make_meta_at(uc, desc, size, align, offs, 0x10)
}

pub fn make_meta_at(uc: &mut Uc, desc: u64, size: u64, align: u64, offs: &[u32], start: u64) -> u64 {
    let block = alloc(uc, 0x200, 16);
    fill_meta(uc, block, size, align, desc);
    let m = block + META_OFFSET;
    if desc == 0 && std::env::var("IPART_MK").is_ok() { let cn = uc.get_data_mut().cur_name.clone(); eprintln!("[mk0] {m:#x} size={size} align={align} par {cn}"); }
    for (i, o) in offs.iter().enumerate() { uc.mem_write(m + start + i as u64 * 4, &o.to_le_bytes()).ok(); }
    m
}

pub const META_OFFSET: u64 = 0x80;

fn fill_meta(uc: &mut Uc, block: u64, size: u64, align: u64, desc: u64) {
    let m = block + META_OFFSET;
    let h = uc.get_data_mut();
    let (copy, destroy, tag, inject) = (h.stub_by_name["__vw_copy"], h.stub_by_name["__vw_destroy"], h.stub_by_name["__vw_enumtag"], h.stub_by_name["__vw_inject"]);
    let (getsp, storesp) = (h.stub_by_name["__vw_getsp"], h.stub_by_name["__vw_storesp"]);
    for (i, v) in [copy, destroy, copy, copy, copy, copy, getsp, storesp].iter().enumerate() { wr_u64(uc, block + i as u64 * 8, *v); }
    wr_u64(uc, block + 0x58, tag);
    wr_u64(uc, block + 0x60, destroy);
    wr_u64(uc, block + 0x68, inject);
    wr_u64(uc, block + 0x40, size);
    wr_u64(uc, block + 0x48, align_up(size.max(1), align));
    uc.mem_write(block + 0x50, &((align - 1) as u32).to_le_bytes()).ok();
    wr_u64(uc, m - 8, block);
    wr_u64(uc, m, 0x200);
    wr_u64(uc, m + 8, desc);
}

const OPAQUE_TYPE_KIND: u32 = 4;
const LAZY_STATE_INLINE_TAG: u8 = 1;

pub fn desc_of(uc: &mut Uc, meta: u64) -> u64 {
    if in_app(uc, meta) { rd_u64(uc, meta + 0x40) } else { rd_u64(uc, meta + 8) }
}

fn static_class_meta(uc: &mut Uc, d: u64) -> Option<u64> {
    let (base, len) = uc.get_data_mut().app_range;
    let mut image = vec![0u8; len as usize];
    uc.mem_read(base, &mut image).ok()?;
    let needle = d.to_le_bytes();
    let mut k = 0x40usize;
    while k + 8 <= image.len() {
        if image[k..k + 8] == needle {
            let meta = base + k as u64 - 0x40;
            let data = rd_u64(uc, meta + 0x20);
            if data & 3 != 0 && in_app(uc, data & !7) { return Some(meta); }
        }
        k += 8;
    }
    None
}

pub fn meta_for(uc: &mut Uc, d: u64) -> u64 {
    if let Some(m) = uc.get_data_mut().metas.get(&d) { return *m; }
    if let Some(m) = uc.get_data_mut().class_metas.get(&d).copied() { return m; }
    if in_app(uc, d) && rd_u32(uc, d) & 0x1f == 16 {
        if let Some(m) = static_class_meta(uc, d) {
            uc.get_data_mut().class_metas.insert(d, m);
            return m;
        }
    }
    if in_app(uc, d) && rd_u32(uc, d) & 0x1f == 16 && (rd_u32(uc, d) >> 16) & 3 == 1 {
        let m = rel32(uc, d + 0x30);
        uc.get_data_mut().class_metas.insert(d, m);
        return m;
    }
    if in_app(uc, d) && rd_u32(uc, d) & 0x1f == 4 && rd_u32(uc, d) & 0x80 == 0 {
        let name_addr = rel32(uc, d + 8);
        let m = meta_from_mangled(uc, name_addr, 0x4000);
        if std::env::var("IPART_MFM").is_ok() { let n = type_name(uc, m); eprintln!("[opaque-app] desc={d:#x} -> {m:#x} {n}"); }
        uc.get_data_mut().metas.insert(d, m);
        return m;
    }
    let ((size, align), offs) = struct_layout(uc, d);
    if std::env::var("IPART_MFM").is_ok() { let k = rd_u32(uc, d); eprintln!("[layout] desc={d:#x} flags={k:#x} size={size} align={align} app={}", in_app(uc, d)); }
    if uc.get_data_mut().trace { eprintln!("[meta] desc={d:#x} size={size} align={align} offs={offs:?}"); }
    let m = make_meta(uc, d, size, align, &offs);
    uc.get_data_mut().metas.insert(d, m);
    m
}

fn is_class_meta(uc: &Uc, meta: u64) -> bool {
    uc.get_data().class_metas.values().any(|m| *m == meta)
}

fn meta_size_align(uc: &Uc, m: u64) -> (u64, u64) {
    if m < 0x1_0000_0000 || is_class_meta(uc, m) { return (8, 8); }
    let vwt = rd_u64(uc, m - 8);
    (rd_u64(uc, vwt + 0x40), (rd_u32(uc, vwt + 0x50) & 0xff) as u64 + 1)
}

fn real_leaf_size(name: &str) -> Option<u64> {
    const T: &[(&str, u64)] = &[
        ("_AspectRatioLayoutVMn", 10),
        ("18LocalizedStringKeyVMn", 32),
        ("HierarchicalShapeStyleVMn", 1),
        ("_FrameLayoutVMn", 48),
        ("_SafeAreaRegionsIgnoringLayoutVMn", 5),
        ("_OverlayStyleModifierVMn", 17),
        ("_OpacityEffectVMn", 8),
        ("_OffsetEffectVMn", 16),
        ("_ScaleEffectVMn", 32),
        ("_AllowsHitTestingModifierVMn", 1),
        ("_AppearanceActionModifierVMn", 32),
        ("_TaskModifierVMn", 32),
        ("_TaskModifier2VMn", 32),
        ("_TaskValueModifierVMn", 32),
        ("_TaskValueModifier2VMn", 32),
        ("SceneStorageVMn", 56),
        ("10AppStorageVMn", 56),
        ("5StateVMn", 16),
        ("UIApplicationDelegateAdaptorVMn", 16),
        ("11StateObjectVMn", 17),
        ("17EnvironmentObjectVMn", 16),
        ("14ObservedObjectVMn", 16),
    ];
    T.iter().find(|(k, _)| name.contains(k)).map(|(_, v)| *v)
}

const REFERENCE_DATE_UNIX: f64 = 978_307_200.0;

fn minimum_merge_run_length(mut count: u64) -> u64 {
    while count >= 64 { count = count.div_ceil(2); }
    count
}

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn fresh_uuid(uc: &mut Uc) -> (u64, u64) {
    let h = uc.get_data_mut();
    h.uuid_counter += 1;
    let mut st = h.now_ns ^ h.uuid_counter.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    let (mut a, mut b) = (splitmix(&mut st), splitmix(&mut st));
    a = (a & 0xFFFF_FFFF_FFFF_0FFF) | 0x0000_0000_0000_4000;
    b = (b & 0x3FFF_FFFF_FFFF_FFFF) | 0x8000_0000_0000_0000;
    let bytes: Vec<u8> = a.to_be_bytes().into_iter().chain(b.to_be_bytes()).collect();
    (u64::from_le_bytes(bytes[..8].try_into().unwrap()), u64::from_le_bytes(bytes[8..].try_into().unwrap()))
}

fn format_uuid(lo: u64, hi: u64) -> String {
    let b: Vec<u8> = lo.to_le_bytes().into_iter().chain(hi.to_le_bytes()).collect();
    let h = |r: std::ops::Range<usize>| b[r].iter().map(|v| format!("{v:02X}")).collect::<String>();
    format!("{}-{}-{}-{}-{}", h(0..4), h(4..6), h(6..8), h(8..10), h(10..16))
}

const ENGINE_OS_VERSION: (u64, u64, u64) = (18, 0, 0);

fn task_priority(name: &str) -> Option<u64> {
    let tail = name.strip_prefix("_$sScP")?.strip_suffix("ScPvgZ")?;
    match tail.trim_start_matches(|c: char| c.is_ascii_digit()) {
        "userInitiated" | "high" => Some(0x19),
        "medium" => Some(0x15),
        "utility" | "low" => Some(0x11),
        "background" => Some(0x09),
        _ => None,
    }
}

fn lazy_state_layout(name: &str, sa: &[(u64, u64)]) -> Option<(u64, u64)> {
    if sa.len() != 1 { return None; }
    let storage = (sa[0].0.max(16) + 1, sa[0].1.max(8));
    if name.contains("9LazyStateV7StorageOMn") {
        Some(storage)
    } else if name.contains("9LazyStateVMn") {
        Some((align_up(storage.0, 8) + 8, storage.1))
    } else {
        None
    }
}


fn app_generic_struct(uc: &mut Uc, d: u64, args: Vec<u64>) -> u64 {
    let n = rd_u32(uc, d + 20) as u64;
    let f = rel32(uc, d + 16);
    let saved = std::mem::replace(&mut uc.get_data_mut().gctx, args.clone());
    let (mut off, mut al, mut offs) = (0u64, 1u64, vec![]);
    for i in 0..n {
        let rec = f + 16 + i * 12;
        let (sz, a) = if rd_u32(uc, rec + 4) == 0 { (8, 8) } else {
            let t = rel32(uc, rec + 4);
            let m = meta_from_mangled(uc, t, 0x4000);
            if m > 0x2_0000_0000 { meta_size_align(uc, m) } else { (8, 8) }
        };
        off = align_up(off, a);
        offs.push(off as u32);
        off += sz;
        al = al.max(a);
    }
    uc.get_data_mut().gctx = saved;
    let start = rd_u32(uc, d + 0x18) as u64 * 8;
    let m = make_meta_at(uc, d, off, al, &offs, start);
    if uc.get_data_mut().trace { eprintln!("[meta-app] desc={d:#x} args={args:x?} size={off} offs={offs:?} start={start:#x}"); }
    for (i, a) in args.iter().enumerate() { wr_u64(uc, m + 0x10 + 8 * i as u64, *a); }
    uc.get_data_mut().gargs.insert(m, args);
    m
}

fn generic_meta(uc: &mut Uc, d: u64, args: Vec<u64>) -> u64 {
    let key = format!("{d:x}{args:x?}");
    if let Some(m) = uc.get_data_mut().gmetas.get(&key) { return *m; }
    let name = uc.get_data_mut().data_names.get(&d).cloned().unwrap_or_default();
    if name.is_empty() && in_app(uc, d) && rd_u32(uc, d) & 0x1f == 17 {
        let m = app_generic_struct(uc, d, args);
        uc.get_data_mut().gmetas.insert(key, m);
        return m;
    }
    let sa: Vec<(u64, u64)> = args.iter().map(|a| meta_size_align(uc, *a)).collect();
    let (size, align) = if name.contains("ModifiedContentVMn") && sa.len() == 2 {
        let off = align_up(sa[0].0, sa[1].1);
        (off + sa[1].0, sa[0].1.max(sa[1].1))
    } else if name.contains("_EnvironmentKeyWritingModifierVMn") && sa.len() == 1 {
        let off = align_up(8, sa[0].1);
        (off + sa[0].0, 8u64.max(sa[0].1))
    } else if name.contains("7SwiftUI5LabelVMn") && sa.len() == 2 {
        let off = align_up(sa[0].0, sa[1].1);
        (off + sa[1].0, sa[0].1.max(sa[1].1))
    } else if let Some(l) = lazy_state_layout(&name, &sa) {
        l
    } else if name.contains("_ForegroundStyleModifierVMn") && sa.len() == 1 {
        sa[0]
    } else if name.contains("_ClipEffectVMn") && sa.len() == 1 {
        (sa[0].0 + 2, sa[0].1.max(1))
    } else if name.contains("_BackgroundStyleModifierVMn") && sa.len() == 1 {
        (sa[0].0 + 1, sa[0].1.max(1))
    } else if name.contains("_InsettableBackgroundShapeModifierVMn") && sa.len() == 2 {
        (align_up(sa[0].0, sa[1].1) + sa[1].0 + 1, sa[0].1.max(sa[1].1))
    } else if name.contains("7SwiftUI7ForEachVMn") && sa.len() == 3 {
        (align_up(sa[0].0, 8) + 24, 8u64)
    } else if name.contains("7SwiftUI10ScrollViewVMn") && sa.len() == 1 {
        (sa[0].0 + 2, sa[0].1.max(1))
    } else if name.contains("Combine9PublishedVMn") {
        (16u64, 8u64)
    } else if name.contains("GeometryReaderVMn") || name.contains("7SwiftUI6CanvasVMn") {
        (16u64, 8u64)
    } else if name.contains("_ShapeViewVMn") && sa.len() == 2 {
        (align_up(sa[0].0, sa[1].1) + sa[1].0 + 2, sa[0].1.max(sa[1].1))
    } else if name.contains("22PlaceholderContentViewVMn") {
        (0u64, 1u64)
    } else if let Some(sz) = real_leaf_size(&name) {
        (sz, 8u64)
    } else if name.contains("SubscriptionViewVMn") && sa.len() == 2 {
        (sa[1].0 + sa[0].0 + 48, 8)
    } else if (name.contains("7SwiftUI6VStackVMn") || name.contains("7SwiftUI6HStackVMn") || name.contains("7SwiftUI6ZStackVMn")) && sa.len() == 1 {
        (align_up(17, sa[0].1.max(1)) + sa[0].0, 8)
    } else if name.contains("TupleViewVMn") && sa.len() == 1 {
        (sa[0].0, sa[0].1)
    } else if name.contains("7SwiftUI9LazyVGridVMn") && sa.len() == 1 {
        (32 + sa[0].0, sa[0].1.max(8))
    } else if name.contains("QOMQ") && !sa.is_empty() {
        (sa.iter().map(|v| v.0).sum::<u64>() + 64, 8u64.max(sa[0].1))
    } else if (name.contains("11EnvironmentV7ContentOMn") || name.contains("11EnvironmentVMn")) && sa.len() == 1 {
        (sa[0].0.max(8) + 1, 8u64.max(sa[0].1))
    } else if name.contains("_ConditionalContentV7StorageOMn") && sa.len() >= 2 {
        (sa[0].0.max(sa[1].0) + 1, sa[0].1.max(sa[1].1))
    } else if name.contains("_ConditionalContentVMn") && !sa.is_empty() {
        (sa.iter().map(|v| v.0).max().unwrap_or(0) + 1, sa.iter().map(|v| v.1).max().unwrap_or(1))
    } else {
        (64u64.max(sa.iter().map(|v| v.0 + 8).sum()), 8)
    };
    if uc.get_data_mut().trace { let an: Vec<String> = args.iter().map(|a| type_name(uc, *a)).collect(); eprintln!("[meta] générique {name}<{} args> size={size} align={align} sa={sa:?} args={an:?}", args.len()); }
    let (start, offs): (u64, Vec<u32>) = if name.contains("ModifiedContentVMn") && sa.len() == 2 {
        (0x20, vec![0, align_up(sa[0].0, sa[1].1) as u32])
    } else if name.contains("SubscriptionViewVMn") && sa.len() == 2 {
        { let c = sa[1].0; let q = sa[0].0; (0x20, vec![0, c as u32, (c + q) as u32, (c + q + 8) as u32, (c + q + 16) as u32, (c + q + 24) as u32, (c + q + 32) as u32]) }
    } else if name.contains("TupleViewVMn") {
        (0x18, vec![0])
    } else if name.contains("7SwiftUI6VStackVMn") || name.contains("7SwiftUI6HStackVMn") || name.contains("7SwiftUI6ZStackVMn") {
        (0x20, vec![0])
    } else if name.contains("7SwiftUI9LazyVGridVMn") {
        (0x20, vec![0])
    } else if name.contains("_ShapeViewVMn") && sa.len() == 2 {
        let style = align_up(sa[0].0, sa[1].1);
        (0x30, vec![0, style as u32, (style + sa[1].0) as u32])
    } else if name.contains("_VariadicViewO4TreeVMn") && sa.len() >= 2 {
        (0x28, vec![0, align_up(sa[0].0, sa[1].1) as u32])
    } else {
        (0x10, vec![])
    };
    let m = make_meta_at(uc, d, size, align, &offs, start);
    if in_app(uc, d) && start >= 0x10 + 8 * args.len() as u64 {
        for (i, a) in args.iter().enumerate() { wr_u64(uc, m + 0x10 + 8 * i as u64, *a); }
    }
    uc.get_data_mut().meta_list.push((m, name.clone()));
    uc.get_data_mut().gmetas.insert(key, m);
    uc.get_data_mut().gargs.insert(m, args);
    m
}

fn opaque_underlying(uc: &mut Uc, d: u64, args: &[u64], index: u64) -> Option<u64> {
    if !in_app(uc, d) || rd_u32(uc, d) & 0x1f != 4 { return None; }
    let nparams = (rd_u32(uc, d + 8) & 0xffff) as u64;
    let nreq = ((rd_u32(uc, d + 8) >> 16) & 0xffff) as u64;
    let count = ((rd_u32(uc, d) >> 16) & 0xffff) as u64;
    if index >= count { return None; }
    let first = d + 16 + nparams.next_multiple_of(4) + 12 * nreq;
    let slot = first + 4 * index;
    let name = (slot as i64 + rd_u32(uc, slot) as i32 as i64) as u64;
    let saved = std::mem::replace(&mut uc.get_data_mut().gctx, args.to_vec());
    let m = meta_from_mangled(uc, name, 0x4000);
    uc.get_data_mut().gctx = saved;
    Some(m)
}

pub fn opaque_arity_from_name(name: &str) -> Option<u32> {
    if !name.ends_with("QOMQ") && !name.ends_with("QOMn") { return None; }
    let mut seen: Vec<String> = Vec::new();
    let b = name.as_bytes();
    let mut i = 0;
    while i + 3 < b.len() {
        if &b[i..i + 3] == b"qd_" {
            let mut j = i + 3;
            while j < b.len() && b[j].is_ascii_digit() { j += 1; }
            if j < b.len() && b[j] == b'_' {
                let tok = name[i..=j].to_string();
                if !seen.contains(&tok) { seen.push(tok); }
                i = j;
            }
        }
        i += 1;
    }
    Some(seen.len() as u32 + 1)
}

pub fn opaque_type_metadata(uc: &mut Uc) -> Action {
    let (table, d) = (x(uc, 1), x(uc, 2));
    let imported = uc.get_data_mut().data_names.get(&d).cloned();
    let count = match imported.as_deref().and_then(opaque_arity_from_name) {
        Some(n) => n,
        None => if rd_u32(uc, d) & 0x80 != 0 { rd_u32(uc, d + 8) & 0xffff } else { 0 },
    };
    let args: Vec<u64> = (0..count as u64).map(|i| rd_u64(uc, table + 8 * i)).collect();
    if let Some(m) = opaque_underlying(uc, d, &args, x(uc, 3)) { return Action::Ret2(m, 0); }
    let m = if args.is_empty() { meta_for(uc, d) } else { generic_meta(uc, d, args) };
    Action::Ret2(m, 0)
}

pub fn get_generic_metadata(uc: &mut Uc) -> Action {
    let (table, d) = (x(uc, 1), x(uc, 2));
    let flags = rd_u32(uc, d);
    let header = match flags & 0x1f { 0x10 => d + 0x2c + 8, _ => d + 0x1c + 8 };
    let count = if flags & 0x80 != 0 { rd_u32(uc, header + 4) & 0xffff } else { 0 };
    let args: Vec<u64> = (0..count as u64).map(|i| rd_u64(uc, table + 8 * i)).collect();
    let m = if args.is_empty() { meta_for(uc, d) } else { generic_meta(uc, d, args) };
    Action::Ret2(m, 0)
}

fn any_object_meta(uc: &mut Uc) -> u64 {
    if let Some(m) = uc.get_data_mut().gmetas.get("AnyObject") { return *m; }
    let m = make_meta(uc, 0, 8, 8, &[]);
    uc.get_data_mut().meta_list.push((m, "AnyObject".into()));
    uc.get_data_mut().gmetas.insert("AnyObject".into(), m);
    m
}

pub fn has_xi(uc: &mut Uc, inner: u64) -> bool {
    has_xi_profondeur(uc, inner, 3)
}

fn has_xi_profondeur(uc: &mut Uc, inner: u64, prof: u8) -> bool {
    let (s, a) = meta_size_align(uc, inner);
    let name = type_name(uc, inner);
    if is_class_meta(uc, inner)
        || (s == 16 && a == 8 && !uc.get_data_mut().gargs.contains_key(&inner))
        || name.starts_with("Sa<") || name.starts_with("SD<") || name.starts_with("Sh<")
        || name == "AnyObject"
        || (s == 1 && name.contains("Sb"))
        || name.contains("SwiftUI4FontVMn") || name.contains("SwiftUI5ColorVMn") || name.contains("SwiftUI18LocalizedStringKeyVMn")
    {
        return true;
    }
    if prof == 0 || inner < 0x2_0000_0000 { return false; }
    let desc = desc_of(uc, inner);
    if !in_app(uc, desc) || rd_u32(uc, desc) & 0x1f != 17 || rd_u32(uc, desc) & 0x80 != 0 { return false; }
    let fd_rel = rd_u32(uc, desc + 16) as i32 as i64;
    let fd = (desc as i64 + 16 + fd_rel) as u64;
    let n = rd_u32(uc, desc + 20) as u64;
    if fd == 0 || n == 0 || n > 32 { return false; }
    for i in 0..n {
        let rec = fd + 16 + i * 12;
        let tn = rel32(uc, rec + 4);
        let fm = meta_from_mangled(uc, tn, 0x4000);
        if fm > 0x2_0000_0000 && fm != inner && has_xi_profondeur(uc, fm, prof - 1) {
            return true;
        }
    }
    false
}

fn optional_meta(uc: &mut Uc, inner: u64) -> u64 {
    let key = format!("opt{inner:x}");
    if let Some(m) = uc.get_data_mut().gmetas.get(&key) { return *m; }
    let (s, a) = meta_size_align(uc, inner);
    let xi = has_xi(uc, inner);
    let m = make_meta(uc, 0, if xi { s } else { s + 1 }, a, &[]);
    uc.get_data_mut().meta_list.push((m, "Optional".into()));
    uc.get_data_mut().gargs.insert(m, vec![inner]);
    uc.get_data_mut().gmetas.insert(key, m);
    m
}

fn byte_at(uc: &Uc, a: u64) -> u8 {
    let mut b = [0u8; 1];
    uc.mem_read(a, &mut b).ok();
    b[0]
}

fn std_meta(uc: &mut Uc, k: u8, args: Vec<u64>) -> u64 {
    let bound = args.first().map(|a| size_of_meta(uc, *a)).unwrap_or(8);
    let (size, align) = match k { b'b' => (1, 1), b'f' => (4, 4), b'S' => (16, 8), b'n' => (2 * bound, 8), _ => (8, 8) };
    let m = make_meta(uc, 0, size, align, &[]);
    if matches!(k, b'a' | b'D' | b'h' | b'n') && !args.is_empty() {
        let name = match k { b'a' => "Sa", b'D' => "SD", b'n' => "Sn", _ => "Sh" };
        uc.get_data_mut().meta_list.push((m, name.into()));
        uc.get_data_mut().gargs.insert(m, args);
    }
    m
}

fn ty_meta(uc: &mut Uc, t: &crate::mangling::Ty) -> u64 {
    use crate::mangling::Ty;
    match t {
        Ty::Sym(d) => meta_for(uc, *d),
        Ty::Std(k) => std_meta(uc, *k, vec![]),
        Ty::Named(_) | Ty::Other => make_meta(uc, 0, 8, 8, &[]),
        Ty::Func => make_meta(uc, 0, 16, 8, &[]),
        Ty::Any => make_meta(uc, 0, 32, 8, &[]),
        Ty::AnyObject => any_object_meta(uc),
        Ty::Optional(inner) => { let i = ty_meta(uc, inner); optional_meta(uc, i) }
        Ty::Tuple(elems) => {
            if elems.is_empty() { return make_meta(uc, 0, 0, 1, &[]); }
            let ms: Vec<u64> = elems.iter().map(|e| ty_meta(uc, e)).collect();
            tuple_meta(uc, &ms)
        }
        Ty::Param(depth, index) => {
            if *depth == 0 { if let Some(m) = uc.get_data_mut().gctx.get(*index).copied() { return m; } }
            make_meta(uc, 0, 8, 8, &[])
        }
        Ty::Opaque { desc, args } => {
            let ms: Vec<u64> = args.iter().map(|a| ty_meta(uc, a)).collect();
            if ms.is_empty() { meta_for(uc, *desc) } else { generic_meta(uc, *desc, ms) }
        }
        Ty::Bound(base, lists) => {
            let mut ms = vec![];
            for l in lists.iter().rev() { for a in l { ms.push(ty_meta(uc, a)); } }
            match &**base {
                Ty::Sym(d) => if ms.is_empty() { meta_for(uc, *d) } else { generic_meta(uc, *d, ms) },
                Ty::Std(k) => std_meta(uc, *k, ms),
                other => ty_meta(uc, other),
            }
        }
    }
}

pub fn tuple_meta(uc: &mut Uc, elems: &[u64]) -> u64 {
    let key = format!("tuple{elems:x?}");
    if let Some(m) = uc.get_data_mut().gmetas.get(&key) { return *m; }
    let mut off = 0u64;
    let mut al = 1u64;
    let mut offs = vec![];
    for e in elems {
        let (sz, a) = meta_size_align(uc, *e);
        off = align_up(off, a.max(1));
        offs.push(off);
        off += sz;
        al = al.max(a);
    }
    if uc.get_data_mut().trace { let ns: Vec<String> = elems.iter().map(|e| type_name(uc, *e)).collect(); eprintln!("[tuple] offs={offs:?} total={off} elems={ns:?}"); }
    if std::env::var("IPART_MFM").is_ok() { let ns: Vec<String> = elems.iter().map(|e| { let n = type_name(uc, *e); format!("{e:#x}={}", if n.len() > 50 { n[..50].to_string() } else { n }) }).collect(); eprintln!("[tuple-mfm] {ns:?}"); }
    let m = make_meta_at(uc, 0, off, al, &[], 0x10);
    wr_u64(uc, m, 0x301);
    wr_u64(uc, m + 8, elems.len() as u64);
    wr_u64(uc, m + 16, 0);
    for (i, e) in elems.iter().enumerate().take(24) {
        wr_u64(uc, m + 24 + 16 * i as u64, *e);
        wr_u64(uc, m + 32 + 16 * i as u64, offs[i]);
    }
    uc.get_data_mut().meta_list.push((m, "Tuple".into()));
    uc.get_data_mut().gmetas.insert(key, m);
    uc.get_data_mut().gargs.insert(m, elems.to_vec());
    m
}

pub fn dump_mangled(uc: &mut Uc, addr: u64, len: u64) -> String {
    let mut out = String::new();
    let mut p = addr;
    while p < addr + len {
        let c = byte_at(uc, p);
        if c == 1 || c == 2 {
            let tgt = rel32(uc, p + 1);
            let d = if c == 2 { rd_u64(uc, tgt) } else { tgt };
            let n = uc.get_data_mut().data_names.get(&d).cloned().unwrap_or_else(|| format!("{d:#x}"));
            out.push_str(&format!("[{c}:{}]", n.trim_start_matches("_$s7SwiftUI")));
            p += 5;
        } else if (0x20..0x7f).contains(&c) { out.push(c as char); p += 1; }
        else { out.push_str(&format!("<{c:02x}>")); p += 1; }
    }
    out
}


pub fn meta_from_mangled(uc: &mut Uc, addr: u64, len: u64) -> u64 {
    if uc.get_data_mut().trace { let d = dump_mangled(uc, addr, len.min(1500)); eprintln!("[mangled] {addr:#x}: {d}"); }
    let mut text = vec![0u8; len as usize];
    uc.mem_read(addr, &mut text).ok();
    let parsed = crate::mangling::parse_at(&text, &mut |off, kind| {
        let at = addr + off as u64;
        let tgt = rel32(uc, at + 1);
        let d = if kind == 2 { rd_u64(uc, tgt) } else { tgt };
        let named = uc.get_data_mut().data_names.get(&d).map(|n| n.contains("QOMQ")).unwrap_or(false);
        let opaque = named || (in_app(uc, d) && rd_u32(uc, d) & 0x1f == OPAQUE_TYPE_KIND);
        Some(crate::mangling::Ref { desc: d, opaque })
    });
    let m = match parsed {
        Ok(t) => ty_meta(uc, &t),
        Err(at) => {
            if std::env::var("IPART_EV").is_ok() { let d = dump_mangled(uc, addr, at as u64); let r = dump_mangled(uc, addr + at as u64, 40); eprintln!("[mangle-échec] {addr:#x}: {d} <<ÉCHEC>> {r}"); }
            make_meta(uc, 0, 8, 8, &[])
        }
    };
    if std::env::var("IPART_MFM").is_ok() { let d = dump_mangled(uc, addr, len.min(400)); let n = type_name(uc, m); eprintln!("[mfm] {addr:#x} -> {m:#x} {n}: {d}"); }
    m
}

pub fn witness_table(uc: &mut Uc, d: u64, _ty: u64) -> u64 {
    if !in_app(uc, d) {
        let name = uc.get_data_mut().data_names.get(&d).cloned().unwrap_or_else(|| format!("?{d:#x}"));
        let key = format!("wt:{name}");
        if let Some(t) = uc.get_data_mut().gmetas.get(&key) { return *t; }
        let tbl = alloc(uc, 0x200, 16);
        uc.get_data_mut().gmetas.insert(key, tbl);
        uc.get_data_mut().log.push(format!("[witness] table opaque pour {name}"));
        return tbl;
    }
    let flags = rd_u32(uc, d + 12);
    let mut entries = vec![];
    if flags & 0x10000 != 0 {
        let n = (rd_u32(uc, d + 16) as u64).min(64);
        for i in 0..n {
            let o = d + 20 + i * 8;
            let t = rel32(uc, o);
            let name = if t & 1 == 1 {
                let p = rd_u64(uc, t & !1);
                uc.get_data_mut().data_names.get(&p).cloned().unwrap_or_else(|| format!("slot@{:#x}", t & !1))
            } else { format!("local@{t:#x}") };
            entries.push((name, rel32(uc, o + 4)));
        }
    }
    let tbl = alloc(uc, (entries.len() as u64 + 2) * 8, 8);
    wr_u64(uc, tbl, d);
    for (i, (_, imp)) in entries.iter().enumerate() { wr_u64(uc, tbl + 8 + i as u64 * 8, *imp); }
    uc.get_data_mut().wtables.insert(tbl, entries);
    tbl
}

pub fn scan_static_layouts(uc: &mut Uc) {
    let (base, len) = uc.get_data_mut().app_range;
    let mut image = vec![0u8; len as usize];
    if uc.mem_read(base, &mut image).is_err() { return; }
    let rd = |o: usize| u64::from_le_bytes(image[o..o + 8].try_into().unwrap());
    let mut found = vec![];
    let mut k = 8usize;
    while k + 16 <= image.len() {
        let kind = rd(k);
        if kind == 0x200 || kind == 0x201 {
            let d = rd(k + 8);
            let vwt = rd(k - 8);
            if d >= base && d < base + len && vwt >= base && vwt + 0x58 <= base + len {
                let vo = (vwt - base) as usize;
                let size = rd(vo + 0x40);
                let flags = u32::from_le_bytes(image[vo + 0x50..vo + 0x54].try_into().unwrap());
                let align = (flags & 0xff) as u64 + 1;
                if size < 0x10000 && align.is_power_of_two() { found.push((d, (size, align))); }
            }
        }
        k += 8;
    }
    if std::env::var("IPART_EV").is_ok() { for (d, v) in &found { let n = uc.get_data_mut().data_names.get(d).cloned(); eprintln!("[static-layout] {d:#x} {n:?} size={} align={}", v.0, v.1); } }
    for (d, v) in found { uc.get_data_mut().layouts.insert(d, v); }
}

pub fn load_conformances(uc: &mut Uc) {
    let (addr, size) = uc.get_data_mut().proto_section;
    let mut v = vec![];
    for i in 0..size / 4 {
        let rec = addr + i * 4;
        let conf = rel32(uc, rec);
        let pt = rel32(uc, conf);
        let proto = if pt & 1 == 1 {
            let p = rd_u64(uc, pt & !1);
            uc.get_data_mut().data_names.get(&p).cloned().unwrap_or_default()
        } else { String::new() };
        let flags = rd_u32(uc, conf + 12);
        if (flags >> 3) & 7 != 0 { continue; }
        v.push((rel32(uc, conf + 4), conf, proto));
    }
    uc.get_data_mut().conformances = v;
}

pub fn conformance_of(uc: &mut Uc, type_desc: u64, proto_suffix: &str) -> Option<u64> {
    uc.get_data_mut().conformances.iter().find(|(t, _, p)| *t == type_desc && p.contains(proto_suffix)).map(|(_, c, _)| *c)
}

fn app_main(uc: &mut Uc) -> Action {
    let (meta, wt) = (x(uc, 0), x(uc, 1));
    let stride = rd_u64(uc, rd_u64(uc, meta - 8) + 0x48);
    let self_buf = alloc(uc, stride.max(16), 16);
    let ret_buf = alloc(uc, 0x1000, 16);
    uc.get_data_mut().app = crate::emu::AppState { meta, wt, self_buf, ret_buf, ..Default::default() };
    let init = find_witness(uc, wt, "AppPxycfCTq");
    uc.get_data_mut().log.push(format!("[app] App.main : meta={meta:#x} wt={wt:#x} taille={stride} init={init:#x} instance={self_buf:#x}"));
    Action::Call { target: init, args: [meta, 0, 0, 0, 0, 0], x8: self_buf, x20: 0, then: Some(app_after_init) }
}

pub fn find_witness(uc: &mut Uc, wt: u64, suffix: &str) -> u64 {
    uc.get_data_mut().wtables.get(&wt).and_then(|v| v.iter().find(|(n, _)| n.contains(suffix)).map(|(_, a)| *a)).unwrap_or(0)
}

fn app_after_init(uc: &mut Uc) -> Action {
    let a = uc.get_data_mut().app.clone();
    let body = find_witness(uc, a.wt, "AppP4body4BodyQzvgTq");
    uc.get_data_mut().log.push(format!("[app] init() terminé ; appel du getter body @ {body:#x}"));
    Action::Call { target: body, args: [a.meta, a.wt, 0, 0, 0, 0], x8: a.ret_buf, x20: a.self_buf, then: Some(app_after_body) }
}

fn app_after_body(uc: &mut Uc) -> Action {
    let a = uc.get_data_mut().app.clone();
    uc.get_data_mut().log.push(format!("[app] body de l'App retourné : WindowGroup(content: fn={:#x} ctx={:#x}) ; construction de la vue racine", a.content_fn, a.content_ctx));
    if a.content_fn == 0 { return Action::Void; }
    let sz = size_of_meta(uc, a.content_meta).max(16);
    let root = alloc(uc, sz + 64, 16);
    uc.get_data_mut().app.root_buf = root;
    Action::Call { target: a.content_fn, args: [0, 0, 0, 0, 0, 0], x8: root, x20: a.content_ctx, then: Some(app_after_root) }
}

fn app_after_root(uc: &mut Uc) -> Action {
    let a = uc.get_data_mut().app.clone();
    uc.get_data_mut().log.push(format!("[app] la fermeture de contenu a retourné la vue racine @ {:#x}", a.root_buf));
    let rb = a.root_buf;
    let sz = size_of_meta(uc, a.content_meta);
    if uc.get_data_mut().trace { let r: Vec<u64> = (0..8).map(|i| x(uc, i)).collect(); eprintln!("[racine] taille={sz} regs={r:x?}"); }
    uc.get_data_mut().view_stack.push((a.content_meta, rb, 0));
    eval_next(uc)
}

pub fn type_name(uc: &mut Uc, meta: u64) -> String {
    if meta == 0 { return "?".into(); }
    let d = desc_of(uc, meta);
    let mut n = if d == 0 { uc.get_data_mut().meta_list.iter().find(|m| m.0 == meta).map(|m| m.1.clone()).unwrap_or_else(|| "<primitif>".to_string()) }
        else if in_app(uc, d) { rd_cstr(uc, rel32(uc, d + 8)) }
        else {
            let raw = uc.get_data_mut().data_names.get(&d).cloned().unwrap_or_else(|| format!("{d:#x}"));
            raw.trim_start_matches("_$s").to_string()
        };
    if let Some(args) = uc.get_data_mut().gargs.get(&meta).cloned() {
        let v: Vec<String> = args.iter().map(|a| type_name(uc, *a)).collect();
        n = format!("{n}<{}>", v.join(", "));
    }
    n
}

fn attach_states(uc: &mut Uc, desc: u64, meta: u64, ptr: u64, name: &str) {
    let fd_rel = rd_u32(uc, desc + 16) as i32 as i64;
    let fd = (desc as i64 + 16 + fd_rel) as u64;
    let n = rd_u32(uc, desc + 20) as u64;
    let vo = rd_u32(uc, desc + 24) as u64;
    if n == 0 || n > 64 || fd == 0 { return; }
    let type_complet = type_name(uc, meta);
    let occ = { let h = uc.get_data_mut(); let c = h.state_occ.entry(type_complet.clone()).or_insert(0); *c += 1; *c };
    for i in 0..n {
        let rec = fd + 16 + i * 12;
        let tn = rel32(uc, rec + 4);
        let fm = meta_from_mangled(uc, tn, 0x4000);
        if fm == 0 { continue; }
        let ftn = type_name(uc, fm);
        if std::env::var("IPART_EV").is_ok() { eprintln!("[field] {name}#{i} {ftn}"); }
        let is_state = ftn.starts_with("SwiftUI5StateVMn") || ftn.starts_with("7SwiftUI5StateVMn") || ftn.contains("5StateVMn<");
        let is_lazy = ftn.contains("9LazyStateVMn");
        if !is_state && !is_lazy { continue; }
        let Some(vm) = uc.get_data_mut().gargs.get(&fm).and_then(|a| a.first().copied()) else { continue };
        let vsz = size_of_meta(uc, vm);
        let foff = rd_u32(uc, meta + vo * 8 + 4 * i) as u64;
        if is_lazy {
            let tag_off = vsz.min(65536).max(16);
            let mut tag = [0u8; 1];
            uc.mem_read(ptr + foff + tag_off, &mut tag).ok();
            if tag[0] == LAZY_STATE_INLINE_TAG {
                let key = (type_complet.clone(), occ, i);
                let rec = match uc.get_data_mut().state_boxes.get(&key).copied() {
                    Some(r) => r,
                    None => {
                        let sz = vsz.min(65536).max(1) as usize;
                        let mut init = vec![0u8; sz];
                        uc.mem_read(ptr + foff, &mut init).ok();
                        let cache = alloc(uc, sz.max(8) as u64, 16);
                        uc.mem_write(cache, &init).ok();
                        let r = alloc(uc, 32, 16);
                        wr_u64(uc, r, 0);
                        wr_u64(uc, r + 8, 0);
                        wr_u64(uc, r + 16, cache);
                        wr_u64(uc, r + 24, vm);
                        uc.get_data_mut().state_boxes.insert(key, r);
                        r
                    }
                };
                wr_u64(uc, ptr + foff, rec);
                uc.mem_write(ptr + foff + tag_off, &[0u8]).ok();
                if std::env::var("IPART_EV").is_ok() { eprintln!("[state-attach-inline] {name}#{i} {ftn} off={foff} rec={rec:#x} vsz={vsz}"); }
                continue;
            }
        }
        let cur = rd_u64(uc, ptr + foff);
        if cur < 0x2_0000_0000 { continue; }
        let key = (type_complet.clone(), occ, i);
        let bx = match uc.get_data_mut().state_boxes.get(&key).copied() {
            Some(b) => b,
            None => { uc.get_data_mut().state_boxes.insert(key, cur); cur }
        };
        if bx != cur && cur != 0 { wr_u64(uc, ptr + foff, bx); }
        if std::env::var("IPART_EV").is_ok() { eprintln!("[state-attach] {name}#{i} {ftn} off={foff} box={bx:#x} (init {cur:#x}) vsz={vsz}"); }
    }
}

pub fn resume_walk_root(uc: &mut Uc) -> Action { restart_root(uc) }

fn heap_block(uc: &mut Uc, b: u64) -> u64 {
    let sp = uc.reg_read(R::SP).unwrap_or(0);
    if b == 0 || b < sp.saturating_sub(0x1000) || b > crate::emu::STACK_TOP { return b; }
    let desc = rd_u64(uc, b + 24);
    let size = if desc > 0x1_0000 { rd_u64(uc, desc + 8).clamp(32, 4096) } else { 32 };
    let mut raw = vec![0u8; size as usize];
    uc.mem_read(b, &mut raw).ok();
    let n = alloc(uc, size, 16);
    uc.mem_write(n, &raw).ok();
    n
}

fn fire_timers(uc: &mut Uc) -> Action {
    let h = uc.get_data_mut();
    let now = h.now_ns;
    let due = h.timers.iter().enumerate().filter(|(_, t)| t.0 <= now).min_by_key(|(_, t)| t.0).map(|(i, _)| i);
    match due {
        Some(i) => {
            let (_, a, b) = h.timers.remove(i);
            if std::env::var("IPART_EV").is_ok() { eprintln!("[timer] tire {a:#x} {b:#x}"); }
            if b == 0 {
                let f = rd_u64(uc, a + 16);
                Action::Call { target: f, args: [a, 0, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(fire_timers) }
            } else {
                uc.reg_write(R::X22, a).ok();
                uc.reg_write(R::X21, 0).ok();
                Action::Call { target: b, args: [0, 0, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(fire_timers) }
            }
        }
        None => restart_root(uc),
    }
}

pub fn restart_root(uc: &mut Uc) -> Action {
    let a = uc.get_data_mut().app.clone();
    let h = uc.get_data_mut();
    h.state_occ.clear();
    h.view_log.clear();
    h.ui_items.clear();
    h.env_objs.clear();
    h.pickers.clear();
    h.foreach_tags.clear();
    h.anim_occ.clear();
    h.appear_occ.clear();
    h.anim_scopes.clear();
    h.anim_placeholders.clear();
    h.anim_body_eval = None;
    h.view_stack.push((a.content_meta, a.root_buf, 0));
    eval_next(uc)
}

pub fn octets_hexa(octets: &[u8]) -> String {
    let mut s = String::with_capacity(octets.len() * 2);
    for b in octets {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

pub fn decoder_hexa(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() / 2);
    let b = s.as_bytes();
    let mut i = 0;
    while i + 1 < b.len() {
        if let Ok(v) = u8::from_str_radix(&s[i..i + 2], 16) { out.push(v); }
        i += 2;
    }
    out
}

fn lire_liaison_octets(uc: &mut Uc, bs: u64, bkp: u64, sz: usize) -> Vec<u8> {
    let mut out = vec![0u8; sz];
    if bs < 0x2_0000_0000 { return out; }
    if bkp == 0 || bkp == 2 {
        uc.mem_read(bs, &mut out).ok();
        return out;
    }
    if bkp == 1 {
        let cache = rd_u64(uc, bs + 16);
        if cache > 0x2_0000_0000 { uc.mem_read(cache, &mut out).ok(); }
        return out;
    }
    if let Some((off, _)) = keypath_field(uc, bkp, bs) {
        uc.mem_read(bs + off, &mut out).ok();
    }
    out
}

fn ecrire_liaison_octets(uc: &mut Uc, bs: u64, bkp: u64, val: &[u8]) -> Option<Action> {
    if bs < 0x2_0000_0000 || val.is_empty() { return None; }
    if bkp == 0 || bkp == 2 {
        uc.mem_write(bs, val).ok();
        return None;
    }
    if bkp == 1 {
        let mut cache = rd_u64(uc, bs + 16);
        if cache < 0x2_0000_0000 {
            cache = alloc(uc, val.len().max(8) as u64, 16);
            wr_u64(uc, bs + 16, cache);
        }
        uc.mem_write(cache, val).ok();
        return None;
    }
    let pat = rd_u64(uc, bkp + 0x10);
    let h = rd_u32(uc, pat + 24);
    if (h >> 24) & 0x7f == 2 && h & 0x40_0000 != 0 {
        let rel = rd_u32(uc, pat + 36) as i32 as i64;
        let setter = (pat as i64 + 36 + rel) as u64;
        let nv = alloc(uc, val.len().max(16) as u64, 16);
        uc.mem_write(nv, val).ok();
        let cell = alloc(uc, 16, 16);
        wr_u64(uc, cell, bs);
        return Some(Action::Call { target: setter, args: [nv, cell, 0, 0, 0, 0], x8: 0, x20: bs, then: Some(|uc| restart_root(uc)) });
    }
    if let Some((off, _)) = keypath_field(uc, bkp, bs) {
        uc.mem_write(bs + off, val).ok();
    }
    None
}

fn selectionner_picker(uc: &mut Uc, id: usize, mut val: Vec<u8>) -> Action {
    if let Some((bs, bkp, sz)) = uc.get_data().pickers.get(id).copied() {
        val.resize(sz, 0);
        if let Some(act) = ecrire_liaison_octets(uc, bs, bkp, &val) { return act; }
    }
    restart_root(uc)
}

pub fn after_tap(uc: &mut Uc) -> Action {
    let h = uc.get_data_mut();
    let ready = h.conns.iter_mut().find(|(_, c)| !c.recv.is_empty() && !c.inbox.is_empty()).map(|(_, c)| (c.recv.remove(0), c.inbox.pop_front().unwrap_or_default()));
    if let Some(((f, c), msg)) = ready {
        let (w0, w1) = crate::swiftlib::make_data(uc, &msg);
        return Action::Call { target: f, args: [w0, w1, 0, 1, 0, 0], x8: 0, x20: c, then: Some(after_tap) };
    }
    restart_root(uc)
}

fn leaf_nodes(uc: &mut Uc, kind: &str) -> Vec<crate::ui::Node> {
    uc.get_data_mut().ui_items.iter().filter_map(|(_, it)| match it { crate::ui::UiItem::Leaf(n) if n.kind == kind => Some(n.clone()), _ => None }).collect()
}

pub fn make_swift_string(uc: &mut Uc, s: &str) -> (u64, u64) {
    let b = s.as_bytes();
    if b.len() <= 15 {
        let mut buf = [0u8; 16];
        buf[..b.len()].copy_from_slice(b);
        let w0 = u64::from_le_bytes(buf[..8].try_into().unwrap());
        let mut w1 = u64::from_le_bytes(buf[8..].try_into().unwrap());
        w1 |= (0xE0u64 | b.len() as u64) << 56;
        return (w0, w1);
    }
    let p = alloc(uc, b.len() as u64 + 8, 16);
    uc.mem_write(p, b).ok();
    let ascii = if b.is_ascii() { 0xd0u64 } else { 0x90u64 };
    (b.len() as u64 | (ascii << 56), 0x8000_0000_0000_0000 | (p - 0x20))
}

fn fire_appears(uc: &mut Uc) -> Action {
    let next = {
        let h = uc.get_data_mut();
        if h.pending_appears.is_empty() { None } else { Some(h.pending_appears.remove(0)) }
    };
    match next {
        Some((f, c)) => Action::Call { target: f, args: [0, 0, 0, 0, 0, 0], x8: 0, x20: c, then: Some(fire_appears) },
        None => restart_root(uc),
    }
}

pub fn finish_walk(uc: &mut Uc) -> Action {
    if !uc.get_data().pending_appears.is_empty() {
        return fire_appears(uc);
    }
    { let h = uc.get_data_mut(); retirer_disparues(&mut h.anim_etats, &h.anim_occ); }
    if std::env::var("IPART_EV").is_ok() { let h = uc.get_data_mut(); eprintln!("[ev] fin de parcours pos={} n={} items={}", h.event_pos, h.events.len(), h.ui_items.len()); }
    let h = uc.get_data_mut();
    if h.event_pos >= h.events.len() { return Action::Void; }
    let ev = h.events[h.event_pos].clone();
    h.event_pos += 1;
    match ev {
        crate::ui::Event::Tap(k) => {
            let bs = leaf_nodes(uc, "Button");
            if let Some(b) = bs.get(k) {
                if b.aux.len() >= 2 && b.aux[0] > 0x1_0000_0000 {
                    return Action::Call { target: b.aux[0], args: [0, 0, 0, 0, 0, 0], x8: 0, x20: b.aux[1], then: Some(after_tap) };
                }
            }
            restart_root(uc)
        }
        crate::ui::Event::Select(id, val) => selectionner_picker(uc, id, val),
        crate::ui::Event::Touch(ph, x, y) => {
            if ph == 0 && !uc.get_data().pickers.is_empty() {
                let [ew, eh] = crate::orientation::ecran(uc.get_data().objc.uik.paysage);
                let items = uc.get_data().ui_items.clone();
                let nodes = uc.get_data().nodes.clone();
                let vals: std::collections::HashMap<u64, String> = uc.get_data().typed.iter().map(|((k, _), v)| (*k, v.clone())).collect();
                if let Some((id, tag)) = crate::render::zone_picker_touchee(&items, &nodes, &vals, ew as usize, eh as usize, x, y) {
                    return selectionner_picker(uc, id, decoder_hexa(&tag));
                }
            }
            crate::uikit::touch(uc, ph, x, y)
        }
        crate::ui::Event::Onglet(rang) => {
            uc.get_data_mut().onglet = rang;
            after_tap(uc)
        }
        crate::ui::Event::NetState(k, ok) => {
            let Some((f, c)) = uc.get_data_mut().conns.get(&k).map(|c| c.state) else { return Action::Void };
            if f == 0 { return Action::Void; }
            crate::net::nw_report(uc, f, c, ok)
        }
        crate::ui::Event::Net(k, m) => {
            if let Some(c) = uc.get_data_mut().conns.get_mut(&k) { c.inbox.push_back(m); }
            after_tap(uc)
        }
        crate::ui::Event::Tick(ms) => {
            let h = uc.get_data_mut();
            h.now_ns += ms * 1_000_000;
            h.horloge_anim += ms as f64 / 1000.0;
            let anim = h.a_animations_actives() && !h.memoire_presque_pleine();
            if h.a_animations_actives() && !anim && !h.animations_figees {
                h.animations_figees = true;
                h.log.push("[memoire] presque pleine : les animations sont figées".into());
            }
            let a_minuteries = h.timers.iter().any(|t| t.0 <= h.now_ns);
            if a_minuteries { fire_timers(uc) }
            else if anim { restart_root(uc) }
            else { Action::Void }
        }
        crate::ui::Event::Type(k, text) => {
            let fs = leaf_nodes(uc, "TextField");
            if let Some(f) = fs.get(k).cloned() {
                if f.aux.len() >= 2 {
                    uc.get_data_mut().typed.insert((f.aux[0], f.text.clone()), text.clone());
                    let pat = rd_u64(uc, f.aux[1] + 0x10);
                    let h = rd_u32(uc, pat + 24);
                    if (h >> 24) & 0x7f == 2 && h & 0x40_0000 != 0 {
                        let rel = rd_u32(uc, pat + 36) as i32 as i64;
                        let setter = (pat as i64 + 36 + rel) as u64;
                        let (w0, w1) = make_swift_string(uc, &text);
                        let nv = alloc(uc, 32, 16);
                        wr_u64(uc, nv, w0);
                        wr_u64(uc, nv + 8, w1);
                        let cell = alloc(uc, 16, 16);
                        wr_u64(uc, cell, f.aux[0]);
                        return Action::Call { target: setter, args: [nv, cell, 0, 0, 0, 0], x8: 0, x20: f.aux[0], then: Some(|uc| restart_root(uc)) };
                    }
                    if let Some((off, _)) = keypath_field(uc, f.aux[1], f.aux[0]) {
                        let (w0, w1) = make_swift_string(uc, &text);
                        wr_u64(uc, f.aux[0] + off, w0);
                        wr_u64(uc, f.aux[0] + off + 8, w1);
                    }
                }
            }
            restart_root(uc)
        }
    }
}

pub fn resume_walk(uc: &mut Uc) -> Action { eval_next(uc) }

fn apres_opaque_app(uc: &mut Uc) -> Action {
    let Some((ptr, depth, old_meta, fallback)) = uc.get_data_mut().opaque_eval.take() else { return eval_next(uc) };
    let res = x(uc, 0);
    let next = if res > 0x2_0000_0000 && res != old_meta { res } else { fallback };
    uc.get_data_mut().view_stack.push((next, ptr, depth + 1));
    eval_next(uc)
}

fn apres_tache_vue(uc: &mut Uc) -> Action {
    let old22 = uc.get_data_mut().saved22.pop().unwrap_or(0);
    uc.reg_write(R::X22, old22).ok();
    restart_root(uc)
}

fn fermeture_lit_contexte(uc: &Uc, target: u64) -> bool {
    for i in 0..20u64 {
        let insn = rd_u32(uc, target + 4 * i);
        let rn = (insn >> 5) & 0x1f;
        if rn == 20 && ((insn & 0x3b40_0000) == 0x3940_0000 || (insn & 0x3a40_0000) == 0x2840_0000) {
            return true;
        }
    }
    false
}

fn foreach_next(uc: &mut Uc) -> Action {
    let meta = uc.get_data_mut().cont_slot;
    let depth = uc.get_data_mut().cont_ctx as usize;
    if let Some((f, ctx, e, out)) = uc.get_data_mut().foreach_q.pop() {
        uc.get_data_mut().foreach_done.push((meta, out, depth));
        return Action::Call { target: f, args: [e, 0, 0, 0, 0, 0], x8: out, x20: ctx, then: Some(foreach_next) };
    }
    let done = std::mem::take(&mut uc.get_data_mut().foreach_done);
    for d in done.into_iter().rev() { uc.get_data_mut().view_stack.push(d); }
    eval_next(uc)
}

const ANIM_SCOPE_POP_META: u64 = 0x1_ffff_0001;
const ANIM_VALUE_POP_META: u64 = 0x1_ffff_0002;

fn apres_anim_body(uc: &mut Uc) -> Action {
    let Some((v_meta, v_out, self_meta, self_buf, anim_id, depth)) = uc.get_data_mut().anim_body_eval.take() else { return eval_next(uc) };
    let spec = uc.get_data().animations.get(&anim_id).copied();
    let h = uc.get_data_mut();
    h.anim_scopes.push(spec);
    h.anim_placeholders.push((self_meta, self_buf));
    h.view_stack.push((ANIM_SCOPE_POP_META, 0, depth));
    h.view_stack.push((v_meta, v_out, depth));
    eval_next(uc)
}

fn retirer_disparues<V>(etats: &mut std::collections::HashMap<(&'static str, usize), V>, vues: &std::collections::HashMap<&'static str, usize>) {
    etats.retain(|(genre, rang), _| vues.get(genre).is_some_and(|n| rang < n));
}

fn interpoler_effet(uc: &mut Uc, kind: &'static str, cible: [f64; 2]) -> [f64; 2] {
    let h = uc.get_data_mut();
    let occ = *h.anim_occ.entry(kind).or_insert(0);
    h.anim_occ.insert(kind, occ + 1);
    let cle = (kind, occ);
    let now = h.horloge_anim;
    let spec_active = h.anim_scopes.iter().rev().flatten().next().copied().or(h.derniere_animation);
    let etat = h.anim_etats.entry(cle).or_insert(crate::ui::EtatAnime {
        debut: cible,
        cible,
        t_debut: now,
        spec: None,
    });
    if (cible[0] - etat.cible[0]).abs() > 1e-4 || (cible[1] - etat.cible[1]).abs() > 1e-4 {
        let courant = etat.valeur_a(now);
        if let Some(spec) = spec_active {
            etat.debut = courant;
            etat.cible = cible;
            etat.t_debut = now;
            etat.spec = Some(spec);
        } else {
            etat.debut = cible;
            etat.cible = cible;
            etat.t_debut = now;
            etat.spec = None;
        }
    }
    etat.valeur_a(now)
}

fn eval_next(uc: &mut Uc) -> Action {
    loop {
        let Some((meta, ptr, mut depth)) = uc.get_data_mut().view_stack.pop() else {
            uc.get_data_mut().derniere_animation = None;
            return finish_walk(uc);
        };
        if meta == ANIM_SCOPE_POP_META {
            uc.get_data_mut().anim_scopes.pop();
            uc.get_data_mut().anim_placeholders.pop();
            continue;
        }
        if meta == ANIM_VALUE_POP_META {
            uc.get_data_mut().anim_scopes.pop();
            continue;
        }
        if depth > 400 { continue; }
        if let Some(tag) = uc.get_data_mut().foreach_tags.remove(&ptr) {
            uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Mod(format!("tag:{tag}"))));
            depth += 1;
        }
        let desc = desc_of(uc, meta);
        let pad = "  ".repeat(depth);
        let name = type_name(uc, meta);
        if let Some(args) = uc.get_data_mut().gargs.get(&meta).cloned() {
            let dn = uc.get_data_mut().data_names.get(&desc).cloned().unwrap_or_default();
            if dn.is_empty() && in_app(uc, desc) && rd_u32(uc, desc) & 0x1f == OPAQUE_TYPE_KIND && !args.is_empty() {
                let flags = rd_u32(uc, desc);
                let uoff = if flags & 0x80 != 0 {
                    let np = (rd_u32(uc, desc + 8) & 0xffff) as u64;
                    let nr = ((rd_u32(uc, desc + 8) >> 16) & 0xffff) as u64;
                    align_up(16 + np, 4) + 12 * nr
                } else {
                    8
                };
                let name_addr = rel32(uc, desc + uoff);
                if in_app(uc, name_addr) && byte_at(uc, name_addr) == 0xff && byte_at(uc, name_addr + 1) == 0x09 {
                    let acc = rel32(uc, name_addr + 2);
                    if in_app(uc, acc) {
                        let gbuf = alloc(uc, ((args.len() + 6) * 8) as u64, 16);
                        for (i, a) in args.iter().enumerate() { wr_u64(uc, gbuf + 8 * i as u64, *a); }
                        uc.get_data_mut().opaque_eval = Some((ptr, depth, meta, args[0]));
                        return Action::Call { target: acc, args: [gbuf, 0, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(apres_opaque_app) };
                    }
                }
                if in_app(uc, name_addr) && byte_at(uc, name_addr) != 0xff {
                    let prev = std::mem::replace(&mut uc.get_data_mut().gctx, args.clone());
                    let underlying = meta_from_mangled(uc, name_addr, 0x4000);
                    uc.get_data_mut().gctx = prev;
                    if underlying > 0x2_0000_0000 && underlying != meta {
                        uc.get_data_mut().view_stack.push((underlying, ptr, depth + 1));
                        continue;
                    }
                }
                uc.get_data_mut().view_log.push(format!("{pad}type opaque de l'app (contenu transmis)"));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                uc.get_data_mut().view_stack.push((args[0], ptr, depth + 1));
                continue;
            }
            if dn.contains("GroupVMn") && args.len() == 1 {
                uc.get_data_mut().view_log.push(format!("{pad}Group"));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                uc.get_data_mut().view_stack.push((args[0], ptr, depth + 1));
                continue;
            }
            if name.starts_with("Optional<") && args.len() == 1 {
                let inner = args[0];
                let present = if type_name(uc, inner).contains("SwiftUI4TextVMn") { rd_u64(uc, ptr) != 0 } else if has_xi(uc, inner) { rd_u64(uc, ptr) != 0 } else { let sz = size_of_meta(uc, inner); byte_at(uc, ptr + sz) == 0 };
                uc.get_data_mut().view_log.push(format!("{pad}Optional ({})", if present { "présent" } else { "nil" }));
                if present {
                    uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                    uc.get_data_mut().view_stack.push((inner, ptr, depth + 1));
                }
                continue;
            }
            if dn.contains("_ShapeViewVMn") && args.len() == 2 {
                let off = align_up(size_of_meta(uc, args[0]), meta_size_align(uc, args[1]).1.max(1));
                let cp = rd_u64(uc, ptr + off);
                let col = if type_name(uc, args[1]).contains("HierarchicalShapeStyleVMn") {
                    niveau_hierarchique(byte_at(uc, ptr + off)).to_string()
                } else {
                    uc.get_data_mut().nodes.get(&cp).map(|n| n.text.clone()).unwrap_or_default()
                };
                let sh = type_name(uc, args[0]);
                uc.get_data_mut().view_log.push(format!("{pad}Forme {sh} couleur={col}"));
                let radius = if sh.contains("RoundedRectangle") { Some(f64::from_bits(rd_u64(uc, ptr)).clamp(0.0, 1000.0)) }
                    else if sh.contains("Capsule") || sh.contains("Circle") { Some(1000.0) }
                    else if sh.contains("Rectangle") { Some(0.0) } else { None };
                let mods = radius.map(|r| vec![format!("radius:{r}")]).unwrap_or_default();
                let leaf = crate::ui::Node { kind: "Shape".into(), text: col, mods, ..Default::default() };
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Leaf(leaf)));
                continue;
            }
            if dn.contains("GeometryReaderVMn") && args.len() == 1 {
                let (f, ctx) = (rd_u64(uc, ptr), rd_u64(uc, ptr + 8));
                if std::env::var("IPART_EV").is_ok() { let mut d = [0u8; 48]; uc.mem_read(ptr, &mut d).ok(); eprintln!("[geo] ptr={ptr:#x} f={f:#x} ctx={ctx:#x} {d:02x?}"); }
                if !in_app(uc, f) { uc.get_data_mut().view_log.push(format!("{pad}GeometryReader [fermeture introuvable]")); continue; }
                let sz = size_of_meta(uc, args[0]).max(16);
                let out = alloc(uc, sz + 64, 16);
                let proxy = alloc(uc, 128, 16);
                uc.get_data_mut().view_log.push(format!("{pad}GeometryReader"));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                uc.get_data_mut().view_stack.push((args[0], out, depth + 1));
                uc.get_data_mut().geo_out = out;
                return Action::Call { target: f, args: [proxy, 0, 0, 0, 0, 0], x8: out, x20: ctx, then: Some(geo_done) };
            }
            if dn.contains("SubscriptionViewVMn") && args.len() >= 2 {
                if std::env::var("IPART_EV").is_ok() {
                    let persist: Vec<u64> = uc.get_data_mut().nodes.iter().filter(|(_, n)| n.kind == "Mod" && n.text == "persistentSystemOverlays").map(|(k, _)| *k).collect();
                    for pn in persist {
                        let mut a = 0x3_0000_0000u64;
                        while a < 0x3_0020_0000 { if rd_u64(uc, a) == pn { eprintln!("[persist-heap] {pn:#x} en {a:#x}"); } a += 8; }
                        let mut a = 0x16ef_f0000u64;
                        while a < 0x16f0_00000 { if rd_u64(uc, a) == pn { eprintln!("[persist-pile] {pn:#x} en {a:#x}"); } a += 8; }
                    }
                }
                if std::env::var("IPART_EV").is_ok() { for o in (0..2400u64).step_by(8) { let w = rd_u64(uc, ptr + o); if (0x1_0000_0000..0x1_0010_0000).contains(&w) { eprintln!("[sub-code] +{o} {w:#x}"); } let nd = uc.get_data_mut().nodes.get(&w).map(|n| format!("{} {}", n.kind, n.text)); if let Some(nd) = nd { eprintln!("[sub-scan] +{o} {nd}"); } } }
                if std::env::var("IPART_EV").is_ok() { let mut d = [0u8; 96]; uc.mem_read(ptr, &mut d).ok(); let sizes: Vec<u64> = args.iter().map(|a| size_of_meta(uc, *a)).collect(); { let mut d = vec![0u8; 400]; uc.mem_read(ptr + 2160, &mut d).ok(); let ws: Vec<String> = d.chunks(8).map(|c| format!("{:#x}", u64::from_le_bytes(c.try_into().unwrap()))).collect(); eprintln!("[sub-tail] +2160: {}", ws.join(" ")); }
                for (a, n) in [(0u64, 120u64), (1680, 140)] { let mut d = vec![0u8; n as usize]; uc.mem_read(ptr + a, &mut d).ok(); let ws: Vec<String> = d.chunks(8).map(|c| format!("{:#x}", u64::from_le_bytes(c.try_into().unwrap_or([0; 8])))).collect(); eprintln!("[sub-w] +{a}: {}", ws.join(" ")); }
                eprintln!("[sub] ptr={ptr:#x} sizes={sizes:?} {d:02x?}"); }
                if std::env::var("IPART_EV").is_ok() { let mut d = [0u8; 64]; uc.mem_read(meta, &mut d).ok(); let (sz, al) = meta_size_align(uc, meta); eprintln!("[sub-meta] {meta:#x} sz={sz} al={al} gargs={:x?} {d:02x?}", uc.get_data_mut().gargs.get(&meta)); }
                uc.get_data_mut().view_log.push(format!("{pad}SubscriptionView"));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                uc.get_data_mut().view_stack.push((args[1], ptr, depth + 1));
                continue;
            }
            if dn.contains("7SwiftUI7ForEachVMn") && args.len() == 3 {
                let ds = size_of_meta(uc, args[0]).min(4096);
                let off = ptr + align_up(ds, 8);
                let (f, ctx) = (rd_u64(uc, off + 8), rd_u64(uc, off + 16));
                let dname = type_name(uc, args[0]);
                let mut elems: Vec<u64> = Vec::new();
                let mut elem_sz = 8usize;
                if dname.starts_with("Sa<") {
                    let buf = rd_u64(uc, ptr);
                    let n = if buf == 0 { 0 } else { rd_u64(uc, buf + 16).min(256) };
                    let em = uc.get_data_mut().gargs.get(&args[0]).and_then(|a| a.first().copied()).unwrap_or(0);
                    let stride = if em > 0x2_0000_0000 { meta_stride(uc, em).max(1) } else { 8 };
                    elem_sz = if em > 0x2_0000_0000 { size_of_meta(uc, em).clamp(1, 16) as usize } else { stride.clamp(1, 16) as usize };
                    for i in 0..n { elems.push(buf + 32 + i * stride); }
                } else if ds == 16 {
                    let (lo, hi) = (rd_u64(uc, ptr) as i64, rd_u64(uc, ptr + 8) as i64);
                    for i in lo..hi.min(lo + 256) { let cell = alloc(uc, 16, 16); wr_u64(uc, cell, i as u64); elems.push(cell); }
                }
                uc.get_data_mut().view_log.push(format!("{pad}ForEach ({} éléments)", elems.len()));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                if f == 0 || !in_app(uc, f) { continue; }
                let csz = size_of_meta(uc, args[2]).max(16);
                let mut q = Vec::new();
                for e in elems {
                    let out = alloc(uc, csz + 64, 16);
                    let mut raw = vec![0u8; elem_sz];
                    uc.mem_read(e, &mut raw).ok();
                    uc.get_data_mut().foreach_tags.insert(out, octets_hexa(&raw));
                    q.push((f, ctx, e, out));
                }
                q.reverse();
                uc.get_data_mut().foreach_q = q;
                uc.get_data_mut().foreach_done.clear();
                uc.get_data_mut().cont_slot = args[2];
                uc.get_data_mut().cont_ctx = depth as u64 + 1;
                return foreach_next(uc);
            }
            if dn.contains("_ConditionalContentVMn") && args.len() == 2 {
                let own = size_of_meta(uc, meta);
                let split = if own > 1 { own - 1 } else { size_of_meta(uc, args[0]).max(size_of_meta(uc, args[1])) };
                let mut t = [0u8; 1];
                uc.mem_read(ptr + split, &mut t).ok();
                if std::env::var("IPART_EV").is_ok() { let mut dump = [0u8; 16]; uc.mem_read(ptr + split - 8, &mut dump).ok(); eprintln!("[cc-walk] meta={meta:#x} own={own} sizes={}/{} ptr={ptr:#x} split={split} tag={} près={dump:02x?}", size_of_meta(uc, args[0]), size_of_meta(uc, args[1]), t[0]); }
                let (chosen, other) = if t[0] == 0 { (args[0], args[1]) } else { (args[1], args[0]) };
                let on = type_name(uc, other);
                uc.get_data_mut().view_log.push(format!("{pad}_ConditionalContent (branche active : {}, inactive : {on})", if t[0] == 0 { "vrai" } else { "faux" }));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                uc.get_data_mut().view_stack.push((chosen, ptr, depth + 1));
                continue;
            }
            if dn.contains("22PlaceholderContentViewVMn") {
                if let Some(&(sm, sb)) = uc.get_data().anim_placeholders.last() {
                    uc.get_data_mut().view_stack.push((sm, sb, depth));
                }
                continue;
            }
            if dn.contains("QOMQ") && !args.is_empty() {
                if let Ok(v) = std::env::var("IPART_SCAN") {
                    if let Ok(val) = u64::from_str_radix(v.trim_start_matches("0x"), 16) {
                        let mut a = 0x3_0000_0000u64;
                        while a < 0x3_0020_0000 { if rd_u64(uc, a) == val { eprintln!("[scan] {val:#x} en {a:#x}"); } a += 8; }
                        let mut a = 0x16ef_f0000u64; while a < 0x16f0_00000 { if rd_u64(uc, a) == val { eprintln!("[scan-pile] {val:#x} en {a:#x}"); } a += 8; }
                    }
                }
                if std::env::var("IPART_MAP").is_ok() {
                    let w0 = rd_u64(uc, ptr);
                    let base = uc.get_data_mut().nodes.get(&w0).filter(|n| n.kind == "Mod").map(|n| n.aux[0]).unwrap_or(ptr);
                    let mut off = 0u64;
                    while off < 0x1000 {
                        let v = rd_u64(uc, base + off);
                        let nd = uc.get_data_mut().nodes.get(&v).map(|n| format!("{} {:?}", n.kind, n.text));
                        if let Some(nd) = nd { eprintln!("[carte] +{off:#x} {nd}"); }
                        off += 8;
                    }
                }
                let short = nom_modificateur_opaque(&dn);
                let w0 = rd_u64(uc, ptr);
                if std::env::var("IPART_EV").is_ok() { let isn = uc.get_data_mut().nodes.get(&w0).map(|n| format!("{} {}", n.kind, n.text)); let mut d = [0u8; 24]; uc.mem_read(ptr, &mut d).ok(); eprintln!("[qomq] {short} ptr={ptr:#x} w0={w0:#x} node={isn:?} {d:02x?}"); }
                let tail = align_up(size_of_meta(uc, args[0]), 8);
                let wt = rd_u64(uc, ptr + tail);
                if let Some(nd) = uc.get_data().nodes.get(&wt).cloned() {
                    if nd.kind == "AnimBody" && nd.aux.len() >= 5 && in_app(uc, nd.aux[1]) {
                        let (anim_id, body_fn, body_ctx, self_meta, v_meta) = (nd.aux[0], nd.aux[1], nd.aux[2], nd.aux[3], nd.aux[4]);
                        let s_meta = if self_meta > 0x2_0000_0000 { self_meta } else { args[0] };
                        let r_meta = if v_meta > 0x2_0000_0000 { v_meta } else if args.len() > 1 { args[1] } else { 0 };
                        if r_meta > 0x2_0000_0000 {
                            let ssz = size_of_meta(uc, s_meta).clamp(8, 65536) as usize;
                            let mut sb = vec![0u8; ssz];
                            uc.mem_read(ptr, &mut sb).ok();
                            let self_buf = alloc(uc, ssz as u64 + 16, 16);
                            uc.mem_write(self_buf, &sb).ok();
                            let vsz = size_of_meta(uc, r_meta).clamp(16, 65536);
                            let v_out = alloc(uc, vsz + 64, 16);
                            uc.get_data_mut().anim_body_eval = Some((r_meta, v_out, s_meta, self_buf, anim_id, depth));
                            return Action::Call { target: body_fn, args: [self_buf, 0, 0, 0, 0, 0], x8: v_out, x20: body_ctx, then: Some(apres_anim_body) };
                        }
                    } else if nd.kind == "AnimValue" && !nd.aux.is_empty() {
                        let spec = uc.get_data().animations.get(&nd.aux[0]).copied();
                        uc.get_data_mut().anim_scopes.push(spec);
                        uc.get_data_mut().view_stack.push((ANIM_VALUE_POP_META, 0, depth));
                        uc.get_data_mut().view_stack.push((args[0], ptr, depth + 1));
                        continue;
                    }
                }
                let tagged = uc.get_data().nodes.get(&wt).filter(|n| n.kind == "ModTag").map(|n| (n.text.clone(), ptr));
                let inner = tagged.or_else(|| uc.get_data().nodes.get(&w0).filter(|n| n.kind == "Mod").map(|n| (n.text.clone(), n.aux[0])));
                let (mname, inner_ptr) = inner.unwrap_or((short.to_string(), ptr));
                uc.get_data_mut().view_log.push(format!("{pad}modificateur {mname}"));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Mod(mname.clone())));
                uc.get_data_mut().view_stack.push((args[0], inner_ptr, depth + 1));
                continue;
            }
            if (dn.contains("TupleViewVMn") && args.len() == 1) || (dn.contains("_TupleTabContentVMn") && args.len() == 2) {
                let tm = *args.last().unwrap();
                let elems = uc.get_data_mut().gargs.get(&tm).cloned().unwrap_or_else(|| vec![tm]);
                let is_tuple = rd_u64(uc, tm) == 0x301;
                let offl: Vec<u64> = (0..elems.len()).map(|i| if is_tuple { rd_u64(uc, tm + 32 + 16 * i as u64) } else { 0 }).collect();
                let tsz = size_of_meta(uc, tm).min(2048);
                let mut found = vec![];
                let mut o = 0;
                while o < tsz { let v = rd_u64(uc, ptr + o); if let Some(n) = uc.get_data_mut().nodes.get(&v) { found.push(format!("{o}:{}", n.kind)); } o += 8; }
                uc.get_data_mut().view_log.push(format!("{pad}TupleView ({} éléments) ptr={ptr:#x} offs={offl:?} taille={tsz} noeuds={found:?}", elems.len()));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                for (i, e) in elems.iter().enumerate().rev() {
                    let eo = if is_tuple { rd_u64(uc, tm + 32 + 16 * i as u64) } else { 0 };
                    uc.get_data_mut().view_stack.push((*e, ptr + eo, depth + 1));
                }
                continue;
            }
            if (dn.contains("7SwiftUI6VStackVMn") || dn.contains("7SwiftUI6HStackVMn") || dn.contains("7SwiftUI6ZStackVMn")) && args.len() == 1 {
                let (_, ca) = meta_size_align(uc, args[0]);
                let co = align_up(17, ca.max(1));
                let kind = if dn.contains("6VStack") { "VStack" } else if dn.contains("6HStack") { "HStack" } else { "ZStack" };
                let al = rd_u64(uc, ptr);
                let sp = f64::from_bits(rd_u64(uc, ptr + 8));
                let sp_tag = byte_at(uc, ptr + 16);
                uc.get_data_mut().view_log.push(format!("{pad}{kind} alignement={al:#x} espacement={sp} (nil={sp_tag})"));
                let label = match (kind, al) { ("VStack", 2) => "VStack/lead", ("VStack", 3) => "VStack/trail", _ => kind };
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Stack(label.to_string(), if sp_tag == 0 { sp } else { 8.0 })));
                uc.get_data_mut().view_stack.push((args[0], ptr + co, depth + 1));
                continue;
            }
            if dn.contains("7SwiftUI9LazyVGridVMn") && args.len() == 1 {
                let colonnes = rd_u64(uc, ptr).clamp(1, 16);
                let espacement = if byte_at(uc, ptr + 16) == 0 { f64::from_bits(rd_u64(uc, ptr + 8)) } else { 8.0 };
                uc.get_data_mut().view_log.push(format!("{pad}LazyVGrid colonnes={colonnes} espacement={espacement}"));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Stack(format!("Grid/{colonnes}"), espacement)));
                uc.get_data_mut().view_stack.push((args[0], ptr + 32, depth + 1));
                continue;
            }
            if dn.contains("7SwiftUI10ScrollViewVMn") && args.len() == 1 {
                uc.get_data_mut().view_log.push(format!("{pad}ScrollView"));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                uc.get_data_mut().view_stack.push((args[0], ptr, depth + 1));
                continue;
            }
            if dn.contains("7SwiftUI15NavigationStackVMn") && args.len() == 2 {
                uc.get_data_mut().view_log.push(format!("{pad}NavigationStack"));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                uc.get_data_mut().view_stack.push((args[1], ptr, depth + 1));
                continue;
            }
            if dn.contains("14NavigationLinkVMn") && args.len() == 2 {
                let w0 = rd_u64(uc, ptr);
                if let Some(nd) = uc.get_data().nodes.get(&w0).cloned().filter(|n| n.kind == "Container" && n.aux.len() >= 6) {
                    uc.get_data_mut().view_log.push(format!("{pad}NavigationLink"));
                    uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                    uc.get_data_mut().view_stack.push((args[0], nd.aux[5], depth + 1));
                    continue;
                }
            }
            if dn.contains("ModifiedContentVMn") && args.len() == 1 {
                uc.get_data_mut().view_stack.push((args[0], ptr, depth));
                continue;
            }
            if dn.contains("ModifiedContentVMn") && args.len() == 2 {
                let mn = type_name(uc, args[1]);
                if mn.contains("_EnvironmentKeyWritingModifierVMn") {
                    let off = rd_u32(uc, meta + 0x24) as u64;
                    let obj = rd_u64(uc, ptr + off + 8);
                    if uc.get_data_mut().trace { let mut raw = [0u8; 0x30]; uc.mem_read(ptr, &mut raw).ok(); eprintln!("[env] ptr={ptr:#x} off={off:#x} obj={obj:#x} {raw:02x?}"); for q in [obj, rd_u64(uc, ptr + 8)] { let mut r2 = [0u8; 0x30]; uc.mem_read(q, &mut r2).ok(); eprintln!("[env]   @{q:#x} {r2:02x?}"); } }
                    if obj != 0 && rd_u64(uc, obj) != 0 { uc.get_data_mut().env_objs.push(obj); }
                }
                uc.get_data_mut().view_log.push(format!("{pad}ModifiedContent (modificateur : {mn})"));
                if mn.contains("_AppearanceActionModifierVMn") {
                    let mo = rd_u32(uc, meta + 0x24) as u64;
                    let (f, c) = (rd_u64(uc, ptr + mo), rd_u64(uc, ptr + mo + 8));
                    if std::env::var("IPART_EV").is_ok() { eprintln!("[appear] f={f:#x} c={c:#x}"); }
                    if in_app(uc, f) {
                        let h = uc.get_data_mut();
                        let occ = *h.appear_occ.entry(f).or_insert(0);
                        h.appear_occ.insert(f, occ + 1);
                        if h.appeared.insert((f, occ)) {
                            h.pending_appears.push((f, c));
                        }
                    }
                }
                if mn.contains("_TaskModifierVMn") || mn.contains("_TaskModifier2VMn") || mn.contains("_TaskValueModifierVMn") || mn.contains("_TaskValueModifier2VMn") {
                    let mo = rd_u32(uc, meta + 0x24) as u64;
                    let (afp, cl) = (rd_u64(uc, ptr + mo), rd_u64(uc, ptr + mo + 8));
                    let id_hash = if mn.contains("Value") { rd_u64(uc, ptr + mo + 16) } else { 0 };
                    if std::env::var("IPART_EV").is_ok() { eprintln!("[task-mod] {mn} afp={afp:#x} cl={cl:#x} id={id_hash:#x}"); }
                    if in_app(uc, afp) {
                        let rel = rd_u32(uc, afp) as i32 as i64;
                        let target = (afp as i64 + rel) as u64;
                        let ctx_ok = cl > 0x1_0000_0000 || !fermeture_lit_contexte(uc, target);
                        if in_app(uc, target) && ctx_ok && uc.get_data_mut().tasks_ran.insert((afp, id_hash)) {
                            let fsz = (rd_u32(uc, afp + 4) as u64).clamp(64, 65536);
                            let ctx = alloc(uc, fsz + 64, 16);
                            wr_u64(uc, ctx, 0);
                            wr_u64(uc, ctx + 8, crate::emu::STUB_BASE);
                            let old22 = x(uc, 22);
                            uc.get_data_mut().saved22.push(old22);
                            uc.reg_write(R::X22, ctx).ok();
                            uc.get_data_mut().view_stack.clear();
                            return Action::Call { target, args: [0, 0, 0, 0, 0, 0], x8: 0, x20: cl, then: Some(apres_tache_vue) };
                        }
                    }
                }
                {
                    let mo = rd_u32(uc, meta + 0x24) as u64;
                    let base_mn = mn.split('<').next().unwrap_or(&mn);
                    let margs = uc.get_data().gargs.get(&args[1]).cloned().unwrap_or_default();
                    let rayon_de_forme = |uc: &mut Uc, sm: u64, sp: u64| -> f64 {
                        let sh = type_name(uc, sm);
                        if sh.contains("RoundedRectangle") { f64::from_bits(rd_u64(uc, sp)).clamp(0.0, 1000.0) }
                        else if sh.contains("Capsule") || sh.contains("Circle") { 1000.0 }
                        else { 0.0 }
                    };
                    let nom_mat = |b: u8| match b { 0 => "ultraThin", 1 => "thin", 2 => "regular", 3 => "bar", _ => "regular" };
                    let item = if base_mn.contains("_PaddingLayoutVMn") {
                        if uc.get_data_mut().trace { let r: Vec<String> = (0..7).map(|i| format!("{:x}", rd_u64(uc, ptr + mo + 8 * i))).collect(); let r2: Vec<String> = (0..40).map(|i| format!("{:x}", rd_u64(uc, ptr + 8 * i))).collect(); eprintln!("[padding] mo={mo} {r:?} brut={r2:?}"); }
                        let edges = rd_u64(uc, ptr + mo) & 0xf;
                        let present = rd_u64(uc, ptr + mo + 40) & 1 == 0;
                        let ins: Vec<f64> = (0..4).map(|i| if present { f64::from_bits(rd_u64(uc, ptr + mo + 8 + 8 * i)) } else { 16.0 }).collect();
                        let pick = |bit: u64, v: f64| if edges & bit != 0 && v.is_finite() && v >= 0.0 && v < 500.0 { v } else { 0.0 };
                        crate::ui::UiItem::Pad([pick(1, ins[0]), pick(2, ins[1]), pick(4, ins[2]), pick(8, ins[3])])
                    } else if base_mn.contains("_FlexFrameLayoutVMn") {
                        let tag = rd_u64(uc, ptr + mo + 40) & 0xff;
                        let mw = f64::from_bits(rd_u64(uc, ptr + mo + 32));
                        crate::ui::UiItem::Frame(if tag == 0 && !mw.is_nan() { Some(mw) } else { None })
                    } else if base_mn.contains("_FrameLayoutVMn") {
                        let dim = |uc: &mut Uc, at: u64| {
                            let v = f64::from_bits(rd_u64(uc, at));
                            if rd_u64(uc, at + 8) & 0xff == 0 && v.is_finite() && (0.0..5000.0).contains(&v) { Some(v) } else { None }
                        };
                        let (w, h) = (dim(uc, ptr + mo), dim(uc, ptr + mo + 16));
                        crate::ui::UiItem::Size(w, h)
                    } else if base_mn.contains("_AspectRatioLayoutVMn") {
                        let v = f64::from_bits(rd_u64(uc, ptr + mo));
                        if byte_at(uc, ptr + mo + 8) == 0 && v.is_finite() && v > 0.0 { crate::ui::UiItem::Ratio(v) } else { crate::ui::UiItem::Mod(mn.clone()) }
                    } else if base_mn.contains("_ForegroundStyleModifierVMn") && mn.contains("HierarchicalShapeStyleVMn") {
                        crate::ui::UiItem::Mod(format!("teinte={}", niveau_hierarchique(byte_at(uc, ptr + mo))))
                    } else if base_mn.contains("_ForegroundStyleModifierVMn") && mn.contains("14TintShapeStyleVMn") {
                        crate::ui::UiItem::EnvColor("accent".into())
                    } else if base_mn.contains("_ForegroundStyleModifierVMn") && mn.contains("5ColorVMn") {
                        let v = rd_u64(uc, ptr + mo);
                        match uc.get_data().nodes.get(&v).filter(|n| n.kind == "Color" && !n.text.is_empty()) {
                            Some(n) => crate::ui::UiItem::EnvColor(n.text.clone()),
                            None => crate::ui::UiItem::Mod(mn.clone()),
                        }
                    } else if base_mn.contains("_BackgroundStyleModifierVMn") && margs.len() == 1 {
                        let sn = type_name(uc, margs[0]);
                        if sn.contains("5ColorVMn") {
                            let v = rd_u64(uc, ptr + mo);
                            match uc.get_data().nodes.get(&v).filter(|n| n.kind == "Color" && !n.text.is_empty()) {
                                Some(n) => crate::ui::UiItem::Mod(format!("bgColor={}|0", n.text)),
                                None => crate::ui::UiItem::Mod(mn.clone()),
                            }
                        } else if sn.contains("8MaterialVMn") {
                            crate::ui::UiItem::Mod(format!("bgMat={}|0", nom_mat(byte_at(uc, ptr + mo))))
                        } else {
                            crate::ui::UiItem::Mod(mn.clone())
                        }
                    } else if base_mn.contains("_InsettableBackgroundShapeModifierVMn") && margs.len() == 2 {
                        let (sz_s, _) = meta_size_align(uc, margs[0]);
                        let (_, al_f) = meta_size_align(uc, margs[1]);
                        let shape_off = align_up(sz_s, al_f.max(1));
                        let r = rayon_de_forme(uc, margs[1], ptr + mo + shape_off);
                        let sn = type_name(uc, margs[0]);
                        if sn.contains("5ColorVMn") {
                            let v = rd_u64(uc, ptr + mo);
                            match uc.get_data().nodes.get(&v).filter(|n| n.kind == "Color" && !n.text.is_empty()) {
                                Some(n) => crate::ui::UiItem::Mod(format!("bgColor={}|{r:.2}", n.text)),
                                None => crate::ui::UiItem::Mod(mn.clone()),
                            }
                        } else if sn.contains("8MaterialVMn") {
                            crate::ui::UiItem::Mod(format!("bgMat={}|{r:.2}", nom_mat(byte_at(uc, ptr + mo))))
                        } else {
                            crate::ui::UiItem::Mod(mn.clone())
                        }
                    } else if base_mn.contains("_OffsetEffectVMn") {
                        let dx = f64::from_bits(rd_u64(uc, ptr + mo));
                        let dy = f64::from_bits(rd_u64(uc, ptr + mo + 8));
                        let dx = if dx.is_finite() && dx.abs() < 10000.0 { dx } else { 0.0 };
                        let dy = if dy.is_finite() && dy.abs() < 10000.0 { dy } else { 0.0 };
                        let [idx, idy] = interpoler_effet(uc, "offset", [dx, dy]);
                        crate::ui::UiItem::Mod(format!("offset={idx:.2},{idy:.2}"))
                    } else if base_mn.contains("_OpacityEffectVMn") {
                        let a = f64::from_bits(rd_u64(uc, ptr + mo));
                        let a = if a.is_finite() { a.clamp(0.0, 1.0) } else { 1.0 };
                        let [ia, _] = interpoler_effet(uc, "opacity", [a, 0.0]);
                        crate::ui::UiItem::Mod(format!("opacity={:.3}", ia.clamp(0.0, 1.0)))
                    } else if base_mn.contains("_ScaleEffectVMn") {
                        let sx = f64::from_bits(rd_u64(uc, ptr + mo));
                        let sy = f64::from_bits(rd_u64(uc, ptr + mo + 8));
                        let sx = if sx.is_finite() && (0.01..10.0).contains(&sx) { sx } else { 1.0 };
                        let sy = if sy.is_finite() && (0.01..10.0).contains(&sy) { sy } else { 1.0 };
                        let [isx, isy] = interpoler_effet(uc, "scale", [sx, sy]);
                        crate::ui::UiItem::Mod(format!("scale={isx:.3},{isy:.3}"))
                    } else if base_mn.contains("_ClipEffectVMn") && margs.len() == 1 {
                        let r = rayon_de_forme(uc, margs[0], ptr + mo);
                        crate::ui::UiItem::Mod(format!("clip={r:.2}"))
                    } else if base_mn.contains("_EnvironmentKeyWritingModifierVMn") && mn.contains("13TextAlignmentOMn") {
                        crate::ui::UiItem::Mod(format!("alignement={}", byte_at(uc, ptr + mo + 8)))
                    } else if base_mn.contains("_EnvironmentKeyWritingModifierVMn") && mn.contains("Optional<") && mn.contains("SiVMn") && byte_at(uc, ptr + mo + 16) == 0 {
                        crate::ui::UiItem::Mod(format!("lignes={}", rd_u64(uc, ptr + mo + 8)))
                    } else if base_mn.contains("_EnvironmentKeyWritingModifierVMn") {
                        let v = rd_u64(uc, ptr + mo + 8);
                        match uc.get_data_mut().nodes.get(&v).cloned() {
                            Some(n) if n.kind == "Font" => crate::ui::UiItem::EnvFont(n),
                            Some(n) if n.kind == "Color" => crate::ui::UiItem::EnvColor(n.text),
                            _ => crate::ui::UiItem::Mod(mn.clone()),
                        }
                    } else if base_mn.contains("_TagTraitWritingModifierVMn") && margs.len() == 1 {
                        let sz = size_of_meta(uc, margs[0]).clamp(1, 16) as usize;
                        let mut raw = vec![0u8; sz];
                        uc.mem_read(ptr + mo, &mut raw).ok();
                        crate::ui::UiItem::Mod(format!("tag:{}", octets_hexa(&raw)))
                    } else if base_mn.contains("_TraitWritingModifierVMn") && mn.contains("TagValueTraitKey") && margs.len() == 1 {
                        let vm = uc.get_data().gargs.get(&margs[0]).and_then(|a| a.first().copied()).unwrap_or(0);
                        let sz = if vm > 0x2_0000_0000 { size_of_meta(uc, vm).clamp(1, 16) as usize } else { 1 };
                        let mut raw = vec![0u8; sz];
                        uc.mem_read(ptr + mo, &mut raw).ok();
                        crate::ui::UiItem::Mod(format!("tag:{}", octets_hexa(&raw)))
                    } else { crate::ui::UiItem::Mod(mn.clone()) };
                    uc.get_data_mut().ui_items.push((depth, item));
                }
                uc.get_data_mut().view_stack.push((args[0], ptr, depth + 1));
                continue;
            }
        }
        let Some(conf) = (if in_app(uc, desc) { conformance_of(uc, desc, "ViewMp") } else { None }) else {
            let w0 = rd_u64(uc, ptr);
            let node = uc.get_data_mut().nodes.get(&w0).cloned();
            if let Some(nd) = node.clone().filter(|n| n.kind == "Mod" && n.aux.len() >= 2 && n.aux[1] > 0x1_0000_0000) {
                uc.get_data_mut().view_log.push(format!("{pad}modificateur {}", nd.text));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Mod(nd.text.clone())));
                uc.get_data_mut().view_stack.push((nd.aux[1], nd.aux[0], depth + 1));
                continue;
            }
            if uc.get_data_mut().trace { let tn = type_name(uc, meta); eprintln!("[feuille] {tn} noeud={:?}", node.as_ref().map(|n| (n.kind.clone(), n.text.clone()))); }
            if let Some(nd) = node {
                let ft = if nd.font != 0 { uc.get_data_mut().nodes.get(&nd.font).map(|f| format!("{} {:?}", f.text, f.aux)).unwrap_or_default() } else { String::new() };
                uc.get_data_mut().view_log.push(format!("{pad}{}  texte={:?} police=[{ft}] mods={:?} aux={:x?}", nd.kind, nd.text, nd.mods, nd.aux));
                let mut leaf = nd.clone();
                if leaf.kind == "TextField" && leaf.aux.len() >= 2 {
                    if let Some(v) = uc.get_data_mut().typed.get(&(leaf.aux[0], leaf.text.clone())) { leaf.value = v.clone(); }
                }
                if nd.kind == "Canvas" && nd.aux.len() >= 2 && in_app(uc, nd.aux[0]) {
                    let h = uc.get_data_mut();
                    let gc_id = h.canvas_next.max(1);
                    h.canvas_next = gc_id + 1;
                    h.canvas_ctxs.insert(gc_id, (1.0, 0.0, 0.0, 0.0, Vec::new()));
                    let (rw, rh) = (400.0f64, 200.0f64);
                    h.canvas_eval = Some((gc_id, depth, rw, rh));
                    let ctx_slot = alloc(uc, 16, 8);
                    wr_u64(uc, ctx_slot, gc_id);
                    uc.reg_write(R::D0, rw.to_bits()).ok();
                    uc.reg_write(R::D1, rh.to_bits()).ok();
                    return Action::Call { target: nd.aux[0], args: [ctx_slot, 0, 0, 0, 0, 0], x8: 0, x20: nd.aux[1], then: Some(finish_canvas_eval) };
                }
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Leaf(leaf)));
                if nd.kind == "Container" {
                    uc.get_data_mut().ui_items.pop();
                    if let Some(icon) = nd.mods.iter().find_map(|m| m.strip_prefix("icone:")) {
                        let entry = format!("{}|{}", nd.text, icon);
                        let items = &mut uc.get_data_mut().ui_items;
                        let first = !matches!(items.first(), Some((_, crate::ui::UiItem::Leaf(n))) if n.kind == "TabBar");
                        if first {
                            let bar = crate::ui::Node { kind: "TabBar".into(), ..Default::default() };
                            items.insert(0, (0, crate::ui::UiItem::Leaf(bar)));
                        }
                        let choisi = uc.get_data().onglet;
                        let mut rang = 0;
                        if let Some((_, crate::ui::UiItem::Leaf(n))) = uc.get_data_mut().ui_items.first_mut() {
                            rang = n.mods.len();
                            n.mods.push(entry);
                            n.value = choisi.to_string();
                        }
                        if rang != choisi { continue; }
                    }
                    uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                } else if nd.kind == "Picker" {
                    uc.get_data_mut().ui_items.pop();
                    let sm = nd.aux.get(6).copied().unwrap_or(0);
                    let val_sz = if sm > 0x2_0000_0000 { size_of_meta(uc, sm).clamp(1, 16) as usize } else { 1 };
                    let (bs, bkp) = (nd.aux.first().copied().unwrap_or(0), nd.aux.get(1).copied().unwrap_or(0));
                    let sel = lire_liaison_octets(uc, bs, bkp, val_sz);
                    let sel_hex = octets_hexa(&sel);
                    let id = uc.get_data().pickers.len();
                    uc.get_data_mut().pickers.push((bs, bkp, val_sz));
                    uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Stack(format!("Picker:{id}:{sel_hex}"), 0.0)));
                }
                if (nd.kind == "Button" || nd.kind == "Container" || nd.kind == "Picker") && nd.aux.len() >= 6 && nd.aux[4] > 0x2_0000_0000 {
                    uc.get_data_mut().view_stack.push((nd.aux[4], nd.aux[5], depth + 1));
                }
                continue;
            }
            if name == "7SwiftUI6SpacerVMn" {
                uc.get_data_mut().view_log.push(format!("{pad}Spacer"));
                let leaf = crate::ui::Node { kind: "Spacer".into(), ..Default::default() };
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Leaf(leaf)));
                continue;
            }
            if name == "7SwiftUI7DividerVMn" {
                uc.get_data_mut().view_log.push(format!("{pad}Divider"));
                let leaf = crate::ui::Node { kind: "Divider".into(), ..Default::default() };
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Leaf(leaf)));
                continue;
            }
            if name == "7SwiftUI14LinearGradientVMn" {
                let arr = rd_u64(uc, ptr);
                let cols: Vec<String> = crate::ui::lire_arrets_degrade(uc, arr).into_iter().map(|(_, c)| c).collect();
                let sx = f64::from_bits(rd_u64(uc, ptr + 8));
                let sy = f64::from_bits(rd_u64(uc, ptr + 16));
                let ex = f64::from_bits(rd_u64(uc, ptr + 24));
                let ey = f64::from_bits(rd_u64(uc, ptr + 32));
                let (sx, sy, ex, ey) = if [sx, sy, ex, ey].iter().all(|v| v.is_finite() && (-2.0..=2.0).contains(v)) { (sx, sy, ex, ey) } else { (0.0, 0.0, 1.0, 1.0) };
                uc.get_data_mut().view_log.push(format!("{pad}LinearGradient couleurs={cols:?} ({sx},{sy})->({ex},{ey})"));
                let leaf = crate::ui::Node { kind: "LinearGradient".into(), text: cols.join("|"), mods: vec![format!("pts:{sx},{sy},{ex},{ey}")], ..Default::default() };
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Leaf(leaf)));
                continue;
            }
            let mots: Vec<u64> = (0..10).map(|i| rd_u64(uc, ptr + 8 * i)).collect();
            uc.get_data_mut().view_log.push(format!("{pad}{name}  [primitive SwiftUI] meta={meta:#x} ptr={ptr:#x} mots={mots:x?}"));
            if std::env::var("IPART_EV").is_ok() {
                for w in &mots {
                    if (0x3_0000_0000..0x4_0000_0000).contains(w) {
                        let mut b = [0u8; 48];
                        uc.mem_read(*w, &mut b).ok();
                        let t: String = b.iter().map(|c| if (32..127).contains(c) { *c as char } else { '.' }).collect();
                        eprintln!("[prim-word] {w:#x} {t}");
                    }
                }
            }
            continue;
        };
        inject_environment(uc, desc, meta, ptr);
        attach_states(uc, desc, meta, ptr, &name);
        let wt = witness_table(uc, conf, meta);
        let body = find_witness(uc, wt, "ViewP4body4BodyQzvgTq");
        let assoc = find_witness(uc, wt, "ViewPTl");
        let body_name = uc.get_data_mut().data_names.get(&body).cloned().unwrap_or_default();
        if name.starts_with("EdgeGestureDeferringHost") {
            let inner = uc.get_data_mut().gargs.get(&meta).and_then(|a| a.first().copied()).unwrap_or_else(|| rd_u64(uc, meta + 0x10));
            if inner > 0x2_0000_0000 {
                uc.get_data_mut().view_log.push(format!("{pad}{name}  [hôte UIKit transparent]"));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Group));
                uc.get_data_mut().view_stack.push((inner, ptr, depth + 1));
                continue;
            }
        }
        if body_name.contains("Representable") {
            if std::env::var("IPART_UIK").is_ok() {
                let cs: Vec<(u64, String)> = uc.get_data_mut().conformances.iter().filter(|(t, _, _)| *t == desc).map(|(_, c, p)| (*c, p.clone())).collect();
                for (c, pn) in cs { let wt2 = witness_table(uc, c, meta); let ents = uc.get_data_mut().wtables.get(&wt2).cloned().unwrap_or_default(); eprintln!("[uik] {name} conf={c:#x} proto={pn} wt={wt2:#x} entrées={ents:x?}"); }
            }
            uc.get_data_mut().view_log.push(format!("{pad}{name}  [UIKit enveloppé : {}]", body_name.trim_start_matches("_$s7SwiftUI")));
            continue;
        }
        if body == 0 || assoc == 0 {
            uc.get_data_mut().view_log.push(format!("{pad}{name}  [conformance View sans body/Body]"));
            continue;
        }
        if uc.get_data_mut().trace { let mut raw = [0u8; 48]; uc.mem_read(assoc, &mut raw).ok(); eprintln!("[assoc] {assoc:#x}: {raw:02x?}"); }
        let view_args = uc.get_data_mut().gargs.get(&meta).cloned().unwrap_or_default();
        let saved_ctx = std::mem::replace(&mut uc.get_data_mut().gctx, view_args);
        let body_meta = meta_from_mangled(uc, assoc & !1, 0x4000);
        uc.get_data_mut().gctx = saved_ctx;
        let bn = type_name(uc, body_meta);
        if est_never(&bn) {
            if std::env::var("IPART_UIK").is_ok() {
                let cs: Vec<(u64, String)> = uc.get_data_mut().conformances.iter().filter(|(t, _, _)| *t == desc).map(|(_, c, p)| (*c, p.clone())).collect();
                for (c, pn) in cs { let wt2 = witness_table(uc, c, meta); let ents = uc.get_data_mut().wtables.get(&wt2).cloned().unwrap_or_default(); eprintln!("[uik] {name} conf={c:#x} proto={pn} wt={wt2:#x} entrées={ents:x?}"); }
            }
            if let Some(conf) = conformance_of(uc, desc, "UIViewRepresentableMp") {
                let wt2 = witness_table(uc, conf, meta);
                let make = find_witness(uc, wt2, "makeC07context");
                uc.get_data_mut().view_log.push(format!("{pad}{name}  [UIViewRepresentable]"));
                uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Leaf(crate::ui::Node { kind: "PadSurface".into(), ..Default::default() })));
                let upd = find_witness(uc, wt2, "updateC0_7context");
                if std::env::var("IPART_UIK").is_ok() { let d: Vec<u64> = (0..12).map(|i| rd_u64(uc, ptr + 8 * i)).collect(); eprintln!("[uik-self] {ptr:#x} {d:x?}"); }
                { let ctx = alloc(uc, 512, 16); let u = &mut uc.get_data_mut().objc.uik; u.upd = upd; u.rep_ptr = ptr; u.ctx = ctx; }
                if make != 0 && uc.get_data_mut().objc.uik.pad_view == 0 {
                    uc.get_data_mut().objc.uik.make = make;
                    if let Some(demande) = crate::objc::demander_orientation(uc) { return demande; }
                    return crate::uikit::creer_vue(uc);
                }
                let v = uc.get_data_mut().objc.uik.pad_view;
                if v != 0 { return crate::uikit::update_then_draw(uc, v); }
                continue;
            }
            uc.get_data_mut().view_log.push(format!("{pad}{name}  [UIKit enveloppé, Body = Never]"));
            continue;
        }
        if uc.get_data_mut().trace { let mut raw = [0u8; 0x30]; uc.mem_read(ptr, &mut raw).ok(); eprintln!("[walk] {name} ptr={ptr:#x} {raw:02x?}"); }
        uc.get_data_mut().view_log.push(format!("{pad}{name}  -> body: {bn}"));
        let sz = size_of_meta(uc, body_meta).max(16);
        let out = alloc(uc, sz + 64, 16);
        uc.get_data_mut().view_stack.push((body_meta, out, depth + 1));
        return Action::Call { target: body, args: [meta, wt, 0, 0, 0, 0], x8: out, x20: ptr, then: Some(eval_next) };
    }
}

fn inject_environment(uc: &mut Uc, desc: u64, meta: u64, ptr: u64) {
    if rd_u32(uc, desc) & 0x1f != 17 { return; }
    let n = rd_u32(uc, desc + 0x14) as u64;
    let f = rel32(uc, desc + 16);
    for i in 0..n {
        let rec = f + 16 + i * 12;
        if rd_u32(uc, rec + 4) == 0 { continue; }
        let t = rel32(uc, rec + 4);
        let fm = meta_from_mangled(uc, t, 0x4000);
        if uc.get_data_mut().trace { let tn = type_name(uc, fm); eprintln!("[env] champ {i} type {tn}"); }
        let tname = type_name(uc, fm);
        if tname.contains("11EnvironmentV") && !tname.contains("EnvironmentObject") {
            let off = rd_u32(uc, meta + 0x10 + i * 4) as u64;
            crate::ui::resolve_environment_object(uc, ptr + off, fm);
            continue;
        }
        if !tname.contains("EnvironmentObjectVMn") { continue; }
        let Some(target) = uc.get_data_mut().gargs.get(&fm).and_then(|a| a.first().copied()) else { continue };
        let objs = uc.get_data_mut().env_objs.clone();
        if uc.get_data_mut().trace { let isas: Vec<u64> = objs.iter().map(|o| rd_u64(uc, *o)).collect(); eprintln!("[env] cible={target:#x} objets={objs:x?} isas={isas:x?}"); }
        let found = objs.iter().rev().find(|o| rd_u64(uc, **o) == target).copied();
        if let Some(obj) = found {
            let off = rd_u32(uc, meta + 0x10 + i * 4) as u64;
            wr_u64(uc, ptr + off, obj);
        }
    }
}

fn geo_done(uc: &mut Uc) -> Action {
    if std::env::var("IPART_EV").is_ok() {
        let out = uc.get_data_mut().geo_out;
        let mut d = [0u8; 64];
        uc.mem_read(out, &mut d).ok();
        eprintln!("[geo-done] x0={:#x} x1={:#x} out={out:#x} {d:02x?}", x(uc, 0), x(uc, 1));
    }
    eval_next(uc)
}

fn swiftui_generic_arity(name: &str) -> Option<u32> {
    if name.contains("7SwiftUI15NavigationStackVMa") || name.contains("7SwiftUI15ModifiedContentVMa") { Some(2) }
    else if name.contains("7SwiftUI18_TaskValueModifierVMa") || name.contains("7SwiftUI19_TaskValueModifier2VMa") || name.contains("7SwiftUI22PlaceholderContentViewVMa") { Some(1) }
    else { None }
}

pub fn accessor(uc: &mut Uc) -> Action {
    let name = uc.get_data_mut().cur_name.clone();
    let key = format!("acc:{name}");
    if let Some(m) = uc.get_data_mut().gmetas.get(&key) { return Action::Ret2(*m, 0); }
    let arity = if name.contains("_ConditionalContentV7StorageOMa") { 2 } else if name.contains("11EnvironmentV7ContentOMa") || name.contains("9LazyStateV7StorageOMa") { 1 } else { 0 };
    if arity > 0 {
        let mn = name.replacen("OMa", "OMn", 1);
        let desc = uc.get_data_mut().data_names.iter().find(|(_, n)| **n == mn).map(|(a, _)| *a);
        if let Some(d) = desc {
            let args: Vec<u64> = (0..arity).map(|i| x(uc, 1 + i)).collect();
            let m = generic_meta(uc, d, args);
            return Action::Ret2(m, 0);
        }
    }
    if let Some(count) = swiftui_generic_arity(&name) {
        let mn = name.replacen("VMa", "VMn", 1);
        let desc = uc.get_data_mut().data_names.iter().find(|(_, n)| **n == mn).map(|(a, _)| *a);
        if let Some(d) = desc {
            let args: Vec<u64> = (0..count).map(|i| x(uc, 1 + i)).collect();
            let m = generic_meta(uc, d, args);
            return Action::Ret2(m, 0);
        }
    }
    if name.contains("7SwiftUI13_TaskModifierVMa") || name.contains("7SwiftUI14_TaskModifier2VMa") {
        let mn = name.replacen("VMa", "VMn", 1);
        let desc = uc.get_data_mut().data_names.iter().find(|(_, n)| **n == mn).map(|(a, _)| *a).unwrap_or(0);
        let m = make_meta(uc, desc, 32, 8, &[0, 16]);
        uc.get_data_mut().gmetas.insert(key, m);
        return Action::Ret2(m, 0);
    }
    let (s, a) = info_of_import(&name);
    let m = make_meta(uc, 0, s, a, &[]);
    if std::env::var("IPART_MK").is_ok() { eprintln!("[acc] {m:#x} {name} size={s}"); }
    uc.get_data_mut().gmetas.insert(key, m);
    if name.contains("NWConnectionC5StateOMa") { uc.get_data_mut().nw_state_meta = m; }
    if name.contains("NWEndpointOMa") { uc.get_data_mut().nw_endpoint_meta = m; }
    Action::Ret2(m, 0)
}

pub const ERR_SEC_NOT_AVAILABLE: i32 = -25291;

pub fn keychain_constant(key: &str) -> &str {
    match key {
        "Class" => "class",
        "ClassGenericPassword" => "genp",
        "ClassInternetPassword" => "inet",
        "AttrAccount" => "acct",
        "AttrService" => "svce",
        "AttrAccessGroup" => "agrp",
        "AttrAccessible" => "pdmn",
        "AttrAccessibleWhenUnlocked" => "ak",
        "AttrAccessibleAfterFirstUnlock" => "ck",
        "AttrAccessibleWhenUnlockedThisDeviceOnly" => "aku",
        "AttrAccessibleAfterFirstUnlockThisDeviceOnly" => "cku",
        "AttrSynchronizable" => "sync",
        "AttrLabel" => "labl",
        "ValueData" => "v_Data",
        "ReturnData" => "r_Data",
        "ReturnAttributes" => "r_Attributes",
        "MatchLimit" => "m_Limit",
        "MatchLimitOne" => "m_LimitOne",
        "MatchLimitAll" => "m_LimitAll",
        other => other,
    }
}

pub fn prebuild_stdlib_metadata(uc: &mut Uc) {
    let list: Vec<(u64, String)> = uc.get_data_mut().data_names.iter().map(|(a, n)| (*a, n.clone())).collect();
    for (addr, name) in list {
        let n = name.strip_prefix('_').unwrap_or(&name);
        if n.starts_with("NS") && n.ends_with("AttributeName") {
            let o = crate::foundation::new_str(uc, &n["NS".len()..n.len() - "AttributeName".len()]);
            wr_u64(uc, addr, o);
            continue;
        }
        if let Some(key) = n.strip_prefix("kSec") {
            let o = crate::foundation::new_str(uc, keychain_constant(key));
            wr_u64(uc, addr, o);
            continue;
        }
        let wv = match n {
            "$sBOWV" | "$sBbWV" | "$sBoWV" | "$sBi64_WV" => Some((8u64, 8u64)),
            "$sBi16_WV" => Some((2, 2)),
            "$syycWV" => Some((16, 8)),
            _ => None,
        };
        if let Some((sz, al)) = wv {
            let h = uc.get_data_mut();
            let (copy, destroy, tag, inject) = (h.stub_by_name["__vw_copy"], h.stub_by_name["__vw_destroy"], h.stub_by_name["__vw_enumtag"], h.stub_by_name["__vw_inject"]);
            let (getsp, storesp) = (h.stub_by_name["__vw_getsp"], h.stub_by_name["__vw_storesp"]);
            for (i, v) in [copy, destroy, copy, copy, copy, copy, getsp, storesp].iter().enumerate() { wr_u64(uc, addr + i as u64 * 8, *v); }
            wr_u64(uc, addr + 0x58, tag);
            wr_u64(uc, addr + 0x60, destroy);
            wr_u64(uc, addr + 0x68, inject);
            wr_u64(uc, addr + 0x40, sz);
            wr_u64(uc, addr + 0x48, align_up(sz, al));
            uc.mem_write(addr + 0x50, &((al - 1) as u32).to_le_bytes()).ok();
            continue;
        }
        let Some((size, align)) = taille_de_metadonnee_importee(n) else { continue };
        fill_meta(uc, addr - META_OFFSET, size, align, 0);
    }
}

fn taille_de_metadonnee_importee(n: &str) -> Option<(u64, u64)> {
    Some(match n {
            "$s12CoreGraphics7CGFloatVN" => (8, 8),
            "$s10Foundation3URLVN" | "$s10Foundation4DataVN" => (16, 8), "$s10Foundation4DateVN" => (8, 8), "$s10Foundation4UUIDVN" => (16, 1),
            "$s7SwiftUI14LinearGradientVN" => (40, 8), "$s7SwiftUI4TextVN" => (32, 8),
            "$s7SwiftUI5ColorVN" | "$s7SwiftUI5ImageVN" | "$s7SwiftUI4FontVN" | "$s7SwiftUI4PathVN" => (8, 8),
            "$sSbN" => (1, 1), "$sSiN" | "$sSuN" | "$sSdN" => (8, 8), "$sSfN" => (4, 4), "$sSSN" => (16, 8),
            _ => return None,
    })
}

fn finish_canvas_eval(uc: &mut Uc) -> Action {
    if let Some((gc_id, depth, largeur, hauteur)) = uc.get_data_mut().canvas_eval.take() {
        let ops = uc.get_data_mut().canvas_ctxs.remove(&gc_id).map(|c| c.4).unwrap_or_default();
        let pad = "  ".repeat(depth);
        if std::env::var("IPART_EV").is_ok() {
            uc.get_data_mut().view_log.push(format!("{pad}Canvas ops={} ({largeur}x{hauteur}) {ops:?}", ops.len()));
        } else {
            uc.get_data_mut().view_log.push(format!("{pad}Canvas ops={} ({largeur}x{hauteur})", ops.len()));
        }
        let leaf = crate::ui::Node {
            kind: "Canvas".into(),
            canvas: Some(crate::ui::CanvasDessin { largeur, hauteur, ops }),
            ..Default::default()
        };
        uc.get_data_mut().ui_items.push((depth, crate::ui::UiItem::Leaf(leaf)));
    }
    eval_next(uc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_run_length_stays_between_half_and_full_window() {
        assert_eq!(minimum_merge_run_length(10), 10);
        assert_eq!(minimum_merge_run_length(63), 63);
        for c in [64u64, 65, 100, 1000, 123_456] {
            let r = minimum_merge_run_length(c);
            assert!((32..64).contains(&r), "{c} -> {r}");
        }
    }

    #[test]
    fn uuid_text_has_the_canonical_shape_and_version_bits() {
        let lo = u64::from_le_bytes([0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0x4d, 0xef]);
        let hi = u64::from_le_bytes([0x80, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77]);
        assert_eq!(format_uuid(lo, hi), "12345678-9ABC-4DEF-8011-223344556677");
    }

    #[test]
    fn task_priorities_use_the_documented_raw_values() {
        assert_eq!(task_priority("_$sScP13userInitiatedScPvgZ"), Some(0x19));
        assert_eq!(task_priority("_$sScP10backgroundScPvgZ"), Some(0x09));
        assert_eq!(task_priority("_$sScP7unknownScPvgZ"), None);
    }

    #[test]
    fn un_accesseur_generique_depend_de_ses_arguments() {
        use unicorn_engine::unicorn_const::{Arch, Mode, Prot};
        const BASE: u64 = 0x2_0000_0000;
        let mut uc = unicorn_engine::Unicorn::new_with_data(Arch::ARM64, Mode::LITTLE_ENDIAN, crate::emu::Host::default()).unwrap();
        uc.mem_map(BASE, 0x10_0000, Prot::ALL).unwrap();
        let h = uc.get_data_mut();
        h.heap_next = BASE + 0x1000;
        for n in ["__vw_copy", "__vw_destroy", "__vw_enumtag", "__vw_inject", "__vw_getsp", "__vw_storesp"] {
            h.stub_by_name.insert(n.into(), BASE);
        }
        h.data_names.insert(BASE + 0x100, "_$s7SwiftUI15NavigationStackVMn".into());
        h.cur_name = "_$s7SwiftUI15NavigationStackVMa".into();
        let petit = make_meta_at(&mut uc, 0, 16, 8, &[], 0x10);
        let grand = make_meta_at(&mut uc, 0, 800, 8, &[], 0x10);
        let mut taille = |racine: u64| {
            uc.reg_write(R::X1, petit).unwrap();
            uc.reg_write(R::X2, racine).unwrap();
            let Action::Ret2(m, _) = accessor(&mut uc) else { panic!("l'accesseur ne rend pas de métadonnée") };
            meta_size_align(&uc, m).0
        };
        let premiere = taille(petit);
        let seconde = taille(grand);
        assert!(seconde > premiere && seconde >= 800, "{premiere} puis {seconde}");
    }

    #[test]
    fn arite_des_accesseurs_swiftui() {
        assert_eq!(swiftui_generic_arity("_$s7SwiftUI15NavigationStackVMa"), Some(2));
        assert_eq!(swiftui_generic_arity("_$s7SwiftUI4TextVMa"), None);
    }

    #[test]
    fn tailles_figees_des_types_swiftui() {
        assert_eq!(real_leaf_size("7SwiftUI18LocalizedStringKeyVMn"), Some(32));
        assert_eq!(real_leaf_size("7SwiftUI12_AspectRatioLayoutVMn"), Some(10));
        assert_eq!(real_leaf_size("7SwiftUI3FooVMn"), None);
    }

    #[test]
    fn arite_des_types_opaques_importes() {
        assert_eq!(opaque_arity_from_name("_$s7SwiftUI4ViewPAAE21navigationDestination3for11destinationQrqd__m_qd_0_qd__ctSHRd__AaBRd_0_r0_lFQOMQ"), Some(3));
        assert_eq!(opaque_arity_from_name("_$s7SwiftUI4ViewPAAE8onChange2of7initial_Qrqd___Sbyqd___qd__tctSQRd__lFQOMQ"), Some(2));
        assert_eq!(opaque_arity_from_name("_$s7SwiftUI4TextVMn"), None);
    }

    #[test]
    fn le_nom_d_un_modificateur_opaque_lit_son_identifiant_swift() {
        assert_eq!(nom_modificateur_opaque("_$s7SwiftUI4ViewPAAE11buttonStyleyQrqd__AA015PrimitiveButtonE0Rd__lFQOMQ"), "buttonStyle");
        assert_eq!(nom_modificateur_opaque("_$s7SwiftUI4ViewPAAE15navigationTitleyQrAA18LocalizedStringKeyVFQOMQ"), "navigationTitle");
        assert_eq!(nom_modificateur_opaque("_$s7SwiftUI4ViewPAAE5sheet11isPresented9onDismiss7contentQrAA7BindingVySbG_yycSgqd__yctAaBRd__lFQOMQ"), "sheet");
    }

    #[test]
    fn modified_content_conserve_le_noeud_mod_d_un_enfant_opaque() {
        use unicorn_engine::unicorn_const::{Arch, Mode, Prot};
        const BASE: u64 = 0x2_0000_0000;
        let mut uc = unicorn_engine::Unicorn::new_with_data(Arch::ARM64, Mode::LITTLE_ENDIAN, crate::emu::Host::default()).unwrap();
        uc.mem_map(BASE, 0x20_0000, Prot::ALL).unwrap();
        let h = uc.get_data_mut();
        h.heap_next = BASE + 0x1000;
        for n in ["__vw_copy", "__vw_destroy", "__vw_enumtag", "__vw_inject", "__vw_getsp", "__vw_storesp"] {
            h.stub_by_name.insert(n.into(), BASE);
        }
        let d_mod = BASE + 0x100;
        let d_qomq = BASE + 0x120;
        let d_pad = BASE + 0x140;
        let d_btn = BASE + 0x160;
        let d_sty = BASE + 0x180;
        h.data_names.insert(d_mod, "_$s7SwiftUI15ModifiedContentVMn".into());
        h.data_names.insert(d_qomq, "_$s7SwiftUI4ViewPAAE11buttonStyleyQrqd__AA015PrimitiveButtonE0Rd__lFQOMQ".into());
        h.data_names.insert(d_pad, "_$s7SwiftUI14_PaddingLayoutVMn".into());
        h.data_names.insert(d_btn, "_$s7SwiftUI6ButtonVMn".into());
        h.data_names.insert(d_sty, "_$s7SwiftUI19BorderedButtonStyleVMn".into());
        let m_btn = make_meta_at(&mut uc, d_btn, 16, 8, &[], 0x10);
        let m_sty = make_meta_at(&mut uc, d_sty, 1, 1, &[], 0x10);
        let m_pad = make_meta_at(&mut uc, d_pad, 48, 8, &[], 0x10);
        let m_qomq = generic_meta(&mut uc, d_qomq, vec![m_btn, m_sty]);
        let m_outer = generic_meta(&mut uc, d_mod, vec![m_qomq, m_pad]);
        let btn_node = crate::ui::new_node(&mut uc, "Button", "Sign In", vec![]);
        let inner_buf = alloc(&mut uc, 64, 16);
        wr_u64(&mut uc, inner_buf, btn_node);
        let mod_node = crate::ui::new_node(&mut uc, "Mod", "buttonStyle=bordered", vec![inner_buf]);
        let outer_buf = alloc(&mut uc, 256, 16);
        wr_u64(&mut uc, outer_buf, mod_node);
        uc.get_data_mut().view_stack.push((m_outer, outer_buf, 0));
        eval_next(&mut uc);
        let items = &uc.get_data().ui_items;
        assert!(items.iter().any(|(_, it)| matches!(it, crate::ui::UiItem::Mod(m) if m == "buttonStyle=bordered")), "{items:?}");
        assert!(items.iter().any(|(_, it)| matches!(it, crate::ui::UiItem::Leaf(n) if n.kind == "Button" && n.text == "Sign In")), "{items:?}");
    }

    #[test]
    fn tailles_des_primitives_swiftui_sont_exactes() {
        assert_eq!(info_of_import("_$s7SwiftUI6CircleVMn"), (0, 1));
        assert_eq!(info_of_import("_$s7SwiftUI7DividerVMn"), (0, 1));
        assert_eq!(info_of_import("_$s7SwiftUI7CapsuleVMn"), (1, 1));
        assert_eq!(info_of_import("_$s7SwiftUI8MaterialVMn"), (1, 1));
        assert_eq!(info_of_import("_$s7SwiftUI14LinearGradientVMn"), (40, 8));
        assert_eq!(info_of_import("_$s7SwiftUI5GlassVMn"), (8, 8));
        assert_eq!(info_of_import("_$s7SwiftUI4PathVN"), (8, 8));
        assert_eq!(info_of_import("_$s7SwiftUI15GraphicsContextV7ShadingVMa"), (8, 8));
        assert_eq!(info_of_import("_$s7SwiftUI15GraphicsContextV6FilterVMa"), (8, 8));
        assert_eq!(info_of_import("_$s7SwiftUI8GradientV4StopVMn"), (16, 8));
        assert_eq!(info_of_import("_$ss5Int64VMn"), (8, 8));
        assert_eq!(info_of_import("_$sSbN"), (1, 1));
        assert_eq!(info_of_import("_$s10Foundation4UUIDVMn"), (16, 1));
        assert_eq!(info_of_import("_$s9CryptoKit12SHA256DigestVMn"), (32, 8));
        assert_eq!(info_of_import("_$s9CryptoKit6SHA256VMn"), (104, 8));
    }

    #[test]
    fn est_never_ne_confond_pas_une_liste_avec_body_never() {
        assert!(est_never("Never"));
        assert!(est_never("_$ss5NeverOMn"));
        assert!(!est_never("7SwiftUI4ListVMn<_$ss5NeverOMn, 7SwiftUI4TextVMn>"));
    }
}

fn est_never(nom: &str) -> bool {
    nom == "Never" || nom.ends_with("NeverOMn")
}

fn nom_modificateur_opaque(dn: &str) -> &str {
    let reste = dn.strip_prefix("_$s7SwiftUI4ViewPAAE").unwrap_or(dn);
    let chiffres: usize = reste.bytes().take_while(|b| b.is_ascii_digit()).count();
    if chiffres > 0 {
        if let Ok(len) = reste[..chiffres].parse::<usize>() {
            let debut = chiffres;
            if debut + len <= reste.len() {
                return &reste[debut..debut + len];
            }
        }
    }
    reste.split("yQr").next().unwrap_or(reste)
}

#[cfg(test)]
mod tests_d_animations {
    use std::collections::HashMap;

    #[test]
    fn le_cgfloat_importe_occupe_huit_octets() {
        assert_eq!(super::taille_de_metadonnee_importee("$s12CoreGraphics7CGFloatVN"), Some((8, 8)));
    }

    #[test]
    fn une_animation_dont_la_vue_a_disparu_est_retiree() {
        let mut etats: HashMap<(&'static str, usize), ()> = [(("opacity", 0), ()), (("opacity", 1), ()), (("offset", 0), ())].into_iter().collect();
        let vues: HashMap<&'static str, usize> = [("opacity", 1)].into_iter().collect();
        super::retirer_disparues(&mut etats, &vues);
        assert_eq!(etats.into_keys().collect::<Vec<_>>(), vec![("opacity", 0)]);
    }
}
