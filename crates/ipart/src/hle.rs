use crate::emu::Host;
use unicorn_engine::{RegisterARM64 as R, Unicorn};

pub type Uc<'a> = Unicorn<'a, Host>;

pub enum Action {
    Ret(u64),
    Ret2(u64, u64),
    Void,
    Tail(u64),
    Call { target: u64, args: [u64; 4], x8: u64, x20: u64, then: Option<Handler> },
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

pub fn alloc(uc: &mut Uc, size: u64, align: u64) -> u64 {
    let h = uc.get_data_mut();
    let a = align.max(16);
    let p = (h.heap_next + a - 1) & !(a - 1);
    h.heap_next = p + size.max(1);
    h.sizes.insert(p, size);
    p
}

pub fn lookup(name: &str) -> Option<Handler> {
    Some(match name {
        "___chkstk_darwin" => |_| Action::Void,
        "_malloc" => |uc| { let n = x(uc, 0); Action::Ret(alloc(uc, n, 16)) },
        "_calloc" => |uc| { let n = x(uc, 0) * x(uc, 1); Action::Ret(alloc(uc, n, 16)) },
        "_free" => |_| Action::Void,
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
            let p = alloc(uc, size.max(16), mask + 1);
            wr_u64(uc, p, meta);
            wr_u64(uc, p + 8, 1);
            Action::Ret(p)
        },
        "_swift_retain" | "_swift_release" | "_swift_bridgeObjectRetain" | "_swift_bridgeObjectRelease"
        | "_swift_unknownObjectRetain" | "_swift_unknownObjectRelease" | "_swift_beginAccess" | "_swift_endAccess" => |uc| Action::Ret(x(uc, 0)),
        "_swift_once" => |uc| {
            let (pred, f, ctx) = (x(uc, 0), x(uc, 1), x(uc, 2));
            if rd_u64(uc, pred) as u32 == 0xffff_ffff || rd_u64(uc, pred) & 0xffff_ffff == 1 {
                return Action::Void;
            }
            wr_u64(uc, pred, 1);
            Action::Call { target: f, args: [ctx, 0, 0, 0], x8: 0, x20: 0, then: None }
        },
        "_dispatch_once_f" => |uc| {
            let (pred, ctx, f) = (x(uc, 0), x(uc, 1), x(uc, 2));
            if rd_u64(uc, pred) != 0 { return Action::Void; }
            wr_u64(uc, pred, !0u64);
            Action::Call { target: f, args: [ctx, 0, 0, 0], x8: 0, x20: 0, then: None }
        },
        "__vw_copy" => |uc| {
            let (d, s_, meta) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let sz = size_of_meta(uc, meta);
            let mut b = vec![0u8; sz as usize];
            uc.mem_read(s_, &mut b).ok();
            uc.mem_write(d, &b).ok();
            Action::Ret(d)
        },
        "__vw_destroy" => |_| Action::Void,
        "__vw_enumtag" => |_| Action::Ret(0),
        "__vw_inject" => |uc| {
            let (p, tag, meta) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let sz = size_of_meta(uc, meta).min(8) as usize;
            uc.mem_write(p, &tag.to_le_bytes()[..sz]).ok();
            Action::Void
        },
        "_swift_getSingletonMetadata" => |uc| { let d = x(uc, 1); Action::Ret2(meta_for(uc, d), 0) },
        "_swift_getWitnessTable" => |uc| { let (d, t) = (x(uc, 0), x(uc, 1)); Action::Ret(witness_table(uc, d, t)) },
        "_$s7SwiftUI3AppPAAE4mainyyFZ" => app_main,
        "_swift_getTypeByMangledNameInContext" | "_swift_getTypeByMangledNameInContextInMetadataState" => |uc| {
            let (n, l) = (x(uc, 0), x(uc, 1));
            let l = if l > 0x100 { 0x21 } else { l };
            Action::Ret(meta_from_mangled(uc, n, l))
        },
        "_objc_opt_self" | "_objc_retain" | "_objc_autorelease" | "_objc_retainAutoreleasedReturnValue" | "_objc_autoreleaseReturnValue"
        | "_objc_retainAutorelease" | "_objc_retainAutoreleaseReturnValue" | "_objc_unsafeClaimAutoreleasedReturnValue" => |uc| Action::Ret(x(uc, 0)),
        "_objc_release" => |_| Action::Void,
        "_objc_msgSend" => crate::objc::msg_send,
        "_objc_alloc_init" => crate::objc::alloc_init,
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
            wr_u64(uc, p + 0x10, x(uc, 0));
            Action::Ret(p)
        },
        "_$s7Combine9PublishedV18_enclosingInstance7wrapped7storagexqd___s24ReferenceWritableKeyPathCyqd__xGAHyqd__ACyxGGtcRld__CluigZ" => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let meta = x(uc, 3);
            let sz = if meta > 0x2_0000_0000 { size_of_meta(uc, meta) } else { 8 };
            let n = sz.min(256) as usize;
            uc.mem_write(out, &vec![0u8; n]).ok();
            if sz == 8 {
                let e = crate::foundation::empty_array_storage(uc);
                wr_u64(uc, out, e);
            }
            Action::Void
        },
        "_$s7SwiftUI15SafeAreaRegionsV3allACvgZ" => |_| Action::Ret(0xffff_ffff),
        "_$s7SwiftUI4EdgeO3SetV3allAEvgZ" => |_| Action::Ret(0xf),
        "_$s7SwiftUI19_ConditionalContentVA2A4ViewRzAaDR_rlE7storageACyxq_GAC7StorageOyxq__G_tcfC" => |uc| {
            let (src, t, f) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let out = uc.reg_read(R::X8).unwrap();
            let sz = size_of_meta(uc, t).max(size_of_meta(uc, f)) + 1;
            let mut b = vec![0u8; sz.min(512) as usize];
            uc.mem_read(src, &mut b).ok();
            uc.mem_write(out, &b).ok();
            Action::Void
        },
        "_objc_allocWithZone" => crate::objc::alloc_only,
        "_swift_getObjCClassMetadata" => |uc| Action::Ret(x(uc, 0)),
        "_objc_retain_x19" | "_objc_retain_x20" | "_objc_retain_x21" | "_objc_retain_x22" | "_objc_retain_x23" | "_objc_retain_x24" | "_objc_retain_x25" | "_objc_retain_x26" | "_objc_retain_x27" | "_objc_retain_x28" => |_| Action::Void,
        "_$s7SwiftUI5StateV12wrappedValueACyxGx_tcfC" => |uc| {
            let (src, meta) = (x(uc, 0), x(uc, 1));
            let out = uc.reg_read(R::X8).unwrap();
            let sz = size_of_meta(uc, meta).min(256);
            let mut b = vec![0u8; sz as usize];
            uc.mem_read(src, &mut b).ok();
            uc.mem_write(out, &b).ok();
            Action::Void
        },
        "_$s7SwiftUI11StateObjectV12wrappedValuexvg" => |uc| {
            let (f, ctx) = (x(uc, 0), x(uc, 1));
            if !in_app(uc, f) { return Action::Ret(f); }
            if let Some(o) = uc.get_data_mut().state_objects.get(&(f, ctx)).copied() { return Action::Ret(o); }
            uc.get_data_mut().cont_slot = f;
            uc.get_data_mut().cont_ctx = ctx;
            Action::Call { target: f, args: [ctx, 0, 0, 0], x8: 0, x20: ctx, then: Some(|uc| {
                let (f, ctx) = (uc.get_data_mut().cont_slot, uc.get_data_mut().cont_ctx);
                let obj = x(uc, 0);
                uc.get_data_mut().state_objects.insert((f, ctx), obj);
                Action::Ret(obj)
            }) }
        },
        "_$s7SwiftUI17EnvironmentObjectVACyxGycfC" => |uc| { let out = uc.reg_read(R::X8).unwrap(); wr_u64(uc, out, 0); Action::Void },
        "_$s7Combine16ObservableObjectP7SwiftUIE16environmentStores15WritableKeyPathCyAD17EnvironmentValuesVxSgGvgZ" => |_| Action::Ret(0),
        _ => return None,
    })
}

