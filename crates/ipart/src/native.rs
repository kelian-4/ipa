use macho::dyldcache::Cache;
use macho::MachO;
use std::collections::HashMap;
use std::path::Path;
use unicorn_engine::unicorn_const::{uc_error, Arch, HookType, MemType, Mode, Prot};
use unicorn_engine::{RegisterARM64 as R, Unicorn};

pub const PAGE: u64 = 0x4000;
pub const STACK_TOP: u64 = 0x7_0000_0000;
pub const STACK_SIZE: u64 = 0x80_0000;
pub const HEAP_BASE: u64 = 0x8_0000_0000;
pub const HEAP_SIZE: u64 = 0x1000_0000;
pub const COMMPAGE: u64 = 0x0000_000f_ffff_c000;
pub const COMMPAGE_RO: u64 = 0x0000_000f_ffff_4000;
pub const TSD_BASE: u64 = 0x6_0000_0000;
pub const PROGVARS: u64 = HEAP_BASE + 0x400;

pub struct NativeHost {
    pub cache: Cache,
    pub heap_next: u64,
    pub faults: Vec<(u64, u64)>,
    pub log: bool,
    pub ring: std::collections::VecDeque<u64>,
    pub mmap_next: u64,
    pub next_port: u64,
    pub ticks: u64,
    pub mig_unknown: Vec<u32>,
    pub unknown: Vec<(i64, u64)>,
    pub hooks: HashMap<u64, usize>,
    pub cur_hook: usize,
    pub dyld_images: Vec<u64>,
    pub handlers: Vec<(String, fn(&mut Nu<'_>) -> Option<u64>)>,
    pub segs: Vec<(u64, u64, usize)>,
    pub tls: HashMap<usize, (u64, u64, u64)>,
    pub tls_blocks: HashMap<usize, u64>,
}

pub type Nu<'a> = Unicorn<'a, NativeHost>;

fn prot_of(p: u32) -> Prot {
    let mut r = Prot::NONE;
    if p & 1 != 0 { r |= Prot::READ; }
    if p & 2 != 0 { r |= Prot::WRITE; }
    if p & 4 != 0 { r |= Prot::EXEC; }
    r
}

pub fn lower_cpa(code: &mut [u8]) {
    for w in code.chunks_exact_mut(4) {
        let v = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
        let imm3 = (v >> 10) & 7;
        let fields = v & 0x001f_03ff;
        let ptr_add_sub = |ext: u32, shifted: u32| if imm3 <= 4 { ext | (v & 0x001f_1fff & !0x6000) } else { shifted | fields | (imm3 << 10) };
        let repl = if v & 0xffe0_e000 == 0xda00_2000 && v & 0x1f00_0000 == 0x1a00_0000 && (v >> 13) & 7 == 1 {
            ptr_add_sub(0xcb20_6000, 0xcb00_0000)
        } else if v & 0xffe0_e000 == 0x9a00_2000 {
            ptr_add_sub(0x8b20_6000, 0x8b00_0000)
        } else if v & 0xffe0_8000 == 0x9b60_0000 || v & 0xffe0_8000 == 0x9b60_8000 {
            v & !0x0060_0000
        } else {
            continue;
        };
        w.copy_from_slice(&repl.to_le_bytes());
    }
}

pub fn page_in(uc: &mut Nu<'_>, addr: u64) -> bool {
    let page = addr & !(PAGE - 1);
    let Some(m) = uc.get_data().cache.mapping_at(page).cloned() else { return false };
    let Ok(mut buf) = uc.get_data().cache.read_page(page, PAGE) else { return false };
    if m.init_prot & 4 != 0 { crate::emu::lower_pauth_lr(&mut buf); lower_cpa(&mut buf); }
    let prot = prot_of(m.init_prot) | Prot::READ | Prot::WRITE;
    let prot = if m.init_prot & 4 != 0 { prot | Prot::EXEC } else { prot };
    if m.init_prot & 4 != 0 {
        let patches: Vec<(u64, usize)> = uc.get_data().hooks.iter().filter(|(a, _)| **a >= page && **a < page + PAGE).map(|(a, i)| (*a, *i)).collect();
        for (a, i) in patches {
            let o = (a - page) as usize;
            buf[o..o + 4].copy_from_slice(&(0xd400_0001u32 | ((0x7000 + i as u32) << 5)).to_le_bytes());
        }
    }
    if uc.mem_map(page, PAGE, prot).is_err() { return false; }
    uc.mem_write(page, &buf).is_ok()
}

pub fn header(cache: &Cache, addr: u64) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut out = Vec::new();
    for i in 0..4 {
        out.extend(cache.read_page(addr + i * PAGE, PAGE)?);
    }
    let skip = (addr & (PAGE - 1)) as usize;
    out.drain(..skip);
    Ok(out)
}

pub fn new(cache: Cache) -> Result<Nu<'static>, Box<dyn std::error::Error>> {
    let host = NativeHost { cache, heap_next: HEAP_BASE, faults: vec![], log: std::env::var("IPART_NATIVE_LOG").is_ok(), ring: Default::default(), mmap_next: crate::kernel::MMAP_BASE, next_port: 0x1303, ticks: 0x1000_0000, mig_unknown: vec![], unknown: vec![], hooks: HashMap::new(), cur_hook: 0, dyld_images: vec![], handlers: vec![], segs: vec![], tls: HashMap::new(), tls_blocks: HashMap::new() };
    let mut uc = Unicorn::new_with_data(Arch::ARM64, Mode::LITTLE_ENDIAN, host)?;
    uc.ctl_set_cpu_model(unicorn_engine::Arm64CpuModel::MAX as i32)?;
    uc.mem_map(STACK_TOP - STACK_SIZE, STACK_SIZE, Prot::READ | Prot::WRITE)?;
    uc.mem_map(HEAP_BASE, HEAP_SIZE, Prot::READ | Prot::WRITE)?;
    uc.mem_map(TSD_BASE - 4 * PAGE, PAGE * 8, Prot::READ | Prot::WRITE)?;
    uc.mem_map(COMMPAGE - 2 * PAGE, 3 * PAGE, Prot::READ | Prot::WRITE)?;
    for off in [0x22u64, 0x2f, 0x35, 0x36] { uc.mem_write(COMMPAGE + off, &[2])?; }
    for off in [0x25u64, 0x37] { uc.mem_write(COMMPAGE_RO + off, &[14])?; }
    uc.reg_write(R::TPIDRRO_EL0, TSD_BASE)?;
    uc.reg_write(R::SP, STACK_TOP - 0x1000)?;
    uc.add_mem_hook(HookType::MEM_UNMAPPED, 0, u64::MAX, |uc, kind, addr, size, _| {
        let ok = page_in(uc, addr);
        if !ok {
            let pc = uc.reg_read(R::PC).unwrap_or(0);
            uc.get_data_mut().faults.push((addr, pc));
            let ring: Vec<u64> = uc.get_data().ring.iter().copied().collect();
            for a in ring { eprintln!("  [bloc] {a:#x} {:?}", uc.get_data().cache.symbolicate(a)); }
            let lr = uc.reg_read(R::LR).unwrap_or(0);
            let (a, b) = (uc.get_data().cache.export_near(pc), uc.get_data().cache.export_near(lr));
            print_stack(uc);
            eprintln!("[faute] {kind:?} {addr:#x} taille={size} pc={pc:#x} {a:?} lr={lr:#x} {b:?} x0={:#x} x8={:#x}", uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X8).unwrap_or(0));
        }
        ok
    })?;
    let _ = (uc_error::OK, MemType::READ);
    Ok(uc)
}