pub fn size_of_meta(uc: &Uc, meta: u64) -> u64 {
    let vwt = rd_u64(uc, meta.wrapping_sub(8));
    rd_u64(uc, vwt + 0x40)
}

fn rel32(uc: &Uc, a: u64) -> u64 {
    let mut b = [0u8; 4];
    uc.mem_read(a, &mut b).ok();
    a.wrapping_add(i32::from_le_bytes(b) as i64 as u64)
}
fn rd_u32(uc: &Uc, a: u64) -> u32 {
    let mut b = [0u8; 4];
    uc.mem_read(a, &mut b).ok();
    u32::from_le_bytes(b)
}
fn align_up(v: u64, a: u64) -> u64 { (v + a - 1) & !(a - 1) }

fn in_app(uc: &mut Uc, a: u64) -> bool {
    let (b, l) = uc.get_data_mut().app_range;
    a >= b && a < b + l
}

fn info_of_import(name: &str) -> (u64, u64) {
    if name.contains("StateObjectVMn") { (17, 8) }
    else if name.contains("ColorScheme") || name.contains("LayoutDirection") { (1, 1) }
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
                let (sz, a) = if rd_u32(uc, rec + 4) == 0 { (8, 8) } else { let t = rel32(uc, rec + 4); info_of_mangled(uc, t) };
                off = align_up(off, a);
                offs.push(off as u32);
                off += sz;
                al = al.max(a);
            }
            ((off, al), offs)
        }
        _ => ((8, 8), vec![]),
    }
}