pub fn run(cache_main: &Path, image: &str) -> Result<(), Box<dyn std::error::Error>> {
    let cache = Cache::open(cache_main)?;
    let img = cache.image(image).ok_or("image absente du cache")?.clone();
    let hdr = header(&cache, img.addr)?;
    let m = MachO::parse(&hdr)?;
    println!("{} @ {:#x}", img.path, img.addr);
    for s in &m.segments {
        println!("  segment {:<10} vm={:#x} +{:#x}", s.name, s.vmaddr, s.vmsize);
        for sec in &s.sections {
            println!("    {:<18} {:#x} +{:#x}", sec.sectname, sec.addr, sec.size);
        }
    }
    for d in &m.dylibs { println!("  dép : {d}"); }
    let init = m.segments.iter().flat_map(|g| g.sections.iter()).find(|x| x.sectname == "__init_offsets").map(|x| (x.addr, x.size));
    let mut uc = new(cache)?;
    let Some((ia, isz)) = init else { println!("pas d'__init_offsets"); return Ok(()) };
    let mut offs = Vec::new();
    for i in 0..isz / 4 {
        let mut b = [0u8; 4];
        page_in(&mut uc, ia + i * 4);
        uc.mem_read(ia + i * 4, &mut b)?;
        offs.push(u32::from_le_bytes(b) as u64);
    }
    build_index(&mut uc);
    if std::env::var("IPART_NATIVE_RING").is_ok() {
        uc.add_block_hook(0, u64::MAX, |uc, a, _| {
            let r = &mut uc.get_data_mut().ring;
            if r.len() >= 80 { r.pop_front(); }
            r.push_back(a);
        })?;
    }
    if std::env::var("IPART_NATIVE_COMM").is_ok() {
        uc.add_mem_hook(HookType::MEM_READ, COMMPAGE_RO, COMMPAGE + PAGE - 1, |uc, _k, a, sz, _| { eprintln!("[comm] lecture {a:#x} taille {sz} pc={:#x} {:?}", uc.reg_read(R::PC).unwrap_or(0), uc.get_data().cache.export_near(uc.reg_read(R::PC).unwrap_or(0))); true })?;
    }
    if let Ok(r) = std::env::var("IPART_NATIVE_TRACE") {
        let mut it = r.split(',').map(|x| u64::from_str_radix(x.trim_start_matches("0x"), 16).unwrap_or(0));
        let (lo, hi) = (it.next().unwrap_or(0), it.next().unwrap_or(0));
        uc.add_block_hook(lo, hi, |uc, a, _| {
            let g: Vec<u64> = [R::X0, R::X1, R::X2, R::X3, R::X8, R::X19, R::X20].iter().map(|r| uc.reg_read(*r).unwrap_or(0)).collect();
            eprintln!("[trace] {a:#x} {:x?}", g);
        })?;
    }
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "__tlv_get_addr", tlv_get_addr);
    install_dyld(&mut uc);
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "__dyld_call_with_writable_tpro_memory", call_with_writable_tpro_memory);
    uc.add_intr_hook(|uc, intno| {
        if intno == 2 { crate::kernel::svc(uc); } else if intno == 1 && { let pc = uc.reg_read(R::PC).unwrap_or(0); crate::isa::emulate(uc, pc) } {} else {
            let pc = uc.reg_read(R::PC).unwrap_or(0);
            let mut w = [0u8; 12];
            uc.mem_read(pc.wrapping_sub(4), &mut w).ok();
            let ws: Vec<String> = w.chunks(4).map(|c| format!("{:#010x}", u32::from_le_bytes(c.try_into().unwrap()))).collect();
            let ring: Vec<u64> = uc.get_data().ring.iter().copied().collect();
            for a in ring { eprintln!("  [bloc] {a:#x} {:?}", uc.get_data().cache.symbolicate(a)); }
            print_stack(uc);
            if std::env::var("IPART_NATIVE_DUMPEXC").is_ok() { let mut b = [0u8; 64]; uc.mem_read(pc & !0x1f, &mut b).ok(); eprintln!("[mem] {:#x} {}", pc & !0x1f, b.iter().map(|x| format!("{x:02x}")).collect::<String>()); }
            if std::env::var("IPART_NATIVE_REGS").is_ok() { let regs = [R::X0,R::X1,R::X2,R::X3,R::X4,R::X5,R::X6,R::X7,R::X8,R::X9,R::X19,R::X20,R::X21,R::X22]; eprintln!("[regs] {:x?}", regs.iter().map(|r| uc.reg_read(*r).unwrap_or(0)).collect::<Vec<_>>()); }
            eprintln!("[exc] intno={intno} pc={pc:#x} lr={:#x} insns[-1,0,+1]={ws:?}", uc.reg_read(R::LR).unwrap_or(0));
            uc.emu_stop().ok();
        }
    })?;
    let ret = HEAP_BASE + HEAP_SIZE - 0x1000;
    uc.mem_write(ret, &0xd420_0000u32.to_le_bytes())?;
    let exe = "/Applications/MobileNotes.app/MobileNotes";
    let apple_strs = [
        format!("executable_path={exe}"),
        "stack_guard=0x3a7f19c2d4e5b600".to_string(),
        "malloc_entropy=0x5d3c7a1b9e4f2c08,0x1e8b4a6d2f7c9035".to_string(),
        "ptr_munge=0x6b2f9d4e8a1c7350".to_string(),
        format!("main_stack={:#x},{:#x},{:#x},{:#x}", STACK_TOP, 0x2000u64, STACK_TOP - STACK_SIZE, STACK_SIZE),
        "th_port=0x203".to_string(),
        "kernel_flags=0x0".to_string(),
        "dyld_flags=0x0".to_string(),
    ];
    let (argv, envp, apple, strs) = (HEAP_BASE + 0x100, HEAP_BASE + 0x200, HEAP_BASE + 0x300, HEAP_BASE + 0x1000);
    let mut cursor = strs;
    let mut ptrs = Vec::new();
    for t in std::iter::once(exe.to_string()).chain(apple_strs.iter().cloned()) {
        uc.mem_write(cursor, t.as_bytes())?;
        uc.mem_write(cursor + t.len() as u64, &[0])?;
        ptrs.push(cursor);
        cursor += t.len() as u64 + 1;
    }
    uc.mem_write(argv, &ptrs[0].to_le_bytes())?;
    uc.mem_write(envp, &0u64.to_le_bytes())?;
    for (i, p) in ptrs[1..].iter().enumerate() { uc.mem_write(apple + i as u64 * 8, &p.to_le_bytes())?; }
    if let Ok(w) = std::env::var("IPART_NATIVE_WATCH") {
        let lo = u64::from_str_radix(w.trim_start_matches("0x"), 16).unwrap_or(0);
        uc.add_mem_hook(HookType::MEM_WRITE, lo, lo + 0x3f, |uc, _k, a, sz, val| { eprintln!("[watch] écriture {a:#x} taille {sz} valeur {val:#x} pc={:#x} lr={:#x}", uc.reg_read(R::PC).unwrap_or(0), uc.reg_read(R::LR).unwrap_or(0)); true })?;
    }
    let store = PROGVARS + 0x40;
    uc.mem_write(store, &1u64.to_le_bytes())?;
    uc.mem_write(store + 8, &argv.to_le_bytes())?;
    uc.mem_write(store + 16, &envp.to_le_bytes())?;
    uc.mem_write(store + 24, &ptrs[0].to_le_bytes())?;
    for (i, v) in [img.addr, store, store + 8, store + 16, store + 24].iter().enumerate() { uc.mem_write(PROGVARS + i as u64 * 8, &v.to_le_bytes())?; }
    uc.get_data_mut().heap_next = HEAP_BASE + 0x10000;
    for off in offs {
        let f = img.addr + off;
        println!("initialiseur {f:#x}");
        uc.reg_write(R::X0, 1)?;
        uc.reg_write(R::X1, argv)?;
        uc.reg_write(R::X2, envp)?;
        uc.reg_write(R::X3, apple)?;
        uc.reg_write(R::X4, PROGVARS)?;
        uc.reg_write(R::LR, ret)?;
        let r = uc.emu_start(f, ret, 0, 2_000_000);
        println!("arrêt : {r:?} pc={:#x} lr={:#x} x0={:#x}", uc.reg_read(R::PC)?, uc.reg_read(R::LR)?, uc.reg_read(R::X0)?);
    }
    Ok(())
}