pub fn make_meta(uc: &mut Uc, desc: u64, size: u64, align: u64, offs: &[u32]) -> u64 {
    let block = alloc(uc, 0x200, 16);
    fill_meta(uc, block, size, align, desc);
    let m = block + 0x80;
    for (i, o) in offs.iter().enumerate() { uc.mem_write(m + 0x10 + i as u64 * 4, &o.to_le_bytes()).ok(); }
    m
}

fn fill_meta(uc: &mut Uc, block: u64, size: u64, align: u64, desc: u64) {
    let m = block + 0x80;
    let h = uc.get_data_mut();
    let (copy, destroy, tag, inject) = (h.stub_by_name["__vw_copy"], h.stub_by_name["__vw_destroy"], h.stub_by_name["__vw_enumtag"], h.stub_by_name["__vw_inject"]);
    for (i, v) in [copy, destroy, copy, copy, copy, copy, tag, tag].iter().enumerate() { wr_u64(uc, block + i as u64 * 8, *v); }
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

pub fn meta_for(uc: &mut Uc, d: u64) -> u64 {
    if let Some(m) = uc.get_data_mut().metas.get(&d) { return *m; }
    let ((size, align), offs) = struct_layout(uc, d);
    if uc.get_data_mut().trace { eprintln!("[meta] desc={d:#x} size={size} align={align} offs={offs:?}"); }
    let m = make_meta(uc, d, size, align, &offs);
    uc.get_data_mut().metas.insert(d, m);
    m
}

fn meta_size_align(uc: &Uc, m: u64) -> (u64, u64) {
    let vwt = rd_u64(uc, m - 8);
    (rd_u64(uc, vwt + 0x40), (rd_u32(uc, vwt + 0x50) & 0xff) as u64 + 1)
}

fn generic_meta(uc: &mut Uc, d: u64, args: Vec<u64>) -> u64 {
    let key = format!("{d:x}{args:x?}");
    if let Some(m) = uc.get_data_mut().gmetas.get(&key) { return *m; }
    let name = uc.get_data_mut().data_names.get(&d).cloned().unwrap_or_default();
    let sa: Vec<(u64, u64)> = args.iter().map(|a| meta_size_align(uc, *a)).collect();
    let (size, align) = if name.contains("ModifiedContentVMn") && sa.len() == 2 {
        let off = align_up(sa[0].0, sa[1].1);
        (off + sa[1].0, sa[0].1.max(sa[1].1))
    } else if name.contains("_EnvironmentKeyWritingModifierVMn") && sa.len() == 1 {
        let off = align_up(8, sa[0].1);
        (off + sa[0].0, 8u64.max(sa[0].1))
    } else if name.contains("_ConditionalContentVMn") && !sa.is_empty() {
        (sa.iter().map(|v| v.0).max().unwrap_or(0) + 1, sa.iter().map(|v| v.1).max().unwrap_or(1))
    } else {
        (64u64.max(sa.iter().map(|v| v.0 + 8).sum()), 8)
    };
    if uc.get_data_mut().trace { eprintln!("[meta] générique {name}<{} args> size={size} align={align}", args.len()); }
    let m = make_meta(uc, d, size, align, &[]);
    uc.get_data_mut().gmetas.insert(key, m);
    uc.get_data_mut().gargs.insert(m, args);
    m
}

fn optional_meta(uc: &mut Uc, inner: u64) -> u64 {
    let key = format!("opt{inner:x}");
    if let Some(m) = uc.get_data_mut().gmetas.get(&key) { return *m; }
    let (s, a) = meta_size_align(uc, inner);
    let m = make_meta(uc, 0, s + 1, a, &[]);
    uc.get_data_mut().gmetas.insert(key, m);
    m
}

fn byte_at(uc: &Uc, a: u64) -> u8 {
    let mut b = [0u8; 1];
    uc.mem_read(a, &mut b).ok();
    b[0]
}

#[derive(Clone, Copy)]
enum Sub {
    Nominal(u64),
    Meta(u64),
}

fn parse_args(uc: &mut Uc, pos: &mut u64, end: u64, subs: &mut Vec<Sub>) -> Vec<u64> {
    let mut args = vec![];
    if byte_at(uc, *pos) == b'y' {
        *pos += 1;
        while *pos < end && byte_at(uc, *pos) != b'G' { args.push(parse_type(uc, pos, end, subs)); }
        *pos += 1;
    }
    args
}

fn instantiate(uc: &mut Uc, d: u64, args: Vec<u64>, subs: &mut Vec<Sub>) -> u64 {
    let m = if args.is_empty() { meta_for(uc, d) } else { generic_meta(uc, d, args) };
    subs.push(Sub::Meta(m));
    m
}

fn parse_type(uc: &mut Uc, pos: &mut u64, end: u64, subs: &mut Vec<Sub>) -> u64 {
    let c = byte_at(uc, *pos);
    let mut m = match c {
        1 | 2 => {
            let tgt = rel32(uc, *pos + 1);
            *pos += 5;
            let d = if c == 2 { rd_u64(uc, tgt) } else { tgt };
            subs.push(Sub::Nominal(d));
            let args = parse_args(uc, pos, end, subs);
            instantiate(uc, d, args, subs)
        }
        b'A' => {
            *pos += 1;
            let mut idx = 0usize;
            loop {
                let ch = byte_at(uc, *pos);
                *pos += 1;
                if ch.is_ascii_lowercase() { idx = idx * 26 + (ch - b'a') as usize; }
                else { idx = idx * 26 + (ch.wrapping_sub(b'A')) as usize; break; }
            }
            match subs.get(idx).copied() {
                Some(Sub::Nominal(d)) => {
                    let args = parse_args(uc, pos, end, subs);
                    instantiate(uc, d, args, subs)
                }
                Some(Sub::Meta(m)) => m,
                None => make_meta(uc, 0, 8, 8, &[]),
            }
        }
        b'S' => {
            let k = byte_at(uc, *pos + 1);
            *pos += 2;
            let (s, a) = match k { b'b' => (1, 1), b'f' => (4, 4), b'S' => (16, 8), _ => (8, 8) };
            make_meta(uc, 0, s, a, &[])
        }
        _ => { *pos += 1; make_meta(uc, 0, 8, 8, &[]) }
    };
    while byte_at(uc, *pos) == b'S' && byte_at(uc, *pos + 1) == b'g' {
        *pos += 2;
        m = optional_meta(uc, m);
    }
    m
}

pub fn meta_from_mangled(uc: &mut Uc, addr: u64, len: u64) -> u64 {
    let mut pos = addr;
    let mut subs: Vec<Sub> = vec![];
    parse_type(uc, &mut pos, addr + len, &mut subs)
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
    uc.get_data_mut().log.push(format!("[app] App.main : meta={meta:#x} wt={wt:#x} taille={stride} init={init:#x}"));
    Action::Call { target: init, args: [meta, 0, 0, 0], x8: self_buf, x20: 0, then: Some(app_after_init) }
}

fn find_witness(uc: &mut Uc, wt: u64, suffix: &str) -> u64 {
    uc.get_data_mut().wtables.get(&wt).and_then(|v| v.iter().find(|(n, _)| n.contains(suffix)).map(|(_, a)| *a)).unwrap_or(0)
}

fn app_after_init(uc: &mut Uc) -> Action {
    let a = uc.get_data_mut().app.clone();
    let body = find_witness(uc, a.wt, "AppP4body4BodyQzvgTq");
    uc.get_data_mut().log.push(format!("[app] init() terminé ; appel du getter body @ {body:#x}"));
    Action::Call { target: body, args: [a.meta, a.wt, 0, 0], x8: a.ret_buf, x20: a.self_buf, then: Some(app_after_body) }
}

fn app_after_body(uc: &mut Uc) -> Action {
    let a = uc.get_data_mut().app.clone();
    uc.get_data_mut().log.push(format!("[app] body de l'App retourné : WindowGroup(content: fn={:#x} ctx={:#x}) ; construction de la vue racine", a.content_fn, a.content_ctx));
    if a.content_fn == 0 { return Action::Void; }
    let sz = size_of_meta(uc, a.content_meta).max(16);
    let root = alloc(uc, sz + 64, 16);
    uc.get_data_mut().app.root_buf = root;
    Action::Call { target: a.content_fn, args: [0, 0, 0, 0], x8: root, x20: a.content_ctx, then: Some(app_after_root) }
}

fn app_after_root(uc: &mut Uc) -> Action {
    let a = uc.get_data_mut().app.clone();
    uc.get_data_mut().log.push(format!("[app] la fermeture de contenu a retourné la vue racine @ {:#x}", a.root_buf));
    let rb = a.root_buf;
    uc.get_data_mut().view_stack.push((a.content_meta, rb, 0));
    eval_next(uc)
}

pub fn type_name(uc: &mut Uc, meta: u64) -> String {
    if meta == 0 { return "?".into(); }
    let d = rd_u64(uc, meta + 8);
    let mut n = if d == 0 { "<primitif>".to_string() }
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

fn eval_next(uc: &mut Uc) -> Action {
    loop {
        let Some((meta, ptr, depth)) = uc.get_data_mut().view_stack.pop() else { return Action::Void };
        if depth > 40 { continue; }
        let desc = rd_u64(uc, meta + 8);
        let pad = "  ".repeat(depth);
        let name = type_name(uc, meta);
        if let Some(args) = uc.get_data_mut().gargs.get(&meta).cloned() {
            let dn = uc.get_data_mut().data_names.get(&desc).cloned().unwrap_or_default();
            if dn.contains("GroupVMn") && args.len() == 1 {
                uc.get_data_mut().view_log.push(format!("{pad}Group"));
                uc.get_data_mut().view_stack.push((args[0], ptr, depth + 1));
                continue;
            }
            if dn.contains("_ConditionalContentVMn") && args.len() == 2 {
                let split = size_of_meta(uc, args[0]).max(size_of_meta(uc, args[1]));
                let mut t = [0u8; 1];
                uc.mem_read(ptr + split, &mut t).ok();
                let (chosen, other) = if t[0] == 0 { (args[0], args[1]) } else { (args[1], args[0]) };
                let on = type_name(uc, other);
                uc.get_data_mut().view_log.push(format!("{pad}_ConditionalContent (branche active : {}, inactive : {on})", if t[0] == 0 { "vrai" } else { "faux" }));
                uc.get_data_mut().view_stack.push((chosen, ptr, depth + 1));
                continue;
            }
            if dn.contains("ModifiedContentVMn") && args.len() == 2 {
                let mn = type_name(uc, args[1]);
                uc.get_data_mut().view_log.push(format!("{pad}ModifiedContent (modificateur : {mn})"));
                uc.get_data_mut().view_stack.push((args[0], ptr, depth + 1));
                continue;
            }
        }
        let Some(conf) = (if in_app(uc, desc) { conformance_of(uc, desc, "ViewMp") } else { None }) else {
            uc.get_data_mut().view_log.push(format!("{pad}{name}  [primitive SwiftUI]"));
            continue;
        };
        let wt = witness_table(uc, conf, meta);
        let body = find_witness(uc, wt, "ViewP4body4BodyQzvgTq");
        let assoc = find_witness(uc, wt, "ViewPTl");
        let body_name = uc.get_data_mut().data_names.get(&body).cloned().unwrap_or_default();
        if body_name.contains("Representable") {
            uc.get_data_mut().view_log.push(format!("{pad}{name}  [UIKit enveloppé : {}]", body_name.trim_start_matches("_$s7SwiftUI")));
            continue;
        }
        if body == 0 || assoc == 0 {
            uc.get_data_mut().view_log.push(format!("{pad}{name}  [conformance View sans body/Body]"));
            continue;
        }
        if uc.get_data_mut().trace { let mut raw = [0u8; 48]; uc.mem_read(assoc, &mut raw).ok(); eprintln!("[assoc] {assoc:#x}: {raw:02x?}"); }
        let body_meta = meta_from_mangled(uc, assoc & !1, 0x100);
        let bn = type_name(uc, body_meta);
        uc.get_data_mut().view_log.push(format!("{pad}{name}  -> body: {bn}"));
        let sz = size_of_meta(uc, body_meta).max(16);
        let out = alloc(uc, sz + 64, 16);
        uc.get_data_mut().view_stack.push((body_meta, out, depth + 1));
        return Action::Call { target: body, args: [meta, wt, 0, 0], x8: out, x20: ptr, then: Some(eval_next) };
    }
}

fn app_after_view_body(uc: &mut Uc) -> Action {
    uc.get_data_mut().log.push("[app] le body de la vue racine a retourné".into());
    Action::Void
}

pub fn accessor(uc: &mut Uc) -> Action {
    let name = uc.get_data_mut().cur_name.clone();
    let key = format!("acc:{name}");
    if let Some(m) = uc.get_data_mut().gmetas.get(&key) { return Action::Ret2(*m, 0); }
    let (s, a) = info_of_import(&name);
    let m = make_meta(uc, 0, s, a, &[]);
    uc.get_data_mut().gmetas.insert(key, m);
    Action::Ret2(m, 0)
}

pub fn prebuild_stdlib_metadata(uc: &mut Uc) {
    let list: Vec<(u64, String)> = uc.get_data_mut().data_names.iter().map(|(a, n)| (*a, n.clone())).collect();
    for (addr, name) in list {
        let n = name.strip_prefix('_').unwrap_or(&name);
        let (size, align) = match n {
            "$sSbN" => (1, 1), "$sSiN" | "$sSuN" | "$sSdN" => (8, 8), "$sSfN" => (4, 4), "$sSSN" => (16, 8),
            _ => continue,
        };
        fill_meta(uc, addr, size, align, 0);
    }
}