pub fn dump(cache_main: &Path, addr: u64, len: usize) -> Result<(), Box<dyn std::error::Error>> {
    let cache = Cache::open(cache_main)?;
    let mut out = Vec::new();
    let mut a = addr & !(PAGE - 1);
    while out.len() < len + (addr - (addr & !(PAGE - 1))) as usize { out.extend(cache.read_page(a, PAGE)?); a += PAGE; }
    let skip = (addr & (PAGE - 1)) as usize;
    std::io::Write::write_all(&mut std::io::stdout(), &out[skip..skip + len])?;
    Ok(())
}

pub fn interpose(uc: &mut Nu<'_>, image: &str, symbol: &str, f: fn(&mut Nu<'_>) -> Option<u64>) -> bool {
    let Some(addr) = uc.get_data().cache.find_export(image, symbol).or_else(|| uc.get_data().cache.find_symbol(image, symbol)) else { eprintln!("[interpose] symbole absent : {image} {symbol}"); return false };
    if uc.get_data().log {
        eprintln!("[interpose] {symbol} @ {addr:#x}");
        uc.add_code_hook(addr, addr + 4, move |uc, pc, _| { let mut w = [0u8; 4]; uc.mem_read(pc, &mut w).ok(); eprintln!("[entrée] pc={pc:#x} insn={:#x} lr={:#x}", u32::from_le_bytes(w), uc.reg_read(R::LR).unwrap_or(0)); }).ok();
    }
    let h = uc.get_data_mut();
    h.handlers.push((symbol.to_string(), f));
    let idx = h.handlers.len() - 1;
    h.hooks.insert(addr, idx);
    true
}

pub fn build_index(uc: &mut Nu<'_>) {
    let imgs: Vec<(u64, String)> = uc.get_data().cache.images.iter().map(|i| (i.addr, i.path.clone())).collect();
    let mut segs = Vec::new();
    let mut tls = HashMap::new();
    for (n, (addr, _)) in imgs.iter().enumerate() {
        let Ok(hdr) = header(&uc.get_data().cache, *addr) else { continue };
        let Ok(m) = MachO::parse(&hdr) else { continue };
        for g in &m.segments {
            if g.vmsize > 0 && g.name != "__LINKEDIT" { segs.push((g.vmaddr, g.vmaddr + g.vmsize, n)); }
        }
        let secs: Vec<_> = m.segments.iter().flat_map(|g| g.sections.iter()).collect();
        let d = secs.iter().find(|x| x.sectname == "__thread_data").map(|x| (x.addr, x.size)).unwrap_or((0, 0));
        let b = secs.iter().find(|x| x.sectname == "__thread_bss").map(|x| x.size).unwrap_or(0);
        if d.1 + b > 0 { tls.insert(n, (d.0, d.1, b)); }
    }
    segs.sort();
    let h = uc.get_data_mut();
    h.segs = segs;
    h.tls = tls;
}

pub fn image_of(uc: &Nu<'_>, addr: u64) -> Option<usize> {
    let h = uc.get_data();
    let i = h.segs.partition_point(|s| s.0 <= addr);
    let (a, b, n) = *h.segs.get(i.checked_sub(1)?)?;
    (addr >= a && addr < b).then_some(n)
}

pub fn heap_alloc(uc: &mut Nu<'_>, size: u64) -> u64 {
    let h = uc.get_data_mut();
    let p = (h.heap_next + 15) & !15;
    h.heap_next = p + size.max(1);
    p
}

pub fn tlv_get_addr(uc: &mut Nu<'_>) -> Option<u64> {
    let desc = uc.reg_read(R::X0).unwrap_or(0);
    let mut d = [0u8; 24];
    if uc.mem_read(desc, &mut d).is_err() { page_in(uc, desc); uc.mem_read(desc, &mut d).ok(); }
    let offset = u64::from_le_bytes(d[16..24].try_into().unwrap());
    let Some(img) = image_of(uc, desc) else { eprintln!("[tlv] descripteur hors image {desc:#x}"); uc.reg_write(R::X0, 0).ok(); return None };
    let block = if let Some(b) = uc.get_data().tls_blocks.get(&img) { *b } else {
        let (da, dsz, bss) = uc.get_data().tls.get(&img).copied().unwrap_or((0, 0, 0));
        let total = (dsz + bss).max(16) + 64;
        let b = heap_alloc(uc, total);
        if dsz > 0 {
            let mut init = vec![0u8; dsz as usize];
            let mut ok = uc.mem_read(da, &mut init).is_ok();
            if !ok { page_in(uc, da); ok = uc.mem_read(da, &mut init).is_ok(); }
            if ok { uc.mem_write(b, &init).ok(); }
        }
        uc.get_data_mut().tls_blocks.insert(img, b);
        b
    };
    uc.reg_write(R::X0, block + offset).ok();
    None
}

pub fn call_with_writable_tpro_memory(uc: &mut Nu<'_>) -> Option<u64> {
    let (func, ctx) = (uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X1).unwrap_or(0));
    uc.reg_write(R::X0, ctx).ok();
    Some(macho::dyldcache::pac_strip(func))
}

fn ret_const(uc: &mut Nu<'_>, v: u64) -> Option<u64> {
    uc.reg_write(R::X0, v).ok();
    None
}

pub fn dyld_default(uc: &mut Nu<'_>) -> Option<u64> {
    let i = uc.get_data().cur_hook;
    let name = uc.get_data().handlers.get(i).map(|h| h.0.clone()).unwrap_or_default();
    let lr = uc.reg_read(R::LR).unwrap_or(0);
    if uc.get_data().log { eprintln!("[dyld] {name} x0={:#x} x1={:#x} appelé depuis {:?}", uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X1).unwrap_or(0), uc.get_data().cache.export_near(lr)); }
    if name == "__dyld_objc_register_callbacks" {
        let p = uc.reg_read(R::X0).unwrap_or(0);
        let mut b = [0u8; 64];
        uc.mem_read(p, &mut b).ok();
        for (i, c) in b.chunks(8).enumerate() {
            let v = u64::from_le_bytes(c.try_into().unwrap());
            eprintln!("[objc-cb] +{:#x} = {v:#x} {:?}", i * 8, uc.get_data().cache.export_near(v & 0x7f_ffff_ffff));
        }
    }
    ret_const(uc, 0)
}

pub fn dyld_image_count(uc: &mut Nu<'_>) -> Option<u64> {
    let n = uc.get_data().dyld_images.len() as u64;
    ret_const(uc, n)
}

pub fn dyld_get_image_header(uc: &mut Nu<'_>) -> Option<u64> {
    let i = uc.reg_read(R::X0).unwrap_or(0) as usize;
    let a = uc.get_data().dyld_images.get(i).copied().unwrap_or(0);
    ret_const(uc, a)
}

pub fn dyld_get_image_name(uc: &mut Nu<'_>) -> Option<u64> {
    let i = uc.reg_read(R::X0).unwrap_or(0) as usize;
    let Some(a) = uc.get_data().dyld_images.get(i).copied() else { return ret_const(uc, 0) };
    let path = uc.get_data().cache.images.iter().find(|x| x.addr == a).map(|x| x.path.clone()).unwrap_or_default();
    let p = heap_alloc(uc, path.len() as u64 + 1);
    uc.mem_write(p, path.as_bytes()).ok();
    uc.mem_write(p + path.len() as u64, &[0]).ok();
    ret_const(uc, p)
}

pub fn install_dyld(uc: &mut Nu<'_>) {
    let lib = "/usr/lib/system/libdyld.dylib";
    let specific: [(&str, fn(&mut Nu<'_>) -> Option<u64>); 5] = [
        ("__dyld_image_count", dyld_image_count),
        ("__dyld_get_image_header", dyld_get_image_header),
        ("__dyld_get_image_name", dyld_get_image_name),
        ("__dyld_get_image_vmaddr_slide", |uc| ret_const(uc, 0)),
        ("__dyld_get_lib_msg_send_offsets", |uc| {
            let table = heap_alloc(uc, 64);
            uc.reg_write(R::X1, 1).ok();
            ret_const(uc, table)
        }),
    ];
    for (n, f) in specific { interpose(uc, lib, n, f); }
    let Some(img) = uc.get_data().cache.image(lib).cloned() else { return };
    let Ok(exps) = uc.get_data().cache.exports(img.addr) else { return };
    for (n, a) in exps {
        let t = n.trim_start_matches('_');
        if !(t.starts_with("dyld_") || t.starts_with("dyld")) { continue; }
        if uc.get_data().hooks.contains_key(&a) { continue; }
        let h = uc.get_data_mut();
        h.handlers.push((n.clone(), dyld_default));
        let idx = h.handlers.len() - 1;
        h.hooks.insert(a, idx);
    }
}

pub fn print_stack(uc: &mut Nu) {
    let mut fp = uc.reg_read(R::X29).unwrap_or(0);
    for _ in 0..14 {
        let mut fr = [0u8; 16];
        if fp == 0 || uc.mem_read(fp, &mut fr).is_err() { break; }
        let ret = u64::from_le_bytes(fr[8..16].try_into().unwrap());
        eprintln!("  [pile] {ret:#x} {:?}", uc.get_data().cache.export_near(ret));
        fp = u64::from_le_bytes(fr[0..8].try_into().unwrap());
    }
}

#[cfg(test)]
mod tests {
    use super::lower_cpa;

    fn lowered(word: u32) -> u32 {
        let mut b = word.to_le_bytes();
        lower_cpa(&mut b);
        u32::from_le_bytes(b)
    }

    #[test]
    fn addpt_with_a_small_shift_becomes_an_extended_add() {
        assert_eq!(lowered(0x9a02_2063), 0x8b22_6063);
    }

    #[test]
    fn addpt_with_a_shift_above_four_becomes_a_shifted_add() {
        let addpt = 0x9a0c_2000 | (7 << 10) | (15 << 5) | 11;
        assert_eq!(lowered(addpt), 0x8b0c_0000 | (7 << 10) | (15 << 5) | 11);
    }

    #[test]
    fn subpt_with_a_shift_above_four_becomes_a_shifted_sub() {
        let subpt = 0xda0c_2000 | (6 << 10) | (15 << 5) | 11;
        assert_eq!(lowered(subpt), 0xcb0c_0000 | (6 << 10) | (15 << 5) | 11);
    }

    #[test]
    fn unrelated_words_are_left_alone() {
        assert_eq!(lowered(0xaa0c_194a), 0xaa0c_194a);
    }
}
