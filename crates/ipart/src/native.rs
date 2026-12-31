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
pub const STUB_PAGE: u64 = 0x6_8000_0000;
pub const COMMPAGE_RO: u64 = 0x0000_000f_ffff_4000;
pub const TSD_BASE: u64 = 0x6_0000_0000;
const TSD_MACH_THREAD_SELF: u64 = 3;
pub const PROGVARS: u64 = HEAP_BASE + 0x400;

pub struct NativeHost {
    pub cache: Cache,
    pub heap_next: u64,
    pub faults: Vec<(u64, u64)>,
    pub log: bool,
    pub ring: std::collections::VecDeque<u64>,
    pub mmap_next: u64,
    pub next_port: u64,
    pub ports: crate::ports::Ports,
    pub semaphores: HashMap<u32, u32>,
    pub au_repos: bool,
    pub entrees_memoire: HashMap<u32, (u64, u64)>,
    pub zones_libres: Vec<(u64, u64)>,
    pub boucles: crate::boucles::Boucles,
    pub poignee_processus: u64,
    pub identite_processus: u64,
    pub ecran: crate::ecran::Ecran,
    pub horloge: crate::vues::horloge::Horloge,
    pub appareil: crate::appareil::Appareil,
    pub ticks: u64,
    pub mig_unknown: Vec<u32>,
    pub unknown: Vec<(i64, u64)>,
    pub hooks: HashMap<u64, usize>,
    pub cur_hook: usize,
    pub dyld_images: Vec<u64>,
    pub infos_dyld: Option<u64>,
    pub chargements: Vec<Chargement>,
    pub reponses_xpc: Vec<ReponseXpc>,
    pub objc_mapped: u64,
    pub args_init: [u64; 5],
    pub exe: Option<Exe>,
    pub app_mode: bool,
    pub initialized: Vec<u64>,
    pub objc_init: u64,
    pub objc_infos: HashMap<u64, u64>,
    pub cb_queue: Vec<(u64, [u64; 4])>,
    pub cb_ret: u64,
    pub prog_header: u64,
    pub selectors: Option<macho::objcopt::SelectorTable>,
    pub svc_count: u64,
    pub variant_slots: std::collections::BTreeMap<u64, u64>,
    pub mapped_chunks: std::collections::HashSet<u64>,
    pub vfs: crate::vfs::Vfs,
    pub exe_guest: String,
    pub demandes: Vec<u64>,
    pub fils: Vec<Fil>,
    pub prochain_fil: u64,
    pub courant: usize,
    pub reprise_stub: u64,
    pub travailleur: u64,
    pub demarrage_fil: u64,
    pub plages_images: Vec<(u64, u64, usize)>,
    pub imp_next: u64,
    pub exception_en_attente: u64,
    pub imp_retour: u64,
    pub imp_pile: Vec<u64>,
    pub class_tables: [Option<macho::objcopt::SelectorTable>; 2],
    pub backing: Vec<(u64, u64, Box<[u8]>)>,
    pub cb_stub: u64,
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

pub fn map_backed(uc: &mut Nu<'_>, addr: u64, size: u64, prot: Prot) -> Result<(), uc_error> {
    let mut buf = vec![0u8; size as usize].into_boxed_slice();
    unsafe { uc.mem_map_ptr(addr, size, prot, buf.as_mut_ptr().cast())? };
    uc.get_data_mut().backing.push((addr, size, buf));
    if uc.get_data().log { let n = uc.mem_regions().map(|r| r.len()).unwrap_or(0); if n % 250 == 0 { eprintln!("[mem] map_backed zones={n} taille={size:#x} à {addr:#x}"); } }
    Ok(())
}

pub fn partager_les_pages(uc: &mut Nu<'_>, source: u64, cible: u64, taille: u64) -> bool {
    let taille = taille.next_multiple_of(PAGE);
    let hote = uc.get_data().backing.iter().rev().find(|(debut, longueur, _)| source >= *debut && source + taille <= debut + longueur).map(|(debut, _, bloc)| unsafe { (bloc.as_ptr() as *mut u8).add((source - debut) as usize) });
    let Some(hote) = hote else { return false };
    uc.mem_unmap(cible, taille).is_ok() && unsafe { uc.mem_map_ptr(cible, taille, Prot::ALL, hote.cast()).is_ok() }
}

fn alias_tagged(uc: &mut Nu<'_>, addr: u64) -> bool {
    let low = addr & 0x00ff_ffff_ffff_ffff;
    if low == addr || addr & (1 << 55) != 0 { return false; }
    let page = low & !(PAGE - 1);
    let find = |uc: &Nu<'_>| uc.get_data().backing.iter().rev().find(|(s, n, _)| page >= *s && page + PAGE <= s + n).map(|(s, n, b)| (*s, *n, b.as_ptr() as *mut u8));
    let blk = find(uc).or_else(|| if page_in(uc, low) { find(uc) } else { None });
    let Some((start, len, host)) = blk else { return false };
    let tag = addr & !0x00ff_ffff_ffff_ffff;
    let win = (low & !(CHUNK - 1)).max(start);
    let end = ((low & !(CHUNK - 1)) + CHUNK).min(start + len);
    if win < end && unsafe { uc.mem_map_ptr(tag | win, end - win, Prot::ALL, host.add((win - start) as usize).cast()).is_ok() } { return true; }
    let alias = addr & !(PAGE - 1);
    unsafe { uc.mem_map_ptr(alias, PAGE, Prot::ALL, host.add((page - start) as usize).cast()).is_ok() }
}

fn load_variant_slots(cache: &Cache) -> std::collections::BTreeMap<u64, u64> {
    let mut out = std::collections::BTreeMap::new();
    let Ok(h) = cache.read_range(cache.base() + 0x208, 16) else { return out };
    let (addr, size) = (u64::from_le_bytes(h[..8].try_into().unwrap()), u64::from_le_bytes(h[8..16].try_into().unwrap()));
    let Ok(t) = cache.read_range(addr, size as usize) else { return out };
    let u32_at = |b: &[u8], o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let u64_at = |b: &[u8], o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    let count = u32_at(&t, 4) as usize;
    for i in 0..count {
        let o = 8 + 32 * i;
        if o + 32 > t.len() { break; }
        let (slot, desc, image, flags) = (u64_at(&t, o), u64_at(&t, o + 8), u64_at(&t, o + 16), u64_at(&t, o + 24));
        let Ok(d) = cache.read_range(desc, 0x200) else { continue };
        let n = u32_at(&d, 0) as usize;
        let k = (flags & 0xff) as usize;
        if k >= n { continue; }
        let mut p = u32_at(&d, 4 + 4 * k) as usize + 4;
        let mut last = 0u32;
        while p + 8 <= d.len() && u32_at(&d, p) != 0 {
            last = u32_at(&d, p + 4);
            p += 8;
        }
        if last != 0 { out.insert(slot, image + last as u64); }
    }
    out
}

const CHUNK: u64 = 1 << 22;

pub fn page_in(uc: &mut Nu<'_>, addr: u64) -> bool {
    let first = addr & !(PAGE - 1);
    let Some(m) = uc.get_data().cache.mapping_at(first).cloned() else { return false };
    let id = addr / CHUNK;
    let lo = (id * CHUNK).max(m.addr & !(PAGE - 1));
    let hi = ((id + 1) * CHUNK).min((m.addr + m.size + PAGE - 1) & !(PAGE - 1));
    if lo >= hi || uc.get_data().mapped_chunks.contains(&lo) { return false; }
    let mut buf = uc.get_data().cache.read_chunk(lo, hi, PAGE).unwrap_or_else(|_| vec![0u8; (hi - lo) as usize]);
    let exec = m.init_prot & 4 != 0;
    if exec {
        let donnees: Vec<(usize, Vec<u8>)> = uc.get_data().cache.donnees_executables(lo, hi).into_iter().map(|(a, b)| ((a - lo) as usize, buf[(a - lo) as usize..(b - lo) as usize].to_vec())).collect();
        crate::emu::lower_pauth_lr(&mut buf);
        lower_cpa(&mut buf);
        for (o, octets) in donnees { buf[o..o + octets.len()].copy_from_slice(&octets); }
    }
    let prot = prot_of(m.init_prot) | Prot::READ | Prot::WRITE;
    let prot = if exec { prot | Prot::EXEC } else { prot };
    let slots: Vec<(u64, u64)> = uc.get_data().variant_slots.range(lo..hi).map(|(a, v)| (*a, *v)).collect();
    for (a, v) in slots { let o = (a - lo) as usize; buf[o..o + 8].copy_from_slice(&v.to_le_bytes()); }
    if exec {
        let patches: Vec<(u64, usize)> = uc.get_data().hooks.iter().filter(|(a, _)| **a >= lo && **a < hi).map(|(a, i)| (*a, *i)).collect();
        for (a, i) in patches {
            let o = (a - lo) as usize;
            buf[o..o + 4].copy_from_slice(&(0xd400_0001u32 | ((0x7000 + i as u32) << 5)).to_le_bytes());
        }
    }
    if map_backed(uc, lo, hi - lo, prot).is_err() { return false; }
    uc.get_data_mut().mapped_chunks.insert(lo);
    if uc.get_data().log && uc.get_data().backing.len() % 200 == 0 { eprintln!("[mem] régions={} blocs={} octets={}", uc.get_data().backing.len(), uc.get_data().mapped_chunks.len(), uc.get_data().backing.iter().map(|b| b.1).sum::<u64>() >> 20); }
    uc.mem_write(lo, &buf).is_ok()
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
    let variant_slots = load_variant_slots(&cache);
    let host = NativeHost { reponses_xpc: vec![], chargements: vec![], objc_mapped: 0, args_init: [0; 5], infos_dyld: None, entrees_memoire: Default::default(), cache, heap_next: HEAP_BASE, faults: vec![], log: std::env::var("IPART_NATIVE_LOG").is_ok(), ring: Default::default(), mmap_next: crate::kernel::MMAP_BASE, next_port: 0x1303, ports: Default::default(), semaphores: Default::default(), au_repos: false, zones_libres: vec![], boucles: Default::default(), poignee_processus: 0, identite_processus: 0, ecran: Default::default(), horloge: Default::default(), appareil: Default::default(), ticks: 0x1000_0000, mig_unknown: vec![], unknown: vec![], hooks: HashMap::new(), cur_hook: 0, dyld_images: vec![], exe: None, app_mode: false, initialized: vec![], objc_init: 0, objc_infos: HashMap::new(), cb_queue: vec![], cb_ret: 0, prog_header: 0, selectors: None, class_tables: [None, None], mapped_chunks: Default::default(), vfs: crate::vfs::Vfs::new(None), exe_guest: String::new(), demandes: vec![], fils: vec![], prochain_fil: 1, courant: 0, reprise_stub: 0, travailleur: 0, demarrage_fil: 0, plages_images: vec![], imp_next: 0, exception_en_attente: 0, imp_retour: 0, imp_pile: vec![], variant_slots, svc_count: 0, backing: vec![], cb_stub: 0, handlers: vec![], segs: vec![], tls: HashMap::new(), tls_blocks: HashMap::new() };
    let mut uc = Unicorn::new_with_data(Arch::ARM64, Mode::LITTLE_ENDIAN, host)?;
    uc.ctl_set_cpu_model(unicorn_engine::Arm64CpuModel::MAX as i32)?;
    map_backed(&mut uc, STACK_TOP - STACK_SIZE, STACK_SIZE, Prot::READ | Prot::WRITE)?;
    map_backed(&mut uc, HEAP_BASE, HEAP_SIZE, Prot::READ | Prot::WRITE)?;
    map_backed(&mut uc, TSD_BASE - 4 * PAGE, PAGE * 8, Prot::READ | Prot::WRITE)?;
    map_backed(&mut uc, COMMPAGE - 2 * PAGE, 3 * PAGE, Prot::READ | Prot::WRITE)?;
    for off in [0x22u64, 0x2f, 0x34, 0x35, 0x36] { uc.mem_write(COMMPAGE + off, &[2])?; }
    for off in [0x25u64, 0x37] { uc.mem_write(COMMPAGE_RO + off, &[14])?; }
    uc.reg_write(R::TPIDRRO_EL0, TSD_BASE)?;
    uc.reg_write(R::SP, STACK_TOP - 0x1000)?;
    uc.add_mem_hook(HookType::MEM_UNMAPPED, 0, u64::MAX, |uc, kind, addr, size, _| {
        let ok = page_in(uc, addr) || alias_tagged(uc, addr);
        if uc.get_data().log { let n = uc.mem_regions().map(|r| r.len()).unwrap_or(0); if n >= 1000 && n % 50 == 0 { eprintln!("[mem] zones unicorn={n} adresse={addr:#x}"); } }
        if !ok {
            let pc = uc.reg_read(R::PC).unwrap_or(0);
            uc.get_data_mut().faults.push((addr, pc));
            let ring: Vec<u64> = uc.get_data().ring.iter().copied().collect();
            for a in ring { eprintln!("  [bloc] {a:#x} {:?}", uc.get_data().cache.symbolicate(a)); }
            let lr = uc.reg_read(R::LR).unwrap_or(0);
            let (a, b) = (uc.get_data().cache.export_near(pc), uc.get_data().cache.export_near(lr));
            print_stack(uc);
            if std::env::var_os("IPART_NATIVE_REGS").is_some() {
                let base = [R::X0, R::X1, R::X2, R::X3, R::X4, R::X5, R::X6, R::X7, R::X8, R::X9, R::X10, R::X11, R::X12, R::X19, R::X20, R::X21, R::X22, R::SP];
                for (i, r) in base.iter().enumerate() {
                    let v = uc.reg_read(*r).unwrap_or(0);
                    let mut o = [0u8; 48];
                    let dump = if uc.mem_read(v, &mut o).is_ok() { o.iter().map(|b| if (32..127).contains(b) { (*b as char).to_string() } else { format!("\\{b:02x}") }).collect::<String>() } else { String::new() };
                    eprintln!("[reg {i}] {v:#x} {:?} {dump}", uc.get_data().cache.symbolicate(v));
                }
            }
            eprintln!("[faute] {kind:?} {addr:#x} taille={size} pc={pc:#x} {a:?} lr={lr:#x} {b:?} x0={:#x} x8={:#x}", uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X8).unwrap_or(0));
        }
        ok
    })?;
    let _ = (uc_error::OK, MemType::READ);
    Ok(uc)
}

#[derive(Clone)]
pub struct Exe {
    pub mh: u64,
    pub path: String,
    pub sections: Vec<(String, u64, u64)>,
    pub inits: Vec<u64>,
    pub main: u64,
}

struct LibExports {
    syms: HashMap<String, u64>,
    reexp: HashMap<String, (u64, String)>,
    deps: Vec<String>,
}

#[derive(Default)]
struct Resolver {
    libs: HashMap<String, std::rc::Rc<LibExports>>,
}

impl Resolver {
    fn lib(&mut self, cache: &Cache, path: &str) -> Option<std::rc::Rc<LibExports>> {
        if let Some(l) = self.libs.get(path) { return Some(l.clone()); }
        let img = cache.image(path)?;
        let (syms, re) = cache.exports_ex(img.addr).ok()?;
        let hdr = header(cache, img.addr).ok()?;
        let deps = MachO::parse(&hdr).ok()?.dylibs;
        let l = std::rc::Rc::new(LibExports { syms: syms.into_iter().collect(), reexp: re.into_iter().map(|(n, o, i)| (n, (o, i))).collect(), deps });
        self.libs.insert(path.to_string(), l.clone());
        Some(l)
    }

    fn resolve(&mut self, cache: &Cache, lib: &str, name: &str, depth: u8) -> Option<u64> {
        if depth > 6 { return None; }
        let l = self.lib(cache, lib)?;
        if let Some(a) = l.syms.get(name) { return Some(*a); }
        if let Some((ord, imported)) = l.reexp.get(name) {
            let target = l.deps.get((*ord as usize).wrapping_sub(1))?.clone();
            let n = if imported.is_empty() { name } else { imported.as_str() };
            if let Some(a) = self.resolve(cache, &target, n, depth + 1) { return Some(a); }
        }
        for d in l.deps.clone() {
            if let Some(a) = self.resolve(cache, &d, name, depth + 1) { return Some(a); }
        }
        None
    }
}

pub fn adresse_ret(uc: &mut Nu<'_>) -> u64 {
    let a = STUB_PAGE + 0x7f0;
    if map_backed(uc, STUB_PAGE, PAGE, Prot::ALL).is_err() {
        uc.mem_protect(STUB_PAGE, PAGE, Prot::ALL).ok();
    }
    uc.mem_write(a, &0xd65f_03c0u32.to_le_bytes()).ok();
    a
}

fn load_exe(uc: &mut Nu<'static>, m: &MachO, data: &[u8], path: &str) -> Result<Exe, Box<dyn std::error::Error>> {
    let slice = macho::arm64_slice(data)?;
    let base = m.text_base();
    for g in &m.segments {
        if g.name == "__PAGEZERO" || g.vmsize == 0 { continue; }
        let size = (g.vmsize + PAGE - 1) & !(PAGE - 1);
        map_backed(uc, g.vmaddr, size, Prot::ALL)?;
        let mut bytes = m.segment_bytes(g)?.to_vec();
        for sec in &g.sections {
            if matches!(sec.sectname.as_str(), "__text" | "__stubs" | "__stub_helper" | "__auth_stubs") {
                let (o, n) = ((sec.addr - g.vmaddr) as usize, sec.size as usize);
                if o + n <= bytes.len() {
                    let mut part = bytes[o..o + n].to_vec();
                    crate::emu::lower_pauth_lr(&mut part);
                    lower_cpa(&mut part);
                    bytes[o..o + n].copy_from_slice(&part);
                }
            }
        }
        uc.mem_write(g.vmaddr, &bytes)?;
    }
    let _ = slice;
    let mut resolver = Resolver::default();
    let mut missing: Vec<String> = Vec::new();
    let mut bound = 0usize;
    if let Some(cf) = m.chained_fixups()? {
        let cache_ptr: *const Cache = &uc.get_data().cache;
        let cache: &Cache = unsafe { &*cache_ptr };
        let mut addrs: Vec<Option<u64>> = Vec::with_capacity(cf.imports.len());
        for imp in &cf.imports {
            let lib = match imp.lib_ordinal {
                o if o >= 1 => m.dylibs.get(o as usize - 1).cloned(),
                _ => None,
            };
            let a = match &lib {
                Some(l) => resolver.resolve(cache, l, &imp.name, 0),
                None => m.dylibs.iter().find_map(|l| resolver.resolve(cache, l, &imp.name, 0)),
            };
            let a = if a.is_none() && imp.name == "___chkstk_darwin" { Some(adresse_ret(uc)) } else { a };
            if a.is_none() && !imp.weak { missing.push(format!("{} ({})", imp.name, lib.as_deref().unwrap_or("?"))); }
            addrs.push(a);
        }
        for (at, f) in &cf.fixups {
            let v = match f {
                macho::Fixup::Rebase { target, high8, is_offset } => {
                    let t = if *is_offset { base + target } else { *target };
                    t | ((*high8 as u64) << 56)
                }
                macho::Fixup::Bind { import, addend } => {
                    bound += 1;
                    let a = addrs.get(*import as usize).copied().flatten().unwrap_or(0);
                    a.wrapping_add(*addend as u64).wrapping_add(cf.imports[*import as usize].addend as u64)
                }
            };
            uc.mem_write(*at, &v.to_le_bytes())?;
        }
    }
    println!("exécutable {path} @ {base:#x}: {} dépendances, {bound} liaisons, {} symboles introuvables", m.dylibs.len(), missing.len());
    for x in missing.iter().take(40) { println!("  introuvable : {x}"); }
    let secs: Vec<(String, u64, u64)> = m.segments.iter().flat_map(|g| g.sections.iter()).map(|x| (x.sectname.clone(), x.addr, x.size)).collect();
    let mut inits = Vec::new();
    for (n, a, sz) in &secs {
        if n == "__init_offsets" {
            for i in 0..sz / 4 { let mut b = [0u8; 4]; uc.mem_read(a + i * 4, &mut b)?; inits.push(base + u32::from_le_bytes(b) as u64); }
        } else if n == "__mod_init_func" {
            for i in 0..sz / 8 { let mut b = [0u8; 8]; uc.mem_read(a + i * 8, &mut b)?; inits.push(u64::from_le_bytes(b) & 0x7f_ffff_ffff); }
        }
    }
    let main = m.entry_vmaddr().ok_or("pas de point d'entrée")?;
    Ok(Exe { mh: base, path: path.to_string(), sections: secs, inits, main })
}

fn image_inits(uc: &mut Nu<'_>, addr: u64) -> Vec<u64> {
    let Ok(hdr) = header(&uc.get_data().cache, addr) else { return vec![] };
    let Ok(m) = MachO::parse(&hdr) else { return vec![] };
    let mut out = Vec::new();
    for sec in m.segments.iter().flat_map(|g| g.sections.iter()) {
        if sec.sectname == "__init_offsets" {
            for i in 0..sec.size / 4 {
                let mut b = [0u8; 4];
                page_in(uc, sec.addr + i * 4);
                if uc.mem_read(sec.addr + i * 4, &mut b).is_ok() { out.push(addr + u32::from_le_bytes(b) as u64); }
            }
        } else if sec.sectname == "__mod_init_func" {
            for i in 0..sec.size / 8 {
                let mut b = [0u8; 8];
                page_in(uc, sec.addr + i * 8);
                if uc.mem_read(sec.addr + i * 8, &mut b).is_ok() { out.push(u64::from_le_bytes(b) & 0x7f_ffff_ffff); }
            }
        }
    }
    out
}

fn unique_selrefs(uc: &mut Nu<'static>, exe: &Exe, ret: u64, budget: usize) {
    let Some((_, addr, size)) = exe.sections.iter().find(|(n, _, _)| n == "__objc_selrefs").cloned() else { return };
    let reg = uc.get_data().cache.find_export("/usr/lib/libobjc.A.dylib", "_sel_registerName").unwrap_or(0);
    if reg == 0 { return; }
    let mut changed = 0u32;
    for i in 0..size / 8 {
        let slot = addr + i * 8;
        let cur = rd64(uc, slot);
        if cur == 0 { continue; }
        uc.reg_write(R::X0, cur).ok();
        uc.reg_write(R::LR, ret).ok();
        if uc.emu_start(reg, ret, 0, budget).is_err() { continue; }
        let sel = uc.reg_read(R::X0).unwrap_or(0);
        if sel != 0 && sel != cur { uc.mem_write(slot, &sel.to_le_bytes()).ok(); changed += 1; }
    }
    println!("sélecteurs de l'exécutable unifiés : {changed} sur {}", size / 8);
}

fn call_objc_init(uc: &mut Nu<'static>, f: u64, info: u64, ret: u64, label: &str) -> Result<bool, Box<dyn std::error::Error>> {
    println!("objc init {label}");
    uc.reg_write(R::X0, info)?;
    uc.reg_write(R::LR, ret)?;
    let r = uc.emu_start(f, ret, 0, 400_000_000);
    let ok = uc.reg_read(R::PC)? == ret;
    if !ok { println!("arrêt : {r:?} pc={:#x}", uc.reg_read(R::PC)?); print_stack(uc); }
    Ok(ok)
}

pub fn run(cache_main: &Path, image: &str, app: Option<&Path>) -> Result<(), Box<dyn std::error::Error>> {
    let app_bytes = match app { Some(p) => Some(std::fs::read(p)?), None => None };
    let app_macho = match &app_bytes { Some(b) => Some(MachO::parse(macho::arm64_slice(b)?)?), None => None };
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
    uc.get_data_mut().vfs = crate::vfs::Vfs::new(app);
    let chemins: Vec<String> = uc.get_data().cache.images.iter().map(|i| i.path.clone()).collect();
    uc.get_data_mut().vfs.declarer_virtuels(chemins);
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
    if let Ok(r) = std::env::var("IPART_NATIVE_BP") {
        for t in r.split(',') {
            let a = u64::from_str_radix(t.trim_start_matches("0x"), 16).unwrap_or(0);
            uc.add_block_hook(a, a + 1, |uc, a, _| {
                let g: Vec<u64> = [R::X0, R::X1, R::X2, R::LR, R::X8, R::X9, R::X10, R::X11].iter().map(|r| uc.reg_read(*r).unwrap_or(0)).collect();
                let mut t = [0u8; 40];
                let txt = if uc.mem_read(g[0], &mut t).is_ok() { let e = t.iter().position(|&c| c == 0).unwrap_or(40); if e > 1 && t[..e].iter().all(|c| (32..127).contains(c)) { String::from_utf8_lossy(&t[..e]).to_string() } else { String::new() } } else { String::new() };
                let mut t2 = [0u8; 48];
                let txt2 = if uc.mem_read(g[2], &mut t2).is_ok() { let e = t2.iter().position(|&c| c == 0).unwrap_or(48); if e > 1 && t2[..e].iter().all(|c| (32..127).contains(c)) { String::from_utf8_lossy(&t2[..e]).to_string() } else { String::new() } } else { String::new() };
                eprintln!("[bp] {a:#x} x0={:#x} x1={:#x} x2={:#x} lr={:#x} x8={:#x} x9={:#x} x10={:#x} x11={:#x} {:?} {txt:?} sel2={txt2:?} d0={} d8={}", g[0], g[1], g[2], g[3], g[4], g[5], g[6], g[7], sym_of(&uc.get_data().cache, g[3]), f64::from_bits(uc.reg_read(R::D0).unwrap_or(0)), f64::from_bits(uc.reg_read(R::D8).unwrap_or(0)));
                if std::env::var_os("IPART_NATIVE_BP_PILE").is_some() { print_stack(uc); }
            })?;
        }
    }
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "__tlv_get_addr", tlv_get_addr);
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "__tlv_bootstrap", tlv_get_addr);
    let mut loaded = closure(&uc, image);
    let mut extras: Vec<String> = app_macho.iter().flat_map(|m| m.dylibs.clone()).collect();
    extras.push("/usr/lib/libobjc.A.dylib".to_string());
    for root in extras {
        for extra in closure(&uc, &root) {
            if !loaded.contains(&extra) { loaded.push(extra); }
        }
    }
    uc.get_data_mut().app_mode = app.is_some();
    uc.get_data_mut().dyld_images = loaded;
    install_dyld(&mut uc);
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "__dyld_call_with_writable_tpro_memory", call_with_writable_tpro_memory);
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "_dladdr", dladdr);
    interpose(&mut uc, "/usr/lib/system/libsystem_trace.dylib", "__os_trace_get_logd_port", |uc| ret_const(uc, 0));
    for name in ["_notify_check", "_notify_post", "_notify_set_state", "_notify_get_state", "_notify_register_check", "_notify_register_dispatch", "_notify_register_mach_port", "_notify_monitor_file", "_notify_register_plain", "_notify_register_signal", "_notify_register_file_descriptor", "_notify_peek", "_notify_simple_post"] {
        interpose(&mut uc, "/usr/lib/system/libsystem_notify.dylib", name, |uc| ret_const(uc, 1_000_000));
    }
    installer_planificateur(&mut uc);
    interpose(&mut uc, "/usr/lib/system/libsystem_containermanager.dylib", "__container_init", |uc| ret_const(uc, 0));
    interpose(&mut uc, "/usr/lib/system/libsystem_sandbox.dylib", "_sandbox_container_path_for_pid", conteneur_du_processus);
    interpose(&mut uc, "/usr/lib/system/libsystem_containermanager.dylib", "_container_create_or_lookup_app_group_path_by_app_group_identifier", |uc| chemin_conteneur(uc, "/private/var/mobile/Containers/Shared/AppGroup"));
    interpose(&mut uc, "/usr/lib/system/libsystem_containermanager.dylib", "_container_system_group_path_for_identifier", |uc| chemin_conteneur(uc, "/private/var/containers/Shared/SystemGroup"));
    interpose(&mut uc, "/usr/lib/system/libxpc.dylib", "_xpc_user_sessions_enabled", |uc| ret_const(uc, 0));
    interpose(&mut uc, "/System/Library/Frameworks/SystemConfiguration.framework/SystemConfiguration", "_SCNetworkReachabilityGetFlags", |uc| ret_const(uc, 0));
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "_NSVersionOfLinkTimeLibrary", version_edition_liens);
    interpose(&mut uc, UIKIT_SERVICES, "-[UISApplicationSupportClient applicationInitializationContextWithParameters:]", contexte_initialisation);
    interpose(&mut uc, "/usr/lib/libobjc.A.dylib", "_class_getImageName", dyld_chemin_image);
    interpose(&mut uc, "/System/Library/PrivateFrameworks/RunningBoardServices.framework/RunningBoardServices", "-[RBSConnection handle]", |uc| ret_const(uc, 0));
    crate::ecran::installer(&mut uc);
    crate::appareil::installer(&mut uc);
    interpose(&mut uc, "/System/Library/PrivateFrameworks/RunningBoardServices.framework/RunningBoardServices", "+[RBSProcessHandle currentProcess]", |uc| {
        let v = uc.get_data().poignee_processus;
        ret_const(uc, v)
    });
    interpose(&mut uc, "/System/Library/PrivateFrameworks/RunningBoardServices.framework/RunningBoardServices", "-[RBSProcessHandle identity]", |uc| {
        let v = uc.get_data().identite_processus;
        ret_const(uc, v)
    });
    interpose(&mut uc, "/System/Library/PrivateFrameworks/RunningBoardServices.framework/RunningBoardServices", "-[RBSAssertion acquireWithError:]", |uc| {
        let erreur = uc.reg_read(R::X2).unwrap_or(0);
        if erreur != 0 {
            uc.mem_write(erreur, &0u64.to_le_bytes()).ok();
        }
        ret_const(uc, 0)
    });
    interpose(&mut uc, "/usr/lib/libobjc.A.dylib", "_imp_implementationWithBlock", imp_depuis_bloc);
    if std::env::var("IPART_NATIVE_EXC").is_ok() {
        interpose(&mut uc, "/usr/lib/libobjc.A.dylib", "_objc_exception_throw", |uc| {
            let e = uc.reg_read(R::X0).unwrap_or(0);
            uc.get_data_mut().exception_en_attente = e;
            print_stack(uc);
            Some(HEAP_BASE + HEAP_SIZE - 0x1000)
        });
    }
    interpose(&mut uc, "/usr/lib/libobjc.A.dylib", "_imp_getBlock", |uc| {
        let imp = uc.reg_read(R::X0).unwrap_or(0);
        let bloc = if (IMP_REGION..IMP_REGION + IMP_TAILLE).contains(&imp) { rd64(uc, imp + 16) } else { 0 };
        ret_const(uc, bloc)
    });
    interpose(&mut uc, "/usr/lib/libobjc.A.dylib", "_imp_removeBlock", |uc| {
        let imp = uc.reg_read(R::X0).unwrap_or(0);
        ret_const(uc, (IMP_REGION..IMP_REGION + IMP_TAILLE).contains(&imp) as u64)
    });
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "_dlopen", dlopen_nu);
    for nom in ["_dlopen_from", "_dlopen_audited"] {
        interpose(&mut uc, "/usr/lib/system/libdyld.dylib", nom, dlopen_nu);
    }
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "_dlopen_preflight", |uc| {
        let p = texte_du_registre(uc, R::X0);
        let present = uc.get_data().cache.image(&p).is_some();
        ret_const(uc, present as u64)
    });
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "_dlsym", dlsym_nu);
    interpose(&mut uc, "/System/Library/PrivateFrameworks/BoardServices.framework/BoardServices", "-[BSXPCServiceConnectionEventHandler _connectionInvalidated:]", |uc| ret_const(uc, 0));
    interpose(&mut uc, "/usr/lib/system/libsystem_c.dylib", "_exit", sortie);
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "_dlclose", |uc| ret_const(uc, 0));
    for nom in ["__ZN4dyld20ThreadLocalVariables11addTermFuncEPFvPvES1_", "__ZN4dyld20ThreadLocalVariables12finalizeListEPv", "__ZN4dyld20ThreadLocalVariables4exitEv"] {
        interpose(&mut uc, "/usr/lib/system/libdyld.dylib", nom, |uc| ret_const(uc, 0));
    }
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "_dlerror", |uc| ret_const(uc, 0));
    interpose(&mut uc, "/usr/lib/system/libdyld.dylib", "_NSVersionOfRunTimeLibrary", version_execution);
    interpose(&mut uc, "/usr/lib/system/libxpc.dylib", "_xpc_connection_send_message_with_reply_sync", xpc_connexion_invalide);
    interpose(&mut uc, "/usr/lib/system/libxpc.dylib", "__xpc_look_up_endpoint", |uc| ret_const(uc, 0));
    interpose(&mut uc, "/usr/lib/system/libxpc.dylib", "__xpc_uncork_domain", |uc| ret_const(uc, 0));
    for nom in ["_bootstrap_register", "_bootstrap_register2", "_bootstrap_look_up", "_bootstrap_look_up2", "_bootstrap_look_up3", "_bootstrap_look_up_per_user", "_bootstrap_check_in", "_bootstrap_check_in2", "_bootstrap_check_in3", "_bootstrap_create_service", "_bootstrap_subset"] {
        interpose(&mut uc, "/usr/lib/system/libxpc.dylib", nom, |uc| ret_const(uc, 1102));
    }
    interpose(&mut uc, "/System/Library/PrivateFrameworks/BackBoardServices.framework/BackBoardServices", "_BKSDisplayServicesStart", |uc| ret_const(uc, 0));
    interpose(&mut uc, "/usr/lib/system/libxpc.dylib", "_xpc_connection_send_message_with_reply", xpc_reponse_invalide);
    for name in ["_notify_cancel", "_notify_suspend", "_notify_resume", "_notify_set_options"] {
        interpose(&mut uc, "/usr/lib/system/libsystem_notify.dylib", name, |uc| ret_const(uc, 0));
    }
    uc.add_intr_hook(|uc, intno| {
        if intno == 2 {
            if uc.get_data().log { let c = uc.get_data().svc_count + 1; uc.get_data_mut().svc_count = c; if c % 100 == 0 { let n = uc.mem_regions().map(|r| r.len()).unwrap_or(0); if n > 1100 { eprintln!("[mem] svc#{c} zones={n}"); } } }
            crate::kernel::svc(uc);
        } else if intno == 1 && { let pc = uc.reg_read(R::PC).unwrap_or(0); crate::isa::emulate(uc, pc) } {} else {
            let pc = uc.reg_read(R::PC).unwrap_or(0);
            let mut w = [0u8; 12];
            uc.mem_read(pc.wrapping_sub(4), &mut w).ok();
            let ws: Vec<String> = w.chunks(4).map(|c| format!("{:#010x}", u32::from_le_bytes(c.try_into().unwrap()))).collect();
            let ring: Vec<u64> = uc.get_data().ring.iter().copied().collect();
            for a in ring { eprintln!("  [bloc] {a:#x} {:?}", uc.get_data().cache.symbolicate(a)); }
            print_stack(uc);
            { let mut fp = uc.reg_read(R::X29).unwrap_or(0); let mut lr = uc.reg_read(R::LR).unwrap_or(0); for _ in 0..24 {
                eprintln!("  [fp] {lr:#x} {:?}", uc.get_data().cache.symbolicate(lr));
                let mut f = [0u8; 16];
                if fp == 0 || uc.mem_read(fp, &mut f).is_err() { break; }
                fp = u64::from_le_bytes(f[..8].try_into().unwrap()); lr = u64::from_le_bytes(f[8..].try_into().unwrap());
            } }
            if std::env::var("IPART_NATIVE_DUMPEXC").is_ok() { let mut b = [0u8; 64]; uc.mem_read(pc & !0x1f, &mut b).ok(); eprintln!("[mem] {:#x} {}", pc & !0x1f, b.iter().map(|x| format!("{x:02x}")).collect::<String>()); }
            if std::env::var("IPART_NATIVE_REGS").is_ok() { let regs = [R::X0,R::X1,R::X2,R::X3,R::X4,R::X5,R::X6,R::X7,R::X8,R::X9,R::X19,R::X20,R::X21,R::X22]; eprintln!("[regs] {:x?}", regs.iter().map(|r| uc.reg_read(*r).unwrap_or(0)).collect::<Vec<_>>()); }
            if std::env::var("IPART_NATIVE_REGS").is_ok() {
                let (p0, n1) = (uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X1).unwrap_or(0) as usize);
                let mut b = vec![0u8; n1.min(4096)];
                if uc.mem_read(p0, &mut b).is_ok() { eprintln!("[x0 texte] {}", String::from_utf8_lossy(&b)); }
            }
            eprintln!("[exc] intno={intno} pc={pc:#x} lr={:#x} insns[-1,0,+1]={ws:?}", uc.reg_read(R::LR).unwrap_or(0));
            uc.emu_stop().ok();
        }
    })?;
    let ret = HEAP_BASE + HEAP_SIZE - 0x1000;
    uc.mem_write(ret, &0xd420_0000u32.to_le_bytes())?;
    let exe_chemin = app.map(|p| {
        let nom = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let dossier = p.parent().and_then(|d| d.file_name()).and_then(|n| n.to_str()).unwrap_or("");
        format!("/Applications/{dossier}/{nom}")
    }).unwrap_or_default();
    let exe = exe_chemin.as_str();
    uc.get_data_mut().exe_guest = exe_chemin.clone();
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
    let env_strs = HEAP_BASE + 0x800;
    let vars: [&[u8]; 6] = [
        b"OS_ACTIVITY_MODE=disable\0",
        b"HOME=/var/mobile/Containers/Data/Application/00000000-0000-4000-8000-000000000001\0",
        b"CFFIXED_USER_HOME=/var/mobile/Containers/Data/Application/00000000-0000-4000-8000-000000000001\0",
        b"TMPDIR=/var/mobile/Containers/Data/Application/00000000-0000-4000-8000-000000000001/tmp/\0",
        b"USER=mobile\0",
        b"IPHONE_SHARED_RESOURCES_DIRECTORY=/var/mobile/Containers/Data/Application/00000000-0000-4000-8000-000000000001\0",
    ];
    let mut at = env_strs;
    for (i, v) in vars.iter().enumerate() {
        uc.mem_write(at, v)?;
        uc.mem_write(envp + i as u64 * 8, &at.to_le_bytes())?;
        at += v.len() as u64;
    }
    uc.mem_write(envp + vars.len() as u64 * 8, &0u64.to_le_bytes())?;
    for (i, p) in ptrs[1..].iter().enumerate() { uc.mem_write(apple + i as u64 * 8, &p.to_le_bytes())?; }
    if let Ok(w) = std::env::var("IPART_NATIVE_WATCH") {
        let lo = u64::from_str_radix(w.trim_start_matches("0x"), 16).unwrap_or(0);
        let hi = std::env::var("IPART_NATIVE_WATCH_LEN").ok().and_then(|x| u64::from_str_radix(x.trim_start_matches("0x"), 16).ok()).unwrap_or(0x40);
        uc.add_mem_hook(HookType::MEM_WRITE, lo, lo + hi - 1, |uc, _k, a, sz, val| { { let (pc, lr) = (uc.reg_read(R::PC).unwrap_or(0), uc.reg_read(R::LR).unwrap_or(0)); let sym = |uc: &Nu<'_>, v: u64| uc.get_data().cache.symbolicate(v).unwrap_or_default(); eprintln!("[watch] écriture {a:#x} taille {sz} valeur {val:#x} pc={pc:#x} {} lr={lr:#x} {}", sym(uc, pc), sym(uc, lr)); } true })?;
    }
    let store = PROGVARS + 0x40;
    uc.mem_write(store, &1u64.to_le_bytes())?;
    uc.mem_write(store + 8, &argv.to_le_bytes())?;
    uc.mem_write(store + 16, &envp.to_le_bytes())?;
    uc.mem_write(store + 24, &ptrs[0].to_le_bytes())?;
    let exe_mh = if let (Some(m), Some(p)) = (&app_macho, app) {
        let info = load_exe(&mut uc, m, app_bytes.as_deref().unwrap_or(&[]), &p.to_string_lossy())?;
        let mh = info.mh;
        uc.get_data_mut().exe = Some(info);
        mh
    } else { img.addr };
    for (i, v) in [exe_mh, store, store + 8, store + 16, store + 24].iter().enumerate() { uc.mem_write(PROGVARS + i as u64 * 8, &v.to_le_bytes())?; }
    for (sym, v, size) in [("_NXArgc", 1u64, 4usize), ("_NXArgv", argv, 8), ("_environ", envp, 8), ("___progname", ptrs[0], 8)] {
        if let Some(a) = uc.get_data().cache.find_export("/usr/lib/system/libdyld.dylib", sym) {
            page_in(&mut uc, a);
            uc.mem_write(a, &v.to_le_bytes()[..size])?;
        }
    }
    uc.get_data_mut().heap_next = HEAP_BASE + 0x10000;
    let budget = if app.is_some() { 0 } else { 2_000_000 };
    let duree = std::env::var("IPART_NATIVE_SECONDES").ok().and_then(|v| v.parse().ok()).unwrap_or(1500u64) * 1_000_000;
    let call = |uc: &mut Nu<'static>, f: u64, label: &str| -> Result<bool, Box<dyn std::error::Error>> {
        println!("initialiseur {f:#x} {label}");
        uc.reg_write(R::X0, 1)?;
        uc.reg_write(R::X1, argv)?;
        uc.reg_write(R::X2, envp)?;
        uc.reg_write(R::X3, apple)?;
        uc.reg_write(R::X4, PROGVARS)?;
        uc.reg_write(R::LR, ret)?;
        let r = uc.emu_start(f, ret, duree, budget);
        let ok = uc.reg_read(R::PC)? == ret;
        println!("arrêt : {r:?} pc={:#x} lr={:#x} x0={:#x}", uc.reg_read(R::PC)?, uc.reg_read(R::LR)?, uc.reg_read(R::X0)?);
        println!("  registres : x8={:#x} x9={:#x} x10={:#x} x11={:#x} x19={:#x} x25={:#x}", uc.reg_read(R::X8)?, uc.reg_read(R::X9)?, uc.reg_read(R::X10)?, uc.reg_read(R::X11)?, uc.reg_read(R::X19)?, uc.reg_read(R::X25)?);
        if let Ok(d) = std::env::var("IPART_NATIVE_DUMP") {
            for t in d.split(',') {
                let (a, n) = t.split_once(':').unwrap_or((t, "8"));
                let a = u64::from_str_radix(a.trim_start_matches("0x"), 16).unwrap_or(0);
                let n: u64 = n.parse().unwrap_or(8);
                let mots: Vec<String> = (0..n).map(|i| format!("{:#x}", rd64(uc, a + i * 8))).collect();
                println!("[dump] {a:#x}: {}", mots.join(" "));
            }
        }
        if !ok {
            print_stack(uc);
            if std::env::var_os("IPART_NATIVE_ATTENTES").is_some() {
                let fils: Vec<(usize, Option<u64>)> = uc.get_data().fils.iter().enumerate().filter(|(_, f)| !f.fini).map(|(i, f)| (i, f.bloque)).collect();
                println!("[fils] courant={}", uc.get_data().courant);
                for (i, attente) in fils {
                    println!("[attente] fil {i} sur {attente:x?}");
                    if i != uc.get_data().courant {
                        decrire_attente(uc, i);
                    }
                }
            }
        }
        Ok(ok)
    };
    uc.get_data_mut().args_init = [1, argv, envp, apple, PROGVARS];
    if app.is_none() {
        for off in offs {
            call(&mut uc, img.addr + off, "")?;
        }
        return Ok(());
    }
    let sys = closure(&uc, image);
    uc.get_data_mut().initialized = sys.clone();
    for f in image_inits(&mut uc, img.addr) {
        if !call(&mut uc, f, image)? { return Ok(()); }
    }
    let order: Vec<u64> = uc.get_data().dyld_images.iter().copied().filter(|a| !sys.contains(a)).collect();
    for a in order {
        let name = uc.get_data().cache.images.iter().find(|i| i.addr == a).map(|i| i.path.clone()).unwrap_or_default();
        let (init_cb, info) = (uc.get_data().objc_init, uc.get_data().objc_infos.get(&a).copied());
        if let (true, Some(info)) = (init_cb != 0, info) {
            if !call_objc_init(&mut uc, init_cb, info, ret, &name)? { return Ok(()); }
        }
        uc.get_data_mut().initialized.push(a);
        for f in image_inits(&mut uc, a) {
            if !call(&mut uc, f, &name)? { return Ok(()); }
        }
    }
    let exe = uc.get_data().exe.clone().ok_or("exécutable absent")?;
    unique_selrefs(&mut uc, &exe, ret, budget);
    let (init_cb, info) = (uc.get_data().objc_init, uc.get_data().objc_infos.get(&exe.mh).copied());
    if let (true, Some(info)) = (init_cb != 0, info) {
        if !call_objc_init(&mut uc, init_cb, info, ret, &exe.path)? { return Ok(()); }
    }
    for f in exe.inits.clone() {
        if !call(&mut uc, f, "exécutable")? { return Ok(()); }
    }
    if let Ok(pk) = std::env::var("IPART_NATIVE_PEEK") {
        for t in pk.split(',') {
            let a = u64::from_str_radix(t.trim_start_matches("0x"), 16).unwrap_or(0);
            println!("[peek] {a:#x} = {:#x}", rd64(&mut uc, a));
        }
    }
    if let Ok(pr) = std::env::var("IPART_NATIVE_PROBE") {
        let (cn, sn) = pr.split_once(',').unwrap_or((&pr, "init"));
        let ex = |n: &str| uc.get_data().cache.find_export("/usr/lib/libobjc.A.dylib", n).unwrap_or(0);
        let (getclass, objget, getinst, selreg, getimp) = (ex("_objc_getClass"), ex("_object_getClass"), ex("_class_getInstanceMethod"), ex("_sel_registerName"), ex("_class_getMethodImplementation"));
        let run1 = |uc: &mut Nu<'static>, f: u64, a: [u64; 2]| -> u64 {
            uc.reg_write(R::X0, a[0]).ok(); uc.reg_write(R::X1, a[1]).ok(); uc.reg_write(R::LR, ret).ok();
            uc.emu_start(f, ret, 0, budget).ok();
            uc.reg_read(R::X0).unwrap_or(0)
        };
        let (cp, sp) = (heap_alloc(&mut uc, 64), heap_alloc(&mut uc, 64));
        uc.mem_write(cp, format!("{cn}\0").as_bytes())?;
        uc.mem_write(sp, format!("{sn}\0").as_bytes())?;
        let cls = run1(&mut uc, getclass, [cp, 0]);
        let meta = run1(&mut uc, objget, [cls, 0]);
        let sel = run1(&mut uc, selreg, [sp, 0]);
        let m1 = run1(&mut uc, getinst, [meta, sel]);
        let m2 = run1(&mut uc, getinst, [cls, sel]);
        let imp = run1(&mut uc, getimp, [meta, sel]);
        println!("[sonde] classe={cls:#x} meta={meta:#x} sel={sel:#x} méthode(meta)={m1:#x} méthode(inst)={m2:#x} imp(meta)={imp:#x}");
    }
    if let Ok(liste) = std::env::var("IPART_NATIVE_DUMPCLASS") {
        for nom in liste.split(',') {
            decrire_classe(&mut uc, nom, ret, budget);
        }
    }
    println!("main {:#x}", exe.main);
    call(&mut uc, exe.main, "main")?;
    let exception = uc.get_data().exception_en_attente;
    if exception != 0 {
        decrire_exception(&mut uc, exception, ret, budget);
    }
    if uc.get_data().au_repos {
        crate::vues::inspecter(&mut uc);
    }
    Ok(())
}

fn appel_avant_main(uc: &mut Nu<'static>, f: u64, args: &[u64], ret: u64, budget: usize) -> u64 {
    let regs = [R::X0, R::X1, R::X2, R::X3, R::X4, R::X5, R::X6, R::X7];
    for (r, a) in regs.iter().zip(args) {
        uc.reg_write(*r, *a).ok();
    }
    uc.reg_write(R::LR, ret).ok();
    uc.emu_start(f, ret, 0, budget).ok();
    uc.reg_read(R::X0).unwrap_or(0)
}

pub fn decrire_exception(uc: &mut Nu<'static>, exception: u64, ret: u64, budget: usize) {
    let objc = |uc: &Nu<'static>, n: &str| uc.get_data().cache.find_export("/usr/lib/libobjc.A.dylib", n).unwrap_or(0);
    let msg = uc.get_data().cache.find_export("/usr/lib/objc/libobjcMsgSend.dylib", "_objc_msgSend").unwrap_or(0);
    let reg = objc(uc, "_sel_registerName");
    let tampon = heap_alloc(uc, 64);
    let envoyer = |uc: &mut Nu<'static>, cible: u64, selecteur: &str| -> u64 {
        uc.mem_write(tampon, format!("{selecteur}\0").as_bytes()).ok();
        let sel = appel_avant_main(uc, reg, &[tampon], ret, budget);
        appel_avant_main(uc, msg, &[cible, sel], ret, budget)
    };
    for champ in ["name", "reason", "description"] {
        let chaine = envoyer(uc, exception, champ);
        let texte = if chaine == 0 { 0 } else { envoyer(uc, chaine, "UTF8String") };
        let valeur = if texte == 0 { String::from("?") } else { String::from_utf8_lossy(&lire_texte(uc, texte)).to_string() };
        let mut brut = [0u8; 48];
        if texte != 0 {
            uc.mem_read(texte, &mut brut).ok();
        }
        println!("[exception] {champ} : {valeur} (objet {chaine:#x}, octets {brut:02x?})");
    }
}

pub fn lire_mot(uc: &mut Nu<'static>, p: u64) -> u64 {
    let mut mot = [0u8; 8];
    if uc.mem_read(p, &mut mot).is_err() {
        page_in(uc, p);
        page_in(uc, p + 7);
        uc.mem_read(p, &mut mot).ok();
    }
    u64::from_le_bytes(mot)
}

pub fn lire_octets(uc: &mut Nu<'static>, p: u64, prevu: u64) -> Vec<u8> {
    let taille = prevu.saturating_mul(3).clamp(1, 60_000);
    for page in (p..p + taille).step_by(PAGE as usize) {
        page_in(uc, page);
    }
    page_in(uc, p + taille);
    let mut tampon = vec![0u8; taille as usize];
    uc.mem_read(p, &mut tampon).ok();
    let fin = tampon.iter().position(|&c| c == 0).unwrap_or(tampon.len());
    tampon.truncate(fin);
    tampon
}

pub fn lire_texte(uc: &mut Nu<'static>, p: u64) -> Vec<u8> {
    page_in(uc, p);
    page_in(uc, p + PAGE);
    read_cstr(uc, p)
}

fn decrire_classe(uc: &mut Nu<'static>, nom: &str, ret: u64, budget: usize) {
    let ex = |uc: &Nu<'static>, n: &str| uc.get_data().cache.find_export("/usr/lib/libobjc.A.dylib", n).unwrap_or(0);
    let f = |uc: &Nu<'static>| ["_objc_getClass", "_object_getClass", "_class_getSuperclass", "_class_getName", "_class_copyMethodList", "_method_getName", "_sel_getName", "_class_copyIvarList", "_ivar_getName", "_ivar_getTypeEncoding", "_class_copyPropertyList", "_property_getName", "_property_getAttributes", "_free"].map(|n| ex(uc, n));
    let [get_class, obj_class, superclasse, nom_classe, copie_methodes, nom_methode, nom_sel, copie_ivars, nom_ivar, type_ivar, copie_props, nom_prop, attrs_prop, _] = f(uc);
    let libre = uc.get_data().cache.find_export("/usr/lib/system/libsystem_malloc.dylib", "_free").unwrap_or(0);
    let tampon = heap_alloc(uc, 64);
    uc.mem_write(tampon, format!("{nom}\0").as_bytes()).ok();
    let cls = appel_avant_main(uc, get_class, &[tampon], ret, budget);
    if cls == 0 {
        println!("[classe] {nom} : absente");
        return;
    }
    let sup = appel_avant_main(uc, superclasse, &[cls], ret, budget);
    let sup_nom = if sup == 0 { 0 } else { appel_avant_main(uc, nom_classe, &[sup], ret, budget) };
    println!("[classe] {nom} : {}", if sup_nom == 0 { String::from("-") } else { String::from_utf8_lossy(&lire_texte(uc, sup_nom)).to_string() });
    let compteur = heap_alloc(uc, 8);
    let meta = appel_avant_main(uc, obj_class, &[cls], ret, budget);
    for (cible, marque) in [(cls, '-'), (meta, '+')] {
        uc.mem_write(compteur, &0u32.to_le_bytes()).ok();
        let liste = appel_avant_main(uc, copie_methodes, &[cible, compteur], ret, budget);
        let n = u32::from_le_bytes(uc.mem_read_as_vec(compteur, 4).unwrap_or(vec![0; 4]).try_into().unwrap_or([0; 4]));
        for i in 0..n as u64 {
            let m = rd64(uc, liste + 8 * i);
            let sel = appel_avant_main(uc, nom_methode, &[m], ret, budget);
            let texte = appel_avant_main(uc, nom_sel, &[sel], ret, budget);
            println!("  {marque}{}", String::from_utf8_lossy(&lire_texte(uc, texte)));
        }
        if liste != 0 {
            appel_avant_main(uc, libre, &[liste], ret, budget);
        }
    }
    uc.mem_write(compteur, &0u32.to_le_bytes()).ok();
    let ivars = appel_avant_main(uc, copie_ivars, &[cls, compteur], ret, budget);
    let n = u32::from_le_bytes(uc.mem_read_as_vec(compteur, 4).unwrap_or(vec![0; 4]).try_into().unwrap_or([0; 4]));
    for i in 0..n as u64 {
        let v = rd64(uc, ivars + 8 * i);
        let (a, t) = (appel_avant_main(uc, nom_ivar, &[v], ret, budget), appel_avant_main(uc, type_ivar, &[v], ret, budget));
        println!("  [var] {} {}", String::from_utf8_lossy(&lire_texte(uc, a)), String::from_utf8_lossy(&lire_texte(uc, t)));
    }
    uc.mem_write(compteur, &0u32.to_le_bytes()).ok();
    let props = appel_avant_main(uc, copie_props, &[cls, compteur], ret, budget);
    let n = u32::from_le_bytes(uc.mem_read_as_vec(compteur, 4).unwrap_or(vec![0; 4]).try_into().unwrap_or([0; 4]));
    for i in 0..n as u64 {
        let pr = rd64(uc, props + 8 * i);
        let (a, t) = (appel_avant_main(uc, nom_prop, &[pr], ret, budget), appel_avant_main(uc, attrs_prop, &[pr], ret, budget));
        println!("  [prop] {} {}", String::from_utf8_lossy(&lire_texte(uc, a)), String::from_utf8_lossy(&lire_texte(uc, t)));
    }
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

const CLE_DU_CACHE: usize = 1 << 63;

#[derive(Debug, PartialEq)]
struct DescripteurDeFil {
    cle: usize,
    decalage: u64,
    contenu: u64,
    taille: u64,
}

fn descripteur_du_cache(desc: u64, octets: &[u8; 24]) -> DescripteurDeFil {
    let mot = |debut: usize| u32::from_le_bytes(octets[debut..debut + 4].try_into().unwrap_or_default());
    let delta = mot(16) as i32;
    let contenu = if delta == 0 { 0 } else { (desc + 16).wrapping_add_signed(delta as i64) };
    DescripteurDeFil { cle: CLE_DU_CACHE | mot(8) as usize, decalage: mot(12) as u64, contenu, taille: mot(20) as u64 }
}

fn descripteur_de_l_image(uc: &mut Nu<'_>, desc: u64, octets: &[u8; 24]) -> Option<DescripteurDeFil> {
    if desc >= uc.get_data().cache.base() {
        return Some(descripteur_du_cache(desc, octets));
    }
    let image = image_of(uc, desc)?;
    let (contenu, initialise, nul) = uc.get_data().tls.get(&image).copied().unwrap_or((0, 0, 0));
    let decalage = u64::from_le_bytes(octets[16..24].try_into().unwrap_or_default());
    Some(DescripteurDeFil { cle: image, decalage, contenu: if initialise == 0 { 0 } else { contenu }, taille: initialise + nul })
}

fn bloc_de_fil(uc: &mut Nu<'_>, descripteur: &DescripteurDeFil) -> u64 {
    if let Some(&bloc) = uc.get_data().tls_blocks.get(&descripteur.cle) {
        return bloc;
    }
    let bloc = heap_alloc(uc, descripteur.taille.max(16) + 64);
    let a_copier = uc.get_data().tls.get(&descripteur.cle).map_or(descripteur.taille, |t| t.1);
    if descripteur.contenu != 0 && a_copier != 0 {
        let mut initial = vec![0u8; a_copier as usize];
        let mut lu = uc.mem_read(descripteur.contenu, &mut initial).is_ok();
        if !lu {
            page_in(uc, descripteur.contenu);
            lu = uc.mem_read(descripteur.contenu, &mut initial).is_ok();
        }
        if lu {
            uc.mem_write(bloc, &initial).ok();
        }
    }
    uc.get_data_mut().tls_blocks.insert(descripteur.cle, bloc);
    bloc
}

pub fn tlv_get_addr(uc: &mut Nu<'_>) -> Option<u64> {
    let desc = uc.reg_read(R::X0).unwrap_or(0);
    let mut octets = [0u8; 24];
    if uc.mem_read(desc, &mut octets).is_err() {
        page_in(uc, desc);
        uc.mem_read(desc, &mut octets).ok();
    }
    let Some(descripteur) = descripteur_de_l_image(uc, desc, &octets) else {
        eprintln!("[tlv] descripteur hors image {desc:#x}");
        uc.reg_write(R::X0, 0).ok();
        return None;
    };
    let bloc = bloc_de_fil(uc, &descripteur);
    uc.reg_write(R::X0, bloc + descripteur.decalage).ok();
    None
}

#[cfg(test)]
mod tests_descripteur_de_fil {
    use super::{descripteur_du_cache, DescripteurDeFil, CLE_DU_CACHE};

    #[test]
    fn le_descripteur_du_cache_porte_la_cle_et_le_decalage_sur_32_bits() {
        let mut octets = [0u8; 24];
        for (debut, valeur) in [(8, 0x81u32), (12, 8), (16, 0), (20, 0x28)] {
            octets[debut..debut + 4].copy_from_slice(&valeur.to_le_bytes());
        }
        assert_eq!(descripteur_du_cache(0x1000, &octets), DescripteurDeFil { cle: CLE_DU_CACHE | 0x81, decalage: 8, contenu: 0, taille: 0x28 });
        octets[16..20].copy_from_slice(&(-16i32).to_le_bytes());
        assert_eq!(descripteur_du_cache(0x1000, &octets).contenu, 0x1000);
    }
}

pub fn call_with_writable_tpro_memory(uc: &mut Nu<'_>) -> Option<u64> {
    let (func, ctx) = (uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X1).unwrap_or(0));
    uc.reg_write(R::X0, ctx).ok();
    Some(macho::dyldcache::pac_strip(func))
}

const UIKIT_SERVICES: &str = "/System/Library/PrivateFrameworks/UIKitServices.framework/UIKitServices";

fn contexte_initialisation(uc: &mut Nu<'_>) -> Option<u64> {
    let c = &uc.get_data().cache;
    let classe = c.find_export(UIKIT_SERVICES, "_OBJC_CLASS_$_UISApplicationInitializationContext")?;
    let imp = c.find_symbol(UIKIT_SERVICES, "+[UISApplicationInitializationContext defaultContext]")?;
    if uc.get_data().log {
        eprintln!("[uikit] contexte d'initialisation par défaut : classe {classe:#x} imp {imp:#x}");
    }
    uc.reg_write(R::X0, classe).ok();
    Some(imp)
}

const IMP_REGION: u64 = STUB_PAGE + 0x1_0000;
const IMP_TAILLE: u64 = 0x1_0000;

fn creer_imp(uc: &mut Nu<'_>, bloc: u64) -> u64 {
    if uc.get_data().imp_next == 0 {
        if map_backed(uc, IMP_REGION, IMP_TAILLE, Prot::ALL).is_err() {
            uc.mem_protect(IMP_REGION, IMP_TAILLE, Prot::ALL).ok();
        }
        uc.get_data_mut().imp_next = IMP_REGION;
    }
    let a = uc.get_data().imp_next;
    if a + 32 > IMP_REGION + IMP_TAILLE {
        return 0;
    }
    uc.get_data_mut().imp_next = a + 32;
    let mut code = [0u8; 24];
    for (i, mot) in [0xAA0003E1u32, 0x58000060, 0xF9400810, 0xD61F0200].into_iter().enumerate() {
        code[i * 4..i * 4 + 4].copy_from_slice(&mot.to_le_bytes());
    }
    code[16..24].copy_from_slice(&bloc.to_le_bytes());
    uc.mem_write(a, &code).ok();
    a
}

fn imp_depuis_bloc(uc: &mut Nu<'_>) -> Option<u64> {
    let bloc = uc.reg_read(R::X0).unwrap_or(0);
    let blocs = "/usr/lib/system/libsystem_blocks.dylib";
    let _ = bloc;
    let copie = uc.get_data().cache.find_export(blocs, "__Block_copy")?;
    if uc.get_data().imp_retour == 0 {
        let stub = STUB_PAGE + 0x400;
        if map_backed(uc, STUB_PAGE, PAGE, Prot::ALL).is_err() {
            uc.mem_protect(STUB_PAGE, PAGE, Prot::ALL).ok();
        }
        let idx = uc.get_data().handlers.len();
        uc.get_data_mut().handlers.push(("imp-apres-copie".into(), imp_apres_copie));
        uc.mem_write(stub, &(0xd400_0001u32 | ((0x7000 + idx as u32) << 5)).to_le_bytes()).ok();
        uc.get_data_mut().imp_retour = stub;
    }
    let (lr, retour) = (uc.reg_read(R::LR).unwrap_or(0), uc.get_data().imp_retour);
    uc.get_data_mut().imp_pile.push(lr);
    uc.reg_write(R::LR, retour).ok();
    Some(copie)
}

fn imp_apres_copie(uc: &mut Nu<'_>) -> Option<u64> {
    let copie = uc.reg_read(R::X0).unwrap_or(0);
    let imp = creer_imp(uc, copie);
    uc.reg_write(R::X0, imp).ok();
    uc.get_data_mut().imp_pile.pop()
}

fn sortie(uc: &mut Nu<'_>) -> Option<u64> {
    println!("[sortie] exit({}) demandé par le fil {}", uc.reg_read(R::X0).unwrap_or(0) as i32, uc.get_data().courant);
    decrire_pile(uc, &[uc.reg_read(R::LR).unwrap_or(0)], uc.reg_read(R::X29).unwrap_or(0));
    uc.emu_stop().ok();
    Some(0)
}

fn dlopen_nu(uc: &mut Nu<'_>) -> Option<u64> {
    let p = uc.reg_read(R::X0).unwrap_or(0);
    if p == 0 {
        return ret_const(uc, uc.get_data().exe.as_ref().map(|e| e.mh).unwrap_or(1));
    }
    let chemin = String::from_utf8_lossy(&read_cstr(uc, p)).to_string();
    let adresse = uc.get_data().cache.image(&chemin).map(|i| i.addr);
    let charge = adresse.is_some_and(|a| uc.get_data().dyld_images.contains(&a));
    if uc.get_data().log {
        eprintln!("[dlopen] {chemin} -> {}", match (adresse, charge) { (Some(_), true) => "déjà chargée", (Some(_), false) => "dans le cache, non initialisée", _ => "absente" });
    }
    match adresse {
        Some(a) if !charge => charger_a_l_execution(uc, &chemin, a),
        _ => ret_const(uc, adresse.unwrap_or(0)),
    }
}

pub struct Chargement {
    fil: usize,
    etapes: std::collections::VecDeque<(u64, [u64; 5])>,
    retour: u64,
    poignee: u64,
}

fn images_a_charger(fermeture: &[u64], deja: &[u64]) -> Vec<u64> {
    fermeture.iter().copied().filter(|a| !deja.contains(a)).collect()
}

const PAGE_DE_SUITE: u64 = 0x500;

fn charger_a_l_execution(uc: &mut Nu<'_>, chemin: &str, poignee: u64) -> Option<u64> {
    let images = images_a_charger(&closure(uc, chemin), &uc.get_data().dyld_images);
    uc.get_data_mut().dyld_images.extend(images.iter().copied());
    uc.get_data_mut().infos_dyld = None;
    let mut etapes = std::collections::VecDeque::new();
    let objc: Vec<u64> = images.iter().copied().filter(|a| has_objc_info(uc, *a)).collect();
    let (mapped, init) = (uc.get_data().objc_mapped, uc.get_data().objc_init);
    if mapped != 0 && !objc.is_empty() {
        let infos = heap_alloc(uc, 32 * objc.len() as u64);
        for (i, a) in objc.iter().enumerate() {
            let chemin = chemin_d_image(uc, *a);
            let chemin = chaine_dans_le_tas(uc, &chemin);
            let mut entree = [0u8; 32];
            entree[..8].copy_from_slice(&a.to_le_bytes());
            entree[8..16].copy_from_slice(&chemin.to_le_bytes());
            entree[24..28].copy_from_slice(&1u32.to_le_bytes());
            uc.mem_write(infos + 32 * i as u64, &entree).ok();
            uc.get_data_mut().objc_infos.insert(*a, infos + 32 * i as u64);
        }
        let bloc = objc_mutable_block(uc);
        etapes.push_back((mapped, [objc.len() as u64, infos, bloc, 0, 0]));
    }
    let arguments = uc.get_data().args_init;
    for a in &images {
        if let (true, Some(info)) = (init != 0, uc.get_data().objc_infos.get(a).copied()) {
            etapes.push_back((init, [info, 0, 0, 0, 0]));
        }
        for f in image_inits(uc, *a) {
            etapes.push_back((f, arguments));
        }
        uc.get_data_mut().initialized.push(*a);
    }
    if uc.get_data().log {
        eprintln!("[dlopen] {chemin} : {} images chargées, {} étapes", images.len(), etapes.len());
    }
    let retour = uc.reg_read(R::LR).unwrap_or(0);
    let fil = uc.get_data().courant;
    uc.get_data_mut().chargements.push(Chargement { fil, etapes, retour, poignee });
    etape_de_chargement(uc)
}

fn souche(uc: &mut Nu<'_>, decalage: u64, nom: &str, suite: fn(&mut Nu<'_>) -> Option<u64>) -> u64 {
    let adresse = STUB_PAGE + decalage;
    if map_backed(uc, STUB_PAGE, PAGE, Prot::ALL).is_err() { uc.mem_protect(STUB_PAGE, PAGE, Prot::ALL).ok(); }
    let rang = match uc.get_data().handlers.iter().position(|h| h.0 == nom) {
        Some(i) => i,
        None => {
            uc.get_data_mut().handlers.push((nom.into(), suite));
            uc.get_data().handlers.len() - 1
        }
    };
    uc.mem_write(adresse, &(0xd400_0001u32 | ((0x7000 + rang as u32) << 5)).to_le_bytes()).ok();
    adresse
}

fn etape_de_chargement(uc: &mut Nu<'_>) -> Option<u64> {
    let fil = uc.get_data().courant;
    let rang = uc.get_data().chargements.iter().rposition(|c| c.fil == fil)?;
    match uc.get_data_mut().chargements[rang].etapes.pop_front() {
        Some((fonction, arguments)) => {
            for (r, v) in [R::X0, R::X1, R::X2, R::X3, R::X4].into_iter().zip(arguments) {
                uc.reg_write(r, v).ok();
            }
            let suite = souche(uc, PAGE_DE_SUITE, "suite-chargement", etape_de_chargement);
            uc.reg_write(R::LR, suite).ok();
            Some(fonction)
        }
        None => {
            let fini = uc.get_data_mut().chargements.remove(rang);
            uc.reg_write(R::X0, fini.poignee).ok();
            Some(fini.retour)
        }
    }
}

fn dlsym_nu(uc: &mut Nu<'_>) -> Option<u64> {
    let (poignee, nom) = (uc.reg_read(R::X0).unwrap_or(0), texte_du_registre(uc, R::X1));
    let symbole = format!("_{nom}");
    let cible = uc.get_data().cache.images.iter().find(|i| i.addr == poignee).map(|i| i.path.clone());
    let mut resolveur = Resolver::default();
    let trouve = match cible {
        Some(chemin) => resolveur.resolve(&uc.get_data().cache, &chemin, &symbole, 0),
        None => {
            let chemins: Vec<String> = uc.get_data().dyld_images.iter().filter_map(|a| uc.get_data().cache.images.iter().find(|i| i.addr == *a).map(|i| i.path.clone())).collect();
            chemins.iter().find_map(|c| uc.get_data().cache.find_export(c, &symbole))
        }
    };
    if uc.get_data().log {
        eprintln!("[dlsym] {nom} -> {}", trouve.map(|a| format!("{a:#x}")).unwrap_or_else(|| "absent".into()));
    }
    ret_const(uc, trouve.unwrap_or(0))
}

fn version_dylib(donnees: &[u8], nom: &str, identifiant: bool) -> u32 {
    let lire = |o: usize| donnees.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let Some(ncmds) = lire(16) else { return u32::MAX };
    let mut off = 32usize;
    for _ in 0..ncmds {
        let (Some(cmd), Some(taille)) = (lire(off), lire(off + 4)) else { break };
        let retenu = if identifiant { cmd == 0xd } else { matches!(cmd, 0xc | 0x8000_0018 | 0x8000_001f | 0x8000_0023) };
        if retenu {
            let (Some(debut), Some(version)) = (lire(off + 8), lire(off + 16)) else { break };
            let brut = donnees.get(off + debut as usize..).unwrap_or(&[]);
            let chemin = String::from_utf8_lossy(brut.split(|b| *b == 0).next().unwrap_or(&[])).to_string();
            let feuille = chemin.rsplit('/').next().unwrap_or("");
            if feuille == nom || feuille.starts_with(&format!("{nom}.")) || feuille.starts_with(&format!("lib{nom}.")) {
                return version;
            }
        }
        off += taille as usize;
        if taille == 0 {
            break;
        }
    }
    u32::MAX
}

fn version_edition_liens(uc: &mut Nu<'_>) -> Option<u64> {
    let nom = texte_du_registre(uc, R::X0);
    let mh = uc.get_data().exe.as_ref().map(|e| e.mh).unwrap_or(0);
    let mut entete = vec![0u8; 0x4000];
    if mh != 0 {
        uc.mem_read(mh, &mut entete).ok();
    }
    let v = if mh == 0 { u32::MAX } else { version_dylib(&entete, &nom, false) };
    ret_const(uc, v as u64)
}

const LC_BUILD_VERSION: u32 = 0x32;
const ENSEMBLE_DE_VERSIONS: u32 = 0xffff_ffff;

fn version_de_construction(entete: &[u8]) -> Option<(u32, u32)> {
    let mot = |o: usize| entete.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap_or_default()));
    let mut o = 32;
    for _ in 0..mot(16)? {
        let (commande, taille) = (mot(o)?, mot(o + 4)? as usize);
        if commande == LC_BUILD_VERSION {
            return Some((mot(o + 8)?, mot(o + 16)?));
        }
        o += taille.max(8);
    }
    None
}

fn annee_du_sdk(sdk: u32) -> u32 {
    let majeure = sdk >> 16;
    majeure + if majeure >= 26 { 1999 } else { 2006 }
}

fn sdk_atteint((plateforme, sdk): (u32, u32), demande: u64) -> bool {
    let (voulue, version) = (demande as u32, (demande >> 32) as u32);
    if voulue == ENSEMBLE_DE_VERSIONS {
        return version >> 16 <= annee_du_sdk(sdk);
    }
    voulue == plateforme && sdk >= version
}

fn construction_programme(uc: &mut Nu<'_>) -> (u32, u32) {
    let mh = uc.get_data().exe.as_ref().map(|e| e.mh).unwrap_or(0);
    let mut entete = vec![0u8; 0x4000];
    uc.mem_read(mh, &mut entete).ok();
    version_de_construction(&entete).unwrap_or((0, 0))
}

fn jeton_programme(uc: &mut Nu<'_>) -> u64 {
    let (plateforme, sdk) = construction_programme(uc);
    u64::from(plateforme) | u64::from(sdk) << 32
}

fn version_execution(uc: &mut Nu<'_>) -> Option<u64> {
    let nom = texte_du_registre(uc, R::X0);
    let adresses: Vec<u64> = uc.get_data().cache.images.iter().filter(|i| i.path.rsplit('/').next() == Some(nom.as_str())).map(|i| i.addr).collect();
    let mut v = u32::MAX;
    for a in adresses {
        if let Ok(h) = header(&uc.get_data().cache, a) {
            v = version_dylib(&h, &nom, true);
            break;
        }
    }
    ret_const(uc, v as u64)
}

fn xpc_connexion_invalide(uc: &mut Nu<'_>) -> Option<u64> {
    let erreur = uc.get_data().cache.find_export("/usr/lib/system/libxpc.dylib", "__xpc_error_connection_invalid").unwrap_or(0);
    ret_const(uc, erreur)
}

pub struct ReponseXpc {
    fil: usize,
    retour: u64,
    file: u64,
    bloc: Option<u64>,
}

const SUITE_DE_REPONSE: u64 = 0x510;
const APPEL_DE_REPONSE: u64 = 0x520;

fn code_d_appel_de_reponse(erreur: u64) -> [u8; 20] {
    let mut code = [0u8; 20];
    for (i, mot) in [0x5800_0061u32, 0xF940_0810, 0xD61F_0200].into_iter().enumerate() {
        code[i * 4..i * 4 + 4].copy_from_slice(&mot.to_le_bytes());
    }
    code[12..20].copy_from_slice(&erreur.to_le_bytes());
    code
}

fn xpc_reponse_invalide(uc: &mut Nu<'_>) -> Option<u64> {
    let file = uc.reg_read(R::X2).unwrap_or(0);
    let gestionnaire = uc.reg_read(R::X3).unwrap_or(0);
    if gestionnaire == 0 {
        return None;
    }
    let copie = uc.get_data().cache.find_export("/usr/lib/system/libsystem_blocks.dylib", "__Block_copy")?;
    let retour = uc.reg_read(R::LR).unwrap_or(0);
    let fil = uc.get_data().courant;
    uc.get_data_mut().reponses_xpc.push(ReponseXpc { fil, retour, file, bloc: None });
    let suite = souche(uc, SUITE_DE_REPONSE, "suite-reponse-xpc", suite_de_reponse);
    uc.reg_write(R::X0, gestionnaire).ok();
    uc.reg_write(R::LR, suite).ok();
    Some(copie)
}

fn suite_de_reponse(uc: &mut Nu<'_>) -> Option<u64> {
    let resultat = uc.reg_read(R::X0).unwrap_or(0);
    let fil = uc.get_data().courant;
    let rang = uc.get_data().reponses_xpc.iter().rposition(|r| r.fil == fil)?;
    let attente = &mut uc.get_data_mut().reponses_xpc[rang];
    match attente.bloc {
        None => attente.bloc = Some(resultat),
        Some(_) => attente.file = resultat,
    }
    let dispatch = "/usr/lib/system/libdispatch.dylib";
    if attente.file == 0 {
        let globale = uc.get_data().cache.find_export(dispatch, "_dispatch_get_global_queue")?;
        uc.reg_write(R::X0, 0).ok();
        uc.reg_write(R::X1, 0).ok();
        let suite = souche(uc, SUITE_DE_REPONSE, "suite-reponse-xpc", suite_de_reponse);
        uc.reg_write(R::LR, suite).ok();
        return Some(globale);
    }
    let prete = uc.get_data_mut().reponses_xpc.remove(rang);
    let erreur = uc.get_data().cache.find_export("/usr/lib/system/libxpc.dylib", "__xpc_error_connection_invalid")?;
    let envoyer = uc.get_data().cache.find_export(dispatch, "_dispatch_async_f")?;
    let appel = STUB_PAGE + APPEL_DE_REPONSE;
    uc.mem_write(appel, &code_d_appel_de_reponse(erreur)).ok();
    for (r, v) in [(R::X0, prete.file), (R::X1, prete.bloc?), (R::X2, appel), (R::LR, prete.retour)] {
        uc.reg_write(r, v).ok();
    }
    Some(envoyer)
}

fn chemin_groupe(racine: &str, identifiant: &str) -> String {
    let empreinte = identifiant.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{racine}/{:08X}-0000-4000-8000-{:012X}", (empreinte >> 32) as u32, empreinte & 0xffff_ffff_ffff)
}

const CONTENEUR_DE_L_APP: &str = "/var/mobile/Containers/Data/Application/00000000-0000-4000-8000-000000000001";

fn reponse_conteneur(pid: u64, taille: u64) -> Option<Vec<u8>> {
    if pid != crate::kernel::PID_DE_L_APP || taille <= CONTENEUR_DE_L_APP.len() as u64 {
        return None;
    }
    Some([CONTENEUR_DE_L_APP.as_bytes(), &[0]].concat())
}

fn conteneur_du_processus(uc: &mut Nu<'_>) -> Option<u64> {
    let pid = uc.reg_read(R::X0).unwrap_or(0);
    let tampon = uc.reg_read(R::X1).unwrap_or(0);
    let taille = uc.reg_read(R::X2).unwrap_or(0);
    let echec = u64::from(u32::MAX);
    let resultat = match reponse_conteneur(pid, taille) {
        Some(octets) if uc.mem_write(tampon, &octets).is_ok() => 0,
        _ => echec,
    };
    ret_const(uc, resultat)
}

fn chemin_conteneur(uc: &mut Nu<'_>, racine: &str) -> Option<u64> {
    let (x0, x1) = (uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X1).unwrap_or(0));
    let erreur = uc.reg_read(R::X2).unwrap_or(0);
    let texte_x0 = String::from_utf8_lossy(&read_cstr(uc, x0)).to_string();
    let texte_x1 = String::from_utf8_lossy(&read_cstr(uc, x1)).to_string();
    let identifiant = if texte_x1.is_empty() { texte_x0 } else { texte_x1 };
    let guest = chemin_groupe(racine, &identifiant);
    if let Some((hote, _)) = uc.get_data().vfs.resoudre(&guest) {
        std::fs::create_dir_all(hote).ok();
    }
    if uc.get_data().log {
        eprintln!("[conteneur] {identifiant} -> {guest}");
    }
    if erreur != 0 {
        uc.mem_write(erreur, &0u64.to_le_bytes()).ok();
    }
    let octets = guest.as_bytes();
    let p = heap_alloc(uc, octets.len() as u64 + 1);
    uc.mem_write(p, octets).ok();
    uc.mem_write(p + octets.len() as u64, &[0]).ok();
    let copie = uc.get_data().cache.find_export("/usr/lib/system/libsystem_c.dylib", "_strdup")?;
    uc.reg_write(R::X0, p).ok();
    Some(copie)
}

fn ret_const(uc: &mut Nu<'_>, v: u64) -> Option<u64> {
    uc.reg_write(R::X0, v).ok();
    None
}

pub fn dyld_default(uc: &mut Nu<'_>) -> Option<u64> {
    let i = uc.get_data().cur_hook;
    let name = uc.get_data().handlers.get(i).map(|h| h.0.clone()).unwrap_or_default();
    let lr = uc.reg_read(R::LR).unwrap_or(0);
    if uc.get_data().log { eprintln!("[dyld] {name} x0={:#x} x1={:#x} x2={:#x} x3={:#x} lr={lr:#x} {:?}", uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X1).unwrap_or(0), uc.reg_read(R::X2).unwrap_or(0), uc.reg_read(R::X3).unwrap_or(0), sym_of(&uc.get_data().cache, lr)); if std::env::var("IPART_NATIVE_STACK").is_ok() { print_stack(uc); } }
    if name == "__dyld_objc_register_callbacks" { return objc_callbacks(uc); }
    ret_const(uc, 0)
}

fn objc_opt_header(uc: &Nu<'_>) -> u64 {
    let c = &uc.get_data().cache;
    let b = c.read_range(c.base() + 0x1d0, 8).unwrap_or_else(|_| vec![0; 8]);
    c.base() + u64::from_le_bytes(b[..8].try_into().unwrap())
}

fn objc_opt_field(uc: &Nu<'_>, off: u64) -> u64 {
    let h = objc_opt_header(uc);
    let c = &uc.get_data().cache;
    let b = c.read_range(h + off, 8).unwrap_or_else(|_| vec![0; 8]);
    c.base() + u64::from_le_bytes(b[..8].try_into().unwrap())
}

fn texte_du_registre(uc: &mut Nu<'_>, registre: R) -> String {
    let adresse = uc.reg_read(registre).unwrap_or(0);
    String::from_utf8_lossy(&read_cstr(uc, adresse)).into_owned()
}

pub fn read_cstr(uc: &mut Nu<'_>, p: u64) -> Vec<u8> {
    let mut texte = Vec::new();
    let mut octet = [0u8; 1];
    while p != 0 && texte.len() < 4096 {
        let adresse = p + texte.len() as u64;
        if uc.mem_read(adresse, &mut octet).is_err() && !(page_in(uc, adresse) && uc.mem_read(adresse, &mut octet).is_ok()) {
            break;
        }
        if octet[0] == 0 {
            break;
        }
        texte.push(octet[0]);
    }
    texte
}

fn objc_image_header(uc: &Nu<'_>, idx: u64) -> Option<u64> {
    let ro = objc_opt_field(uc, 8);
    let c = &uc.get_data().cache;
    let h = c.read_range(ro, 8).ok()?;
    let (count, entsize) = (u32::from_le_bytes(h[..4].try_into().ok()?) as u64, u32::from_le_bytes(h[4..8].try_into().ok()?) as u64);
    if idx >= count { return None; }
    let e = ro + 8 + idx * entsize;
    let off = i64::from_le_bytes(c.read_range(e, 8).ok()?[..8].try_into().ok()?);
    Some(e.wrapping_add(off as u64))
}

fn table_objc<'a>(uc: &'a mut Nu<'_>, which: usize) -> Option<&'a macho::objcopt::SelectorTable> {
    if uc.get_data().class_tables[which].is_none() {
        let a = objc_opt_field(uc, if which == 0 { 32 } else { 40 });
        let t = macho::objcopt::SelectorTable::open(&uc.get_data().cache, a).ok()?;
        uc.get_data_mut().class_tables[which] = Some(t);
    }
    uc.get_data().class_tables[which].as_ref()
}

fn nombre_de_classes(uc: &mut Nu<'_>) -> Option<u64> {
    let n = table_objc(uc, 0).map_or(0, |t| u64::from(t.occupied()));
    ret_const(uc, n)
}

fn for_each_objc(uc: &mut Nu<'_>, which: usize) -> Option<u64> {
    let (name_ptr, block) = (uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X1).unwrap_or(0));
    let name = read_cstr(uc, name_ptr);
    table_objc(uc, which)?;
    let d = uc.get_data();
    let t = d.class_tables[which].as_ref()?;
    let (idx, _) = t.lookup_index(&d.cache, &name)?;
    let ent = |a: u64| -> Option<u64> { Some(u64::from_le_bytes(d.cache.read_range(a, 8).ok()?[..8].try_into().ok()?)) };
    let e = ent(t.payload_start() + 8 * idx as u64)?;
    let mut cands = vec![e];
    if e & 1 == 1 {
        let (first, count) = ((e & 0xffff_ffff_ffff) >> 1, e >> 48);
        let dups = t.payload_start() + 8 * t.capacity() as u64 + 4;
        cands = (0..count).filter_map(|i| ent(dups + 8 * (first + i))).collect();
    }
    let split = |e: u64| (d.cache.base() + ((e & 0xffff_ffff_ffff) >> 1), e >> 48);
    let pick = cands.iter().copied().find(|c| objc_image_header(uc, split(*c).1).map(|mh| d.dyld_images.contains(&mh)).unwrap_or(false)).or_else(|| cands.first().copied())?;
    let (obj, dylib) = split(pick);
    let loaded = objc_image_header(uc, dylib).map(|mh| uc.get_data().dyld_images.contains(&mh)).unwrap_or(false);
    if uc.get_data().log { eprintln!("[objc-tab] {} -> {obj:#x} image {dylib} chargée={loaded}", String::from_utf8_lossy(&name)); }
    let sp = uc.reg_read(R::SP).unwrap_or(0);
    let stop = sp.wrapping_sub(64);
    uc.mem_write(stop, &[0u8; 8]).ok();
    let invoke = rd64(uc, block + 16);
    uc.reg_write(R::X0, block).ok();
    uc.reg_write(R::X1, obj).ok();
    uc.reg_write(R::X2, loaded as u64).ok();
    uc.reg_write(R::X3, stop).ok();
    Some(macho::dyldcache::pac_strip(invoke))
}

fn objc_selector(uc: &mut Nu<'_>) -> Option<u64> {
    let adresse = uc.reg_read(R::X0).unwrap_or(0);
    let name = read_cstr(uc, adresse);
    if uc.get_data().selectors.is_none() {
        let h = objc_opt_header(uc);
        let c = &uc.get_data().cache;
        let f = c.read_range(h + 24, 8).ok()?;
        let t = macho::objcopt::SelectorTable::open(c, c.base() + u64::from_le_bytes(f[..8].try_into().unwrap())).ok()?;
        uc.get_data_mut().selectors = Some(t);
    }
    let d = uc.get_data();
    let a = d.selectors.as_ref().and_then(|t| t.lookup(&d.cache, &name)).unwrap_or(0);
    if d.log { eprintln!("[sel] {} -> {a:#x}", String::from_utf8_lossy(&name)); }
    ret_const(uc, a)
}

fn rd_ptr(uc: &Nu<'_>, a: u64) -> u64 {
    let mut b = [0u8; 8];
    uc.mem_read(a, &mut b).ok();
    u64::from_le_bytes(b) & 0x7f_ffff_ffff
}

fn has_objc_info(uc: &Nu<'_>, addr: u64) -> bool {
    if let Some(e) = &uc.get_data().exe { if e.mh == addr { return e.sections.iter().any(|x| x.0 == "__objc_imageinfo"); } }
    let Ok(hdr) = header(&uc.get_data().cache, addr) else { return false };
    let Ok(m) = MachO::parse(&hdr) else { return false };
    m.segments.iter().flat_map(|g| g.sections.iter()).any(|x| x.sectname == "__objc_imageinfo")
}

fn objc_callbacks(uc: &mut Nu<'_>) -> Option<u64> {
    let p = uc.reg_read(R::X0).unwrap_or(0);
    let (mapped, init) = (rd_ptr(uc, p + 8), rd_ptr(uc, p + 16));
    let lr = uc.reg_read(R::LR).unwrap_or(0);
    let mut imgs: Vec<u64> = uc.get_data().dyld_images.iter().copied().filter(|a| has_objc_info(uc, *a)).collect();
    if let Some(e) = uc.get_data().exe.clone() { if has_objc_info(uc, e.mh) { imgs.push(e.mh); } }
    if uc.get_data().log {
        for a in &imgs { eprintln!("[objc-map] {a:#x} {}", uc.get_data().cache.images.iter().find(|x| x.addr == *a).map(|x| x.path.as_str()).unwrap_or("?")); }
        let all = uc.get_data().dyld_images.iter().filter(|a| **a == 0x180404000).count();
        eprintln!("[objc-map] {} images en tout, libobjc dans la fermeture: {}", uc.get_data().dyld_images.len(), all);
    }
    let paths: Vec<u64> = imgs.iter().map(|a| {
        let path = uc.get_data().cache.images.iter().find(|x| x.addr == *a).map(|x| x.path.clone()).or_else(|| uc.get_data().exe.as_ref().filter(|e| e.mh == *a).map(|e| e.path.clone())).unwrap_or_default();
        let q = heap_alloc(uc, path.len() as u64 + 1);
        uc.mem_write(q, path.as_bytes()).ok();
        q
    }).collect();
    let infos = heap_alloc(uc, 32 * imgs.len() as u64 + 32);
    for (i, a) in imgs.iter().enumerate() {
        let mut e = [0u8; 32];
        e[..8].copy_from_slice(&a.to_le_bytes());
        e[8..16].copy_from_slice(&paths[i].to_le_bytes());
        let dans_le_cache = uc.get_data().cache.images.iter().any(|x| x.addr == *a);
        e[24..28].copy_from_slice(&(dans_le_cache as u32).to_le_bytes());
        uc.mem_write(infos + 32 * i as u64, &e).ok();
    }
    let block = objc_mutable_block(uc);
    let mut queue = vec![(mapped, [imgs.len() as u64, infos, block, 0])];
    let app = uc.get_data().app_mode;
    for (i, a) in imgs.iter().enumerate() {
        uc.get_data_mut().objc_infos.insert(*a, infos + 32 * i as u64);
        if !app || uc.get_data().initialized.contains(a) { queue.push((init, [infos + 32 * i as u64, 0, 0, 0])); }
    }
    uc.get_data_mut().objc_init = init;
    uc.get_data_mut().objc_mapped = mapped;
    queue.reverse();
    if uc.get_data().log { eprintln!("[objc] {} images notifiées à libobjc", imgs.len()); }
    let stub = STUB_PAGE;
    if map_backed(uc, stub, PAGE, Prot::ALL).is_err() { uc.mem_protect(stub, PAGE, Prot::ALL).ok(); }
    let idx = uc.get_data().handlers.len();
    uc.get_data_mut().handlers.push(("objc-cb-next".into(), objc_next));
    uc.mem_write(stub, &(0xd400_0001u32 | ((0x7000 + idx as u32) << 5)).to_le_bytes()).ok();
    let h = uc.get_data_mut();
    h.cb_queue = queue;
    h.cb_ret = lr;
    h.cb_stub = stub;
    objc_next(uc)
}

fn objc_mutable_block(uc: &mut Nu<'_>) -> u64 {
    if map_backed(uc, STUB_PAGE, PAGE, Prot::ALL).is_err() { uc.mem_protect(STUB_PAGE, PAGE, Prot::ALL).ok(); }
    let isa = uc.get_data().cache.find_export("/usr/lib/system/libsystem_blocks.dylib", "__NSConcreteGlobalBlock").unwrap_or(0);
    let (block, invoke, desc) = (STUB_PAGE + 0x100, STUB_PAGE + 0x200, STUB_PAGE + 0x300);
    let mut b = [0u8; 32];
    b[..8].copy_from_slice(&isa.to_le_bytes());
    b[8..12].copy_from_slice(&0x1000_0000u32.to_le_bytes());
    b[16..24].copy_from_slice(&invoke.to_le_bytes());
    b[24..32].copy_from_slice(&desc.to_le_bytes());
    uc.mem_write(block, &b).ok();
    uc.mem_write(invoke, &0xd65f_03c0u32.to_le_bytes()).ok();
    uc.mem_write(desc + 8, &32u64.to_le_bytes()).ok();
    block
}

fn lookup_section_info(uc: &mut Nu<'_>) -> Option<u64> {
    const NAMES: [&str; 21] = ["__swift5_protos", "__swift5_proto", "__swift5_types", "__swift5_replace", "__swift5_replac2", "__swift5_acfuncs", "__objc_imageinfo", "__objc_selrefs", "__objc_msgrefs", "__objc_classrefs", "__objc_superrefs", "__objc_protorefs", "__objc_classlist", "__objc_nlclslist", "__objc_stubs", "__objc_catlist", "__objc_catlist2", "__objc_nlcatlist", "__objc_protolist", "__objc_fork_ok", "__objc_rawisa"];
    let (mh, kind) = (uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X2).unwrap_or(0) as usize);
    let found = NAMES.get(kind).and_then(|want| {
        if let Some(e) = &uc.get_data().exe { if e.mh == mh { return e.sections.iter().find(|x| x.0 == *want).map(|x| (x.1, x.2)); } }
        let hdr = header(&uc.get_data().cache, mh).ok()?;
        let m = MachO::parse(&hdr).ok()?;
        m.segments.iter().flat_map(|g| g.sections.iter()).find(|x| x.sectname == *want).map(|x| (x.addr, x.size))
    });
    let (a, n) = found.unwrap_or((0, 0));
    uc.reg_write(R::X1, n).ok();
    ret_const(uc, a)
}

fn objc_next(uc: &mut Nu<'_>) -> Option<u64> {
    let Some((f, args)) = uc.get_data_mut().cb_queue.pop() else {
        uc.reg_write(R::X0, 0).ok();
        return Some(uc.get_data().cb_ret);
    };
    for (r, v) in [R::X0, R::X1, R::X2, R::X3].into_iter().zip(args) { uc.reg_write(r, v).ok(); }
    let stub = uc.get_data().cb_stub;
    uc.reg_write(R::LR, stub).ok();
    Some(f)
}

pub fn closure(uc: &Nu<'_>, root: &str) -> Vec<u64> {
    fn visit(uc: &Nu<'_>, path: &str, seen: &mut Vec<String>, out: &mut Vec<u64>) {
        if seen.iter().any(|s| s == path) { return; }
        seen.push(path.to_string());
        let Some(img) = uc.get_data().cache.image(path).cloned() else { return };
        let Ok(hdr) = header(&uc.get_data().cache, img.addr) else { return };
        let Ok(m) = MachO::parse(&hdr) else { return };
        for d in m.dylibs.clone() { visit(uc, &d, seen, out); }
        out.push(img.addr);
    }
    let (mut seen, mut out) = (vec![], vec![]);
    visit(uc, root, &mut seen, &mut out);
    out
}

fn dladdr(uc: &mut Nu<'_>) -> Option<u64> {
    let (addr, info) = (uc.reg_read(R::X0).unwrap_or(0) & 0x7f_ffff_ffff, uc.reg_read(R::X1).unwrap_or(0));
    let found = uc.get_data().cache.images.iter().filter(|i| i.addr <= addr).max_by_key(|i| i.addr).map(|i| (i.addr, i.path.clone()));
    let Some((base, path)) = found.filter(|_| addr >= 0x1_8000_0000) else { return ret_const(uc, 0) };
    let q = heap_alloc(uc, path.len() as u64 + 1);
    uc.mem_write(q, path.as_bytes()).ok();
    let mut out = [0u8; 32];
    out[..8].copy_from_slice(&q.to_le_bytes());
    out[8..16].copy_from_slice(&base.to_le_bytes());
    uc.mem_write(info, &out).ok();
    ret_const(uc, 1)
}

pub const TAILLE_INFOS_DYLD: u64 = 192;
const VERSION_INFOS_DYLD: u32 = 17;
const TAILLE_INFO_IMAGE: u64 = 24;

pub struct InfosDyld {
    pub nombre: u32,
    pub tableau: u64,
    pub executable: u64,
    pub soi_meme: u64,
    pub base_du_cache: u64,
    pub uuid_du_cache: [u8; 16],
}

impl InfosDyld {
    pub fn octets(&self) -> [u8; TAILLE_INFOS_DYLD as usize] {
        let mut o = [0u8; TAILLE_INFOS_DYLD as usize];
        o[0..4].copy_from_slice(&VERSION_INFOS_DYLD.to_le_bytes());
        o[4..8].copy_from_slice(&self.nombre.to_le_bytes());
        o[8..16].copy_from_slice(&self.tableau.to_le_bytes());
        o[25] = 1;
        o[32..40].copy_from_slice(&self.executable.to_le_bytes());
        o[104..112].copy_from_slice(&self.soi_meme.to_le_bytes());
        o[112..120].copy_from_slice(&u64::from(self.nombre).to_le_bytes());
        o[160..176].copy_from_slice(&self.uuid_du_cache);
        o[176..184].copy_from_slice(&self.base_du_cache.to_le_bytes());
        o
    }
}

fn chemin_d_image(uc: &Nu<'_>, adresse: u64) -> String {
    uc.get_data().cache.images.iter().find(|x| x.addr == adresse).map(|x| x.path.clone()).unwrap_or_else(|| uc.get_data().exe_guest.clone())
}

fn chaine_dans_le_tas(uc: &mut Nu<'_>, texte: &str) -> u64 {
    let p = heap_alloc(uc, texte.len() as u64 + 1);
    uc.mem_write(p, texte.as_bytes()).ok();
    uc.mem_write(p + texte.len() as u64, &[0]).ok();
    p
}

pub fn infos_dyld(uc: &mut Nu<'_>) -> u64 {
    if let Some(a) = uc.get_data().infos_dyld {
        return a;
    }
    let executable = uc.get_data().exe.as_ref().map(|e| e.mh);
    let mut images: Vec<u64> = executable.into_iter().collect();
    images.extend(uc.get_data().dyld_images.iter().copied().filter(|a| Some(*a) != executable));
    let tableau = heap_alloc(uc, images.len() as u64 * TAILLE_INFO_IMAGE);
    for (i, image) in images.iter().enumerate() {
        let chemin = chemin_d_image(uc, *image);
        let chemin = chaine_dans_le_tas(uc, &chemin);
        let mut entree = [0u8; TAILLE_INFO_IMAGE as usize];
        entree[0..8].copy_from_slice(&image.to_le_bytes());
        entree[8..16].copy_from_slice(&chemin.to_le_bytes());
        uc.mem_write(tableau + i as u64 * TAILLE_INFO_IMAGE, &entree).ok();
    }
    let base_du_cache = uc.get_data().cache.base();
    let mut uuid_du_cache = [0u8; 16];
    uc.mem_read(base_du_cache + 88, &mut uuid_du_cache).ok();
    let adresse = heap_alloc(uc, TAILLE_INFOS_DYLD);
    let infos = InfosDyld { nombre: images.len() as u32, tableau, executable: executable.unwrap_or(0), soi_meme: adresse, base_du_cache, uuid_du_cache };
    uc.mem_write(adresse, &infos.octets()).ok();
    uc.get_data_mut().infos_dyld = Some(adresse);
    adresse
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

fn image_contenant(uc: &mut Nu<'_>, adresse: u64) -> Option<(String, u64)> {
    if let Some(e) = &uc.get_data().exe {
        if adresse >= e.mh && adresse < e.mh + 0x1000_0000 {
            let h = uc.get_data();
            return Some((h.exe_guest.clone(), e.mh));
        }
    }
    if uc.get_data().plages_images.is_empty() {
        let mut plages = Vec::new();
        let h = uc.get_data();
        for (i, img) in h.cache.images.iter().enumerate() {
            let Ok(debut) = h.cache.read_range(img.addr, 32) else { continue };
            let commandes = u32::from_le_bytes(debut[20..24].try_into().unwrap_or_default()) as usize;
            let Ok(tete) = h.cache.read_range(img.addr, 32 + commandes) else { continue };
            let Ok(m) = macho::MachO::parse(&tete) else { continue };
            for seg in m.segments.iter().filter(|g| g.vmsize > 0 && g.name != "__PAGEZERO") {
                plages.push((seg.vmaddr, seg.vmaddr + seg.vmsize, i));
            }
        }
        plages.sort();
        uc.get_data_mut().plages_images = plages;
    }
    let h = uc.get_data();
    let k = h.plages_images.partition_point(|p| p.0 <= adresse).checked_sub(1)?;
    let (_, fin, i) = h.plages_images[k];
    if adresse >= fin {
        return None;
    }
    let image = &h.cache.images[i];
    Some((image.path.clone(), image.addr))
}

use crate::boucles::{Effet, TAILLE_EVENEMENT};

pub struct Fil {
    regs: [u64; 31],
    flottants: [u64; 8],
    sp: u64,
    pc: u64,
    nzcv: u64,
    tsd: u64,
    bloque: Option<u64>,
    fini: bool,
    boucle: Option<u64>,
    zone: Option<(u64, u64)>,
    echeance: Option<u64>,
}

const REGISTRES: [R; 31] = [R::X0, R::X1, R::X2, R::X3, R::X4, R::X5, R::X6, R::X7, R::X8, R::X9, R::X10, R::X11, R::X12, R::X13, R::X14, R::X15, R::X16, R::X17, R::X18, R::X19, R::X20, R::X21, R::X22, R::X23, R::X24, R::X25, R::X26, R::X27, R::X28, R::X29, R::LR];
const FLOTTANTS: [R; 8] = [R::D8, R::D9, R::D10, R::D11, R::D12, R::D13, R::D14, R::D15];

const MACH_ENVOI: u64 = 1;
const MACH_RECEPTION: u64 = 2;
const MACH_DELAI: u64 = 0x100;
const MACH_VECTEUR: u64 = 1 << 32;
const MACH_RCV_DELAI: u64 = 0x1000_4003;
const MACH_RCV_TROP_GRAND: u64 = 0x1000_4004;

const PTHREAD_TSD: u64 = 224;
const PTHREAD_TAILLE: usize = 0x2000;
const TSD_A_GARDER: [u64; 5] = [0, 1, 3, 4, 7];
const PILE_FIL: u64 = 0x20_0000;
const FILS_MAX: u64 = 400;

fn fil_vide(tsd: u64, fini: bool) -> Fil {
    Fil { regs: [0; 31], flottants: [0; 8], sp: 0, pc: 0, nzcv: 0, tsd, bloque: None, fini, boucle: None, zone: None, echeance: None }
}

fn fils_actifs(fils: &[Fil]) -> u64 {
    fils.iter().filter(|f| !f.fini).count() as u64
}

fn placer_fil(fils: &mut Vec<Fil>, fil: Fil) -> usize {
    if let Some(i) = fils.iter().enumerate().skip(1).find_map(|(i, f)| f.fini.then_some(i)) {
        fils[i] = fil;
        i
    } else {
        fils.push(fil);
        fils.len() - 1
    }
}

fn fil_suivant_pret(fils: &[Fil], courant: usize) -> Option<usize> {
    let n = fils.len();
    for d in 1..=n {
        let i = (courant + d) % n;
        if i != courant && !fils[i].fini && fils[i].bloque.is_none() {
            return Some(i);
        }
    }
    None
}

pub fn port_du_fil_courant(uc: &Nu<'_>) -> Option<u64> {
    let tsd = uc.reg_read(R::TPIDRRO_EL0).ok()?;
    if tsd == 0 {
        return None;
    }
    let port = mot(uc, tsd + TSD_MACH_THREAD_SELF * 8, 8);
    (port != 0).then_some(port)
}

pub fn demander_fil(uc: &mut Nu<'_>, nombre: u64, priorite: u64) {
    let h = uc.get_data_mut();
    for _ in 0..nombre.min(64) {
        h.demandes.push(priorite);
    }
}

fn sauver_courant(uc: &mut Nu<'_>) -> Fil {
    let mut regs = [0u64; 31];
    for (v, r) in regs.iter_mut().zip(REGISTRES) {
        *v = uc.reg_read(r).unwrap_or(0);
    }
    let mut flottants = [0u64; 8];
    for (v, r) in flottants.iter_mut().zip(FLOTTANTS) {
        *v = uc.reg_read(r).unwrap_or(0);
    }
    Fil {
        regs,
        flottants,
        sp: uc.reg_read(R::SP).unwrap_or(0),
        pc: uc.reg_read(R::PC).unwrap_or(0),
        nzcv: uc.reg_read(R::NZCV).unwrap_or(0),
        tsd: uc.reg_read(R::TPIDRRO_EL0).unwrap_or(0),
        bloque: None,
        fini: false,
        boucle: None,
        zone: None,
        echeance: None,
    }
}

fn charger(uc: &mut Nu<'_>, f: &Fil) {
    for (r, v) in REGISTRES.into_iter().zip(f.regs.iter()) {
        uc.reg_write(r, *v).ok();
    }
    for (r, v) in FLOTTANTS.into_iter().zip(f.flottants.iter()) {
        uc.reg_write(r, *v).ok();
    }
    uc.reg_write(R::SP, f.sp).ok();
    uc.reg_write(R::NZCV, f.nzcv).ok();
    uc.reg_write(R::TPIDRRO_EL0, f.tsd).ok();
    uc.reg_write(R::PC, f.pc).ok();
}

fn structure_de_fil(copie: &mut [u8], ancien_tsd: u64, tsd: u64, decalage_port: u64) {
    let (ancien, nouveau) = (ancien_tsd - PTHREAD_TSD, tsd - PTHREAD_TSD);
    let lire = |c: &[u8], o: usize| u64::from_le_bytes(c[o..o + 8].try_into().unwrap_or_default());
    let signature = lire(copie, 0) ^ ancien ^ nouveau;
    for o in (8..copie.len()).step_by(8) {
        let v = lire(copie, o);
        if (ancien..ancien + PTHREAD_TAILLE as u64).contains(&v) {
            copie[o..o + 8].copy_from_slice(&(v - ancien + nouveau).to_le_bytes());
        }
    }
    copie[..8].copy_from_slice(&signature.to_le_bytes());
    let emplacement = |slot: u64| (PTHREAD_TSD + slot * 8) as usize;
    for slot in 0..(PTHREAD_TAILLE as u64 - PTHREAD_TSD) / 8 {
        if !TSD_A_GARDER.contains(&slot) {
            copie[emplacement(slot)..emplacement(slot) + 8].fill(0);
        }
    }
    let port = lire(copie, emplacement(TSD_MACH_THREAD_SELF)).wrapping_add(decalage_port);
    copie[emplacement(TSD_MACH_THREAD_SELF)..emplacement(TSD_MACH_THREAD_SELF) + 8].copy_from_slice(&port.to_le_bytes());
}

fn creer_fil(uc: &mut Nu<'_>, priorite: u64) -> Option<Fil> {
    if fils_actifs(&uc.get_data().fils) >= FILS_MAX {
        println!("[fil] plafond de {FILS_MAX} fils atteint");
        uc.emu_stop().ok();
        return None;
    }
    let travailleur = uc.get_data().travailleur;
    let stub = uc.get_data().reprise_stub;
    let (pile, tsd) = match uc.get_data_mut().zones_libres.pop() {
        Some(zone) => zone,
        None => (crate::kernel::alloc_pages(uc, PILE_FIL, 0)?, crate::kernel::alloc_pages(uc, 4 * PAGE, 0)? + 2 * PAGE),
    };
    let mut copie = vec![0u8; PTHREAD_TAILLE];
    uc.mem_read(TSD_BASE - PTHREAD_TSD, &mut copie).ok();
    let numero = uc.get_data().prochain_fil;
    uc.get_data_mut().prochain_fil += 1;
    structure_de_fil(&mut copie, TSD_BASE, tsd, 0x100 * numero);
    uc.mem_write(tsd - PTHREAD_TSD, &copie).ok();
    let mut regs = [0u64; 31];
    regs[0] = priorite;
    regs[30] = stub;
    Some(Fil { regs, flottants: [0; 8], sp: (pile + PILE_FIL - 0x40) & !0xf, pc: travailleur, nzcv: 0, tsd, bloque: None, fini: false, boucle: None, zone: Some((pile, tsd)), echeance: None })
}

fn preparer_travailleur(uc: &mut Nu<'_>) -> bool {
    if uc.get_data().reprise_stub == 0 {
        return false;
    }
    if uc.get_data().travailleur == 0 {
        let a = uc.get_data().cache.find_symbol("/usr/lib/system/libdispatch.dylib", "__dispatch_worker_thread2").unwrap_or(0);
        if a == 0 {
            return false;
        }
        uc.get_data_mut().travailleur = a;
    }
    true
}

const PTHREAD_START_CUSTOM: u64 = 0x0100_0000;
const PTHREAD_START_NOYAU: u64 = 1 << 28;
const PTHREAD_START_INTERDIT: u64 = 1 << 29;

fn drapeaux_demarrage_fil(drapeaux: u64) -> u64 {
    (drapeaux | PTHREAD_START_NOYAU) & !PTHREAD_START_INTERDIT
}

pub fn enregistrer_demarrage_fil(uc: &mut Nu<'_>, adresse: u64) {
    if adresse != 0 {
        uc.get_data_mut().demarrage_fil = adresse;
    }
}

pub fn creer_fil_bsd(uc: &mut Nu<'_>, fonction: u64, argument: u64, pile_ou_taille: u64, pthread_arg: u64, drapeaux: u64) -> Option<u64> {
    initialiser_fils(uc);
    let demarrage = uc.get_data().demarrage_fil;
    let stub = uc.get_data().reprise_stub;
    if drapeaux & PTHREAD_START_CUSTOM != 0 && pthread_arg != 0 && pile_ou_taille != 0 && demarrage != 0 {
        let numero = uc.get_data().prochain_fil;
        uc.get_data_mut().prochain_fil += 1;
        let port = mot(uc, TSD_BASE + TSD_MACH_THREAD_SELF * 8, 8).wrapping_add(0x100 * numero);
        let tsd = pthread_arg + PTHREAD_TSD;
        uc.mem_write(tsd + TSD_MACH_THREAD_SELF * 8, &port.to_le_bytes()).ok();
        let mut regs = [0u64; 31];
        regs[..6].copy_from_slice(&[pthread_arg, port, fonction, argument, 0, drapeaux_demarrage_fil(drapeaux)]);
        regs[30] = stub;
        let f = Fil { regs, flottants: [0; 8], sp: (pile_ou_taille - 0x40) & !0xf, pc: demarrage, nzcv: 0, tsd, bloque: None, fini: false, boucle: None, zone: None, echeance: None };
        placer_fil(&mut uc.get_data_mut().fils, f);
        return Some(pthread_arg);
    }
    let mut f = creer_fil(uc, 0)?;
    let pthread = f.tsd - PTHREAD_TSD;
    f.pc = fonction;
    f.regs[0] = argument;
    placer_fil(&mut uc.get_data_mut().fils, f);
    Some(pthread)
}

pub fn terminer_fil_bsd(uc: &mut Nu<'_>) {
    fin_de_fil(uc);
}

pub fn identifiant_fil_courant(uc: &Nu<'_>) -> u64 {
    0x1000 + uc.get_data().courant as u64
}

fn choisir_suivant(uc: &mut Nu<'_>) -> Option<usize> {
    choisir_pret(uc).or_else(|| reveiller_dormeur(uc))
}

fn principal_au_repos(fils: &[Fil]) -> bool {
    fils.first().is_some_and(|f| f.bloque.is_some_and(|a| a & ATTENTE_MACH != 0))
}

fn dormeur_le_plus_proche(fils: &[Fil], courant: usize) -> Option<usize> {
    if principal_au_repos(fils) {
        return None;
    }
    fils.iter()
        .enumerate()
        .filter(|(i, f)| *i != courant && !f.fini && f.bloque.is_some_and(|a| a & ATTENTE_COND != 0))
        .filter_map(|(i, f)| f.echeance.map(|e| (e, i)))
        .min()
        .map(|(_, i)| i)
}

fn reveiller_dormeur(uc: &mut Nu<'_>) -> Option<usize> {
    let h = uc.get_data_mut();
    let i = dormeur_le_plus_proche(&h.fils, h.courant)?;
    let echeance = h.fils[i].echeance.take()?;
    h.fils[i].bloque = None;
    h.fils[i].regs[0] = DELAI_DEPASSE;
    h.ticks = h.ticks.max(echeance);
    sonner_les_minuteries(uc);
    Some(i)
}

fn choisir_pret(uc: &mut Nu<'_>) -> Option<usize> {
    let h = uc.get_data();
    if let Some(i) = fil_suivant_pret(&h.fils, h.courant) {
        return Some(i);
    }
    if !h.demandes.is_empty() && preparer_travailleur(uc) {
        let priorite = uc.get_data_mut().demandes.remove(0);
        let f = creer_fil(uc, priorite)?;
        return Some(placer_fil(&mut uc.get_data_mut().fils, f));
    }
    let travailleur = uc.get_data().cache.find_symbol("/usr/lib/system/libdispatch.dylib", "__dispatch_workloop_worker_thread")?;
    if uc.get_data().reprise_stub == 0 {
        return None;
    }
    let (boucle, mut evenement) = uc.get_data_mut().boucles.prochaine()?;
    let adresse = u64::from_le_bytes(evenement[48..56].try_into().unwrap_or_default());
    if adresse != 0 {
        let actuelle = mot(uc, adresse, 8);
        evenement[64..72].copy_from_slice(&actuelle.to_le_bytes());
    }
    if uc.get_data().log {
        eprintln!("[boucle] livraison {boucle:#x} : {evenement:02x?}");
    }
    let tampon = heap_alloc(uc, 24 + 16 * TAILLE_EVENEMENT as u64);
    let liste = tampon + 24;
    for (decalage, valeur) in [(0, boucle), (8, liste), (16, 1)] {
        uc.mem_write(tampon + decalage, &valeur.to_le_bytes()).ok();
    }
    uc.mem_write(liste, &evenement).ok();
    let mut f = creer_fil(uc, 0)?;
    f.pc = travailleur;
    f.regs[..3].copy_from_slice(&[tampon, tampon + 8, tampon + 16]);
    f.boucle = Some(tampon);
    Some(placer_fil(&mut uc.get_data_mut().fils, f))
}

fn lire_evenement(uc: &Nu<'_>, adresse: u64) -> [u8; TAILLE_EVENEMENT] {
    let mut e = [0u8; TAILLE_EVENEMENT];
    uc.mem_read(adresse, &mut e).ok();
    e
}

pub fn kevent_boucle(uc: &mut Nu<'_>, boucle: u64, changements: u64, nombre: u64) {
    for i in 0..nombre.min(16) {
        let e = lire_evenement(uc, changements + i * TAILLE_EVENEMENT as u64);
        if uc.get_data().log {
            let q = |o: usize| u64::from_le_bytes(e[o..o + 8].try_into().unwrap_or_default());
            eprintln!("[kevent] fil {} boucle {boucle:#x} ident {:#x} filtre {} drapeaux {:#x} notes {:#x} état {:#x}", uc.get_data().courant, q(0), i16::from_le_bytes([e[8], e[9]]), u16::from_le_bytes([e[10], e[11]]), q(24) as u32, mot(uc, boucle.wrapping_add(0x38), 8));
        }
        let effet = uc.get_data_mut().boucles.appliquer(boucle, &e);
        if std::env::var_os("IPART_NATIVE_ATTENTES").is_some() {
            println!("[synchro] fil {} boucle {boucle:#x} état {:#x} évènement {:02x?} : {effet:?}", uc.get_data().courant, mot(uc, boucle.wrapping_add(0x38), 8), &e[..32]);
        }
        match effet {
            Effet::Aucun => {}
            Effet::Reveiller(ident) => {
                let h = uc.get_data_mut();
                for f in h.fils.iter_mut().filter(|f| f.bloque == Some(ATTENTE_SYNC | ident)) {
                    f.bloque = None;
                    h.boucles.consommer_reveil(boucle, ident);
                }
            }
            Effet::Attendre(ident) => {
                initialiser_fils(uc);
                if let Some(vers) = choisir_suivant(uc) {
                    basculer(uc, vers, Some(ATTENTE_SYNC | ident), false);
                }
                return;
            }
        }
    }
}

fn reprendre_boucle(uc: &mut Nu<'_>) {
    let courant = uc.get_data().courant;
    let Some(tampon) = uc.get_data().fils.get(courant).and_then(|f| f.boucle) else { return };
    let (liste, nombre) = (mot(uc, tampon + 8, 8), mot(uc, tampon + 16, 4));
    if uc.get_data().log {
        let e = lire_evenement(uc, liste);
        eprintln!("[boucle] retour de {:#x} : {nombre} évènement(s), premier {:02x?}", mot(uc, tampon, 8), &e[..28]);
    }
    kevent_boucle(uc, mot(uc, tampon, 8), liste, nombre);
}

fn basculer(uc: &mut Nu<'_>, vers: usize, bloque: Option<u64>, fini: bool) {
    let mut f = sauver_courant(uc);
    f.bloque = bloque;
    f.fini = fini;
    let c = uc.get_data().courant;
    f.boucle = uc.get_data().fils[c].boucle;
    f.zone = uc.get_data().fils[c].zone;
    if fini {
        if let Some(zone) = f.zone.take() {
            uc.get_data_mut().zones_libres.push(zone);
        }
    }
    uc.get_data_mut().fils[c] = f;
    uc.get_data_mut().courant = vers;
    let cible = std::mem::replace(&mut uc.get_data_mut().fils[vers], fil_vide(0, true));
    if uc.get_data().log {
        eprintln!("[fil] bascule {c} -> {vers} pc={:#x}", cible.pc);
    }
    charger(uc, &cible);
    uc.get_data_mut().fils[vers] = cible;
}

fn initialiser_fils(uc: &mut Nu<'_>) {
    if uc.get_data().fils.is_empty() {
        uc.get_data_mut().fils.push(fil_vide(TSD_BASE, false));
        uc.get_data_mut().courant = 0;
    }
}

pub fn ulock_wait(uc: &mut Nu<'_>) -> bool {
    let (op, adresse, valeur, delai) = (uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X1).unwrap_or(0), uc.reg_read(R::X2).unwrap_or(0), uc.reg_read(R::X3).unwrap_or(0));
    let mut tampon = [0u8; 8];
    if uc.mem_read(adresse, &mut tampon).is_err() {
        return false;
    }
    let courant = u64::from_le_bytes(tampon);
    let large = matches!(op & 0xff, 5 | 6);
    let egal = if large { courant == valeur } else { (courant as u32) == (valeur as u32) };
    if !egal {
        crate::kernel::done(uc, 0);
        return true;
    }
    initialiser_fils(uc);
    crate::kernel::done(uc, 0);
    let Some(vers) = choisir_suivant(uc) else {
        if delai != 0 {
            crate::kernel::done(uc, (-60i64) as u64);
            return true;
        }
        eprintln!("[fil] interblocage : aucun fil exécutable (attente sur {adresse:#x})");
        return false;
    };
    if uc.get_data().log {
        eprintln!("[ulock] fil {} attend {adresse:#x} valeur {valeur:#x}", uc.get_data().courant);
        let pile = uc.reg_read(R::SP).unwrap_or(0);
        eprintln!("[ulock] pile {pile:#x}");
    }
    basculer(uc, vers, Some(adresse), false);
    true
}

const EINTR: u64 = 4;
const DELAI_DEPASSE: u64 = 60;

fn issue_d_une_attente_de_condition(un_autre_fil: bool, a_un_delai: bool) -> u64 {
    if un_autre_fil || !a_un_delai {
        EINTR
    } else {
        DELAI_DEPASSE
    }
}

pub fn psynch_cvwait(uc: &mut Nu<'_>) {
    let cond = uc.reg_read(R::X0).unwrap_or(0);
    let (secondes, nanosecondes) = (uc.reg_read(R::X6).unwrap_or(0), uc.reg_read(R::X7).unwrap_or(0));
    let a_un_delai = secondes != 0 || nanosecondes != 0;
    let echeance = a_un_delai.then(|| echeance_d_une_attente(uc.get_data().ticks, secondes, nanosecondes));
    initialiser_fils(uc);
    let courant = uc.get_data().courant;
    let suivant = choisir_suivant(uc);
    let dort_au_repos = suivant.is_none() && a_un_delai && courant != 0 && principal_au_repos(&uc.get_data().fils);
    let issue = issue_d_une_attente_de_condition(suivant.is_some() || dort_au_repos, a_un_delai);
    crate::kernel::fail(uc, issue);
    if let Some(vers) = suivant.or(dort_au_repos.then_some(0)) {
        basculer(uc, vers, Some(ATTENTE_COND | cond), false);
        uc.get_data_mut().fils[courant].echeance = echeance;
        if dort_au_repos {
            println!("[repos] le fil principal attend un événement, les autres dorment");
            uc.get_data_mut().au_repos = true;
            uc.emu_stop().ok();
        }
    } else if !a_un_delai {
        eprintln!("[fil] interblocage : attente de condition sans autre fil exécutable");
        uc.emu_stop().ok();
    }
}

fn echeance_d_une_attente(maintenant: u64, secondes: u64, nanosecondes: u64) -> u64 {
    maintenant.saturating_add(secondes.saturating_mul(TICKS_PAR_SECONDE)).saturating_add(nanosecondes.saturating_mul(TICKS_PAR_SECONDE) / 1_000_000_000)
}

const TICKS_PAR_SECONDE: u64 = 24_000_000;

fn reveiller_sur_condition(fils: &mut [Fil], cond: u64, tous: bool) -> usize {
    let cible = Some(ATTENTE_COND | cond);
    let mut n = 0;
    for f in fils.iter_mut() {
        if !f.fini && f.bloque == cible {
            f.bloque = None;
            n += 1;
            if !tous {
                break;
            }
        }
    }
    n
}

pub fn psynch_cvwake(uc: &mut Nu<'_>, tous: bool) {
    let cond = uc.reg_read(R::X0).unwrap_or(0);
    let n = reveiller_sur_condition(&mut uc.get_data_mut().fils, cond, tous);
    crate::kernel::done(uc, 0);
    if n > 0 && uc.get_data().courant != 0 && uc.get_data().fils.first().is_some_and(|f| !f.fini && f.bloque.is_none()) {
        basculer(uc, 0, None, false);
    }
}

pub fn psynch_mutexwait(uc: &mut Nu<'_>) {
    initialiser_fils(uc);
    let suivant = choisir_suivant(uc);
    crate::kernel::done(uc, 0);
    if let Some(vers) = suivant {
        basculer(uc, vers, None, false);
    } else {
        eprintln!("[fil] interblocage : attente de verrou sans autre fil exécutable");
        uc.emu_stop().ok();
    }
}

pub fn psynch_mutexdrop(uc: &mut Nu<'_>) {
    let mutex = uc.reg_read(R::X0).unwrap_or(0);
    reveiller_sur_condition(&mut uc.get_data_mut().fils, mutex, false);
    crate::kernel::done(uc, 0);
}

fn reveiller_sur_semaphore(fils: &mut [Fil], port: u32, tous: bool) -> Option<usize> {
    let cible = Some(ATTENTE_SEM | u64::from(port));
    let mut premier = None;
    for (i, f) in fils.iter_mut().enumerate() {
        if !f.fini && f.bloque == cible {
            f.bloque = None;
            if premier.is_none() {
                premier = Some(i);
            }
            if !tous {
                break;
            }
        }
    }
    premier
}

pub fn semaphore_wait(uc: &mut Nu<'_>, borne: bool) {
    let port = uc.reg_read(R::X0).unwrap_or(0) as u32;
    if let Some(n) = uc.get_data_mut().semaphores.get_mut(&port) {
        if *n > 0 {
            *n -= 1;
            crate::kernel::done(uc, 0);
            return;
        }
    }
    initialiser_fils(uc);
    let Some(vers) = choisir_suivant(uc) else {
        crate::kernel::done(uc, if borne { 49 } else { 0 });
        return;
    };
    crate::kernel::done(uc, 0);
    basculer(uc, vers, Some(ATTENTE_SEM | u64::from(port)), false);
}

pub fn semaphore_signal(uc: &mut Nu<'_>, tous: bool) {
    let port = uc.reg_read(R::X0).unwrap_or(0) as u32;
    let reveille = reveiller_sur_semaphore(&mut uc.get_data_mut().fils, port, tous);
    if reveille.is_none() {
        *uc.get_data_mut().semaphores.entry(port).or_insert(0) += 1;
    }
    crate::kernel::done(uc, 0);
    if let Some(cible) = reveille {
        if uc.get_data().courant != 0 {
            basculer(uc, cible, None, false);
        }
    }
}

pub fn ceder_fil(uc: &mut Nu<'_>) {
    initialiser_fils(uc);
    crate::kernel::done(uc, 0);
    if let Some(vers) = choisir_suivant(uc) {
        basculer(uc, vers, None, false);
    }
}

#[cfg(test)]
mod tests_condition {
    use super::{fil_vide, issue_d_une_attente_de_condition, reveiller_sur_condition, reveiller_sur_semaphore, ATTENTE_COND, ATTENTE_SEM, DELAI_DEPASSE, EINTR};

    #[test]
    fn une_attente_de_condition_se_reveille_ou_expire() {
        assert_eq!(issue_d_une_attente_de_condition(true, true), EINTR);
        assert_eq!(issue_d_une_attente_de_condition(true, false), EINTR);
        assert_eq!(issue_d_une_attente_de_condition(false, true), DELAI_DEPASSE);
    }

    #[test]
    fn signal_et_diffusion_reveillent_les_fils_sur_leur_condition() {
        let mut a = fil_vide(0x1000, false);
        a.bloque = Some(ATTENTE_COND | 0x55);
        let mut b = fil_vide(0x2000, false);
        b.bloque = Some(ATTENTE_COND | 0x55);
        let mut c = fil_vide(0x3000, false);
        c.bloque = Some(ATTENTE_COND | 0x99);
        let mut fils = vec![a, b, c];
        assert_eq!(reveiller_sur_condition(&mut fils, 0x55, false), 1);
        assert_eq!(fils[0].bloque, None);
        assert_eq!(fils[1].bloque, Some(ATTENTE_COND | 0x55));
        assert_eq!(reveiller_sur_condition(&mut fils, 0x55, true), 1);
        assert_eq!(fils[1].bloque, None);
        assert_eq!(fils[2].bloque, Some(ATTENTE_COND | 0x99));
    }

    #[test]
    fn un_signal_de_semaphore_reveille_le_fil_en_attente() {
        let mut a = fil_vide(0x1000, false);
        a.bloque = Some(ATTENTE_SEM | 0x703);
        let mut b = fil_vide(0x2000, false);
        b.bloque = Some(ATTENTE_SEM | 0x703);
        let mut fils = vec![a, b];
        assert_eq!(reveiller_sur_semaphore(&mut fils, 0x703, false), Some(0));
        assert_eq!(fils[0].bloque, None);
        assert_eq!(fils[1].bloque, Some(ATTENTE_SEM | 0x703));
        assert_eq!(reveiller_sur_semaphore(&mut fils, 0x703, true), Some(1));
        assert_eq!(fils[1].bloque, None);
    }
}

const ATTENTE_MACH: u64 = 1 << 63;
const ATTENTE_SYNC: u64 = 1 << 62;
const ATTENTE_COND: u64 = 1 << 61;
const ATTENTE_SEM: u64 = 1 << 60;

fn mot(uc: &Nu<'_>, adresse: u64, taille: usize) -> u64 {
    let mut b = [0u8; 8];
    uc.mem_read(adresse, &mut b[..taille]).ok();
    u64::from_le_bytes(b)
}

pub fn sonner_les_minuteries(uc: &mut Nu<'_>) {
    let maintenant = uc.get_data().ticks;
    if uc.get_data_mut().ports.sonner(maintenant) {
        reveiller_les_receptions(uc);
    }
}

fn reveiller_les_receptions(uc: &mut Nu<'_>) {
    let ports = &uc.get_data().ports;
    let prets: Vec<bool> = uc
        .get_data()
        .fils
        .iter()
        .map(|f| f.bloque.is_some_and(|a| a & ATTENTE_MACH != 0 && ports.a_un_message((a & 0xffff_ffff) as u32)))
        .collect();
    for (f, pret) in uc.get_data_mut().fils.iter_mut().zip(prets) {
        if pret {
            f.bloque = None;
        }
    }
}

fn poster_mach(uc: &mut Nu<'_>, arguments: &[u64; 8]) -> bool {
    let [donnees, options, bits_taille, ports, bon_id, ..] = *arguments;
    let destination = ports as u32;
    if !uc.get_data().ports.est_local(destination) {
        return false;
    }
    let source = if options & MACH_VECTEUR != 0 { mot(uc, donnees, 8) } else { donnees };
    let taille = ((bits_taille >> 32) as usize).clamp(24, 4096);
    let mut message = vec![0u8; taille];
    uc.mem_read(source, &mut message).ok();
    let entete = crate::ports::entete_recu(bits_taille as u32, taille as u32, (ports >> 32) as u32, destination, bon_id as u32, (bon_id >> 32) as u32);
    message[..24].copy_from_slice(&entete);
    uc.get_data_mut().ports.poster(destination, message);
    reveiller_les_receptions(uc);
    true
}

fn livrer_mach(uc: &mut Nu<'_>, arguments: &[u64; 8], message: &[u8]) -> u64 {
    let [donnees, options, _, _, _, _, taille_reception, _] = *arguments;
    let (tampon, capacite) = if options & MACH_VECTEUR != 0 {
        let reception = mot(uc, donnees + 8, 8);
        (if reception != 0 { reception } else { mot(uc, donnees, 8) }, mot(uc, donnees + 20, 4) as usize)
    } else {
        (donnees, taille_reception as u32 as usize)
    };
    if capacite < message.len() + 8 {
        return MACH_RCV_TROP_GRAND;
    }
    let remorque = (capacite - message.len()).min(68);
    let mut fin = vec![0u8; remorque];
    fin[4..8].copy_from_slice(&(remorque as u32).to_le_bytes());
    uc.mem_write(tampon, message).ok();
    uc.mem_write(tampon + message.len() as u64, &fin).ok();
    0
}

pub fn mach_msg2(uc: &mut Nu<'_>) {
    let mut arguments = [0u64; 8];
    for (v, r) in arguments.iter_mut().zip(REGISTRES) {
        *v = uc.reg_read(r).unwrap_or(0);
    }
    let options = arguments[1];
    if options & MACH_ENVOI != 0 {
        if !poster_mach(uc, &arguments) {
            let r = crate::mig::msg2(uc, arguments[0]);
            crate::kernel::done(uc, r);
            return;
        }
        if options & MACH_RECEPTION == 0 {
            crate::kernel::done(uc, 0);
            return;
        }
    }
    if options & MACH_RECEPTION == 0 {
        crate::kernel::done(uc, 0);
        return;
    }
    sonner_les_minuteries(uc);
    let nom = (arguments[5] >> 32) as u32;
    if let Some((_, message)) = uc.get_data_mut().ports.prendre(nom) {
        let r = livrer_mach(uc, &arguments, &message);
        crate::kernel::done(uc, r);
        return;
    }
    let a_delai = options & MACH_DELAI != 0;
    let delai_ms = arguments[7] as u32;
    if a_delai && delai_ms == 0 {
        crate::kernel::done(uc, MACH_RCV_DELAI);
        initialiser_fils(uc);
        if let Some(vers) = choisir_suivant(uc) {
            basculer(uc, vers, None, false);
        }
        return;
    }
    initialiser_fils(uc);
    let Some(vers) = choisir_suivant(uc) else {
        if a_delai {
            crate::kernel::done(uc, MACH_RCV_DELAI);
            return;
        }
        let minuteries = uc.get_data().ports.minuteries_armees();
        println!("[repos] tous les fils attendent (port {nom:#x}, {minuteries} minuterie(s) armée(s))");
        uc.get_data_mut().au_repos = true;
        uc.emu_stop().ok();
        return;
    };
    let pc = uc.reg_read(R::PC).unwrap_or(0);
    uc.reg_write(R::PC, pc - 4).ok();
    basculer(uc, vers, Some(ATTENTE_MACH | u64::from(nom)), false);
}

pub fn ulock_wake(uc: &mut Nu<'_>) -> bool {
    let (op, adresse) = (uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X1).unwrap_or(0));
    let tous = op & 0x100 != 0;
    let mut reveilles = 0;
    for f in uc.get_data_mut().fils.iter_mut() {
        if f.bloque == Some(adresse) && !f.fini {
            f.bloque = None;
            reveilles += 1;
            if !tous {
                break;
            }
        }
    }
    if uc.get_data().log {
        eprintln!("[ulock] fil {} réveille {adresse:#x} : {reveilles}", uc.get_data().courant);
    }
    crate::kernel::done(uc, if reveilles > 0 { 0 } else { (-2i64) as u64 });
    if reveilles > 0 && uc.get_data().courant != 0 && uc.get_data().fils.first().is_some_and(|f| !f.fini && f.bloque.is_none()) {
        basculer(uc, 0, None, false);
    }
    true
}

fn decrire_attente(uc: &mut Nu<'_>, fil: usize) {
    let Some(f) = uc.get_data().fils.get(fil) else { return };
    let (cadre, adresses) = (f.regs[29], [f.pc, f.regs[30]]);
    decrire_pile(uc, &adresses, cadre);
}

fn decrire_pile(uc: &mut Nu<'_>, debut: &[u64], mut cadre: u64) {
    let mut adresses = debut.to_vec();
    for _ in 0..24 {
        let mut paire = [0u8; 16];
        if cadre == 0 || uc.mem_read(cadre, &mut paire).is_err() {
            break;
        }
        cadre = u64::from_le_bytes(paire[..8].try_into().unwrap_or_default());
        adresses.push(u64::from_le_bytes(paire[8..].try_into().unwrap_or_default()) & 0x7f_ffff_ffff);
    }
    for a in adresses {
        println!("  [pile-appel] {a:#x} {}", uc.get_data().cache.symbolicate(a).unwrap_or_default());
    }
}

fn fin_de_fil(uc: &mut Nu<'_>) -> Option<u64> {
    initialiser_fils(uc);
    reprendre_boucle(uc);
    sonner_les_minuteries(uc);
    let Some(vers) = choisir_suivant(uc) else {
        let attentes: Vec<String> = uc.get_data().fils.iter().enumerate().filter(|(_, f)| !f.fini).map(|(i, f)| format!("{i}:{:#x}@{:#x}", f.bloque.unwrap_or(0), f.pc)).collect();
        println!("[repos] plus aucun fil exécutable ({})", attentes.join(" "));
        let bloque_mach = uc.get_data().fils.first().is_some_and(|f| f.bloque.is_some_and(|a| a & ATTENTE_MACH != 0));
        uc.get_data_mut().au_repos = bloque_mach;
        if !bloque_mach {
            decrire_attente(uc, 0);
        }
        if std::env::var_os("IPART_NATIVE_ATTENTES").is_some() {
            let bloques: Vec<(usize, u64)> = uc.get_data().fils.iter().enumerate().filter_map(|(i, f)| f.bloque.filter(|_| !f.fini && i != 0).map(|b| (i, b))).collect();
            for (i, attente) in bloques {
                println!("[attente] fil {i} sur {attente:#x}");
                decrire_attente(uc, i);
            }
        }
        uc.emu_stop().ok();
        return None;
    };
    basculer(uc, vers, None, true);
    uc.reg_read(R::PC).ok()
}

pub fn revenir_au_principal(uc: &mut Nu<'_>) {
    if uc.get_data().courant != 0 {
        reprendre_principal(uc);
    }
}

pub fn reprendre_principal(uc: &mut Nu<'_>) {
    if uc.get_data().fils.is_empty() {
        return;
    }
    let courant = uc.get_data().courant;
    if courant != 0 {
        basculer(uc, 0, None, false);
    }
    uc.get_data_mut().fils[0].bloque = None;
    let sp = uc.reg_read(R::SP).unwrap_or(0);
    uc.reg_write(R::SP, (sp - 0x4000) & !0xf).ok();
}

fn installer_planificateur(uc: &mut Nu<'_>) {
    let stub = STUB_PAGE + 0x800;
    if map_backed(uc, STUB_PAGE, PAGE, Prot::ALL).is_err() {
        uc.mem_protect(STUB_PAGE, PAGE, Prot::ALL).ok();
    }
    let idx = uc.get_data().handlers.len();
    uc.get_data_mut().handlers.push(("fin-de-fil".into(), fin_de_fil));
    uc.mem_write(stub, &(0xd400_0001u32 | ((0x7000 + idx as u32) << 5)).to_le_bytes()).ok();
    uc.get_data_mut().reprise_stub = stub;
}

fn chaine_invite(uc: &mut Nu<'_>, texte: &str) -> u64 {
    let p = heap_alloc(uc, texte.len() as u64 + 1);
    uc.mem_write(p, texte.as_bytes()).ok();
    uc.mem_write(p + texte.len() as u64, &[0]).ok();
    p
}

pub fn dyld_chemin_image(uc: &mut Nu<'_>) -> Option<u64> {
    let a = uc.reg_read(R::X0).unwrap_or(0) & 0x0000_007f_ffff_ffff;
    let r = match image_contenant(uc, a) {
        Some((chemin, _)) => chaine_invite(uc, &chemin),
        None => 0,
    };
    if uc.get_data().log {
        eprintln!("[dyld] image_path_containing {a:#x} -> {r:#x} {:?}", image_contenant(uc, a).map(|x| x.0));
    }
    ret_const(uc, r)
}

pub fn dyld_en_tete_image(uc: &mut Nu<'_>) -> Option<u64> {
    let a = uc.reg_read(R::X0).unwrap_or(0) & 0x0000_007f_ffff_ffff;
    let r = image_contenant(uc, a).map_or(0, |(_, base)| base);
    ret_const(uc, r)
}

pub fn dladdr_nu(uc: &mut Nu<'_>) -> Option<u64> {
    let (a, info) = (uc.reg_read(R::X0).unwrap_or(0) & 0x0000_007f_ffff_ffff, uc.reg_read(R::X1).unwrap_or(0));
    let Some((chemin, base)) = image_contenant(uc, a) else { return ret_const(uc, 0) };
    let nom = uc.get_data().cache.export_near(a);
    let (fname, sname) = (chaine_invite(uc, &chemin), nom.as_ref().map_or(0, |n| chaine_invite(uc, n.split('+').next().unwrap_or(""))));
    let mut out = [0u8; 32];
    out[..8].copy_from_slice(&fname.to_le_bytes());
    out[8..16].copy_from_slice(&base.to_le_bytes());
    out[16..24].copy_from_slice(&sname.to_le_bytes());
    uc.mem_write(info, &out).ok();
    ret_const(uc, 1)
}

pub fn sections_unwind(uc: &mut Nu<'_>) -> Option<u64> {
    let (a, info) = (uc.reg_read(R::X0).unwrap_or(0) & 0x0000_007f_ffff_ffff, uc.reg_read(R::X1).unwrap_or(0));
    let Some((_, base)) = image_contenant(uc, a) else { return ret_const(uc, 0) };
    let est_exe = uc.get_data().exe.as_ref().is_some_and(|e| e.mh == base);
    let tete = if est_exe {
        let mut b = vec![0u8; 0x4000];
        if uc.mem_read(base, &mut b).is_err() {
            return ret_const(uc, 0);
        }
        b
    } else {
        match uc.get_data().cache.read_range(base, 0x4000) {
            Ok(b) => b,
            Err(_) => return ret_const(uc, 0),
        }
    };
    let Ok(m) = macho::MachO::parse(&tete) else { return ret_const(uc, 0) };
    let texte = m.segments.iter().find(|g| g.name == "__TEXT").map_or(base, |g| g.vmaddr);
    let glissement = base.wrapping_sub(texte);
    let section = |nom: &str| {
        m.segments.iter().flat_map(|g| g.sections.iter()).find(|x| x.segname == "__TEXT" && x.sectname == nom).map(|x| (x.addr.wrapping_add(glissement), x.size))
    };
    let (eh, unw) = (section("__eh_frame").unwrap_or((0, 0)), section("__unwind_info").unwrap_or((0, 0)));
    let mut out = [0u8; 40];
    for (i, v) in [base, eh.0, eh.1, unw.0, unw.1].iter().enumerate() {
        out[i * 8..i * 8 + 8].copy_from_slice(&v.to_le_bytes());
    }
    uc.mem_write(info, &out).ok();
    ret_const(uc, 1)
}

pub fn install_dyld(uc: &mut Nu<'_>) {
    let lib = "/usr/lib/system/libdyld.dylib";
    let specific: [(&str, fn(&mut Nu<'_>) -> Option<u64>); 25] = [
        ("__dyld_find_unwind_sections", sections_unwind),
        ("_dyld_image_path_containing_address", dyld_chemin_image),
        ("_dyld_image_header_containing_address", dyld_en_tete_image),
        ("_dladdr", dladdr_nu),
        ("__dyld_objc_class_count", nombre_de_classes),
        ("__dyld_for_each_objc_class", |uc| for_each_objc(uc, 0)),
        ("__dyld_for_each_objc_protocol", |uc| for_each_objc(uc, 1)),
        ("__dyld_get_objc_selector", objc_selector),
        ("__dyld_image_count", dyld_image_count),
        ("__dyld_get_image_header", dyld_get_image_header),
        ("__dyld_get_image_name", dyld_get_image_name),
        ("__dyld_get_image_vmaddr_slide", |uc| ret_const(uc, 0)),
        ("__NSGetExecutablePath", |uc| {
            let (buf, size_p) = (uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X1).unwrap_or(0));
            let mut octets = if uc.get_data().exe_guest.is_empty() { b"/private/var/containers/Bundle/Application/native/native.app/native".to_vec() } else { uc.get_data().exe_guest.clone().into_bytes() };
            octets.push(0);
            let path = octets.as_slice();
            let mut cap = [0u8; 4];
            uc.mem_read(size_p, &mut cap).ok();
            uc.mem_write(size_p, &(path.len() as u32).to_le_bytes()).ok();
            if (u32::from_le_bytes(cap) as usize) < path.len() { return ret_const(uc, u64::MAX); }
            uc.mem_write(buf, path).ok();
            ret_const(uc, 0)
        }),
        ("_dyld_get_active_platform", |uc| ret_const(uc, 2)),
        ("_dyld_program_sdk_at_least", |uc| {
            let demande = uc.reg_read(R::X0).unwrap_or(0);
            let v = sdk_atteint(construction_programme(uc), demande);
            ret_const(uc, v.into())
        }),
        ("_dyld_get_program_sdk_version", |uc| {
            let v = construction_programme(uc).1;
            ret_const(uc, v.into())
        }),
        ("_dyld_get_program_sdk_version_token", |uc| {
            let v = jeton_programme(uc);
            ret_const(uc, v)
        }),
        ("_dyld_version_token_at_least", |uc| {
            let (jeton, demande) = (uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X1).unwrap_or(0));
            let v = sdk_atteint((jeton as u32, (jeton >> 32) as u32), demande);
            ret_const(uc, v.into())
        }),
        ("_dyld_get_base_platform", |uc| ret_const(uc, 2)),
        ("__dyld_lookup_section_info", lookup_section_info),
        ("__dyld_get_shared_cache_range", |uc| {
            let len_p = uc.reg_read(R::X0).unwrap_or(0);
            let c = &uc.get_data().cache;
            let (base, end) = (c.base(), c.mappings.iter().map(|m| m.addr + m.size).max().unwrap_or(0));
            if len_p != 0 { uc.mem_write(len_p, &(end - base).to_le_bytes()).ok(); }
            ret_const(uc, base)
        }),
        ("__dyld_for_objc_header_opt_ro", |uc| { let a = objc_opt_field(uc, 8); ret_const(uc, a) }),
        ("__dyld_for_objc_header_opt_rw", |uc| { let a = objc_opt_field(uc, 16); ret_const(uc, a) }),
        ("__dyld_get_prog_image_header", |uc| {
            let a = uc.get_data().prog_header;
            let a = if a != 0 { a } else {
                let a = heap_alloc(uc, 64);
                let mut h = [0u8; 32];
                h[..4].copy_from_slice(&0xfeed_facfu32.to_le_bytes());
                h[4..8].copy_from_slice(&0x0100_000cu32.to_le_bytes());
                h[12..16].copy_from_slice(&2u32.to_le_bytes());
                uc.mem_write(a, &h).ok();
                uc.get_data_mut().prog_header = a;
                a
            };
            ret_const(uc, a)
        }),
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

fn rd64(uc: &Nu<'_>, a: u64) -> u64 {
    let mut b = [0u8; 8];
    uc.mem_read(a, &mut b).ok();
    u64::from_le_bytes(b)
}

fn rd_str(uc: &Nu<'_>, a: u64) -> String {
    let mut buf = [0u8; 80];
    let n = if uc.mem_read(a, &mut buf).is_ok() {
        80
    } else if let Ok(v) = uc.get_data().cache.read_range(a, 80) {
        buf.copy_from_slice(&v);
        80
    } else {
        0
    };
    let end = buf[..n].iter().position(|&c| c == 0).unwrap_or(n);
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

pub fn dump_instance(uc: &Nu<'_>, inst: u64) {
    let sel_base = {
        let c = &uc.get_data().cache;
        let h = objc_opt_header(uc);
        let o = c.read_range(h + 48, 8).map(|b| u64::from_le_bytes(b[..8].try_into().unwrap())).unwrap_or(0);
        c.base() + o
    };
    let rw_tab = objc_opt_field(uc, 16);
    let words: Vec<String> = (0..6).map(|i| format!("{:#x}", rd64(uc, rw_tab + 8 + i * 8))).collect();
    eprintln!("[obj] HeaderInfoRW@{rw_tab:#x} entrées 0..6: {}", words.join(" "));
    let mut cls = rd64(uc, inst) & 0x7f_ffff_fff8;
    eprintln!("[obj] instance={inst:#x} isa-brut={:#x} selbase={sel_base:#x}", rd64(uc, inst));
    for _ in 0..6 {
        if cls == 0 { break; }
        let bits = rd64(uc, cls + 32);
        let rw = bits & 0x7f_ffff_fff8;
        let rwx = rd64(uc, rw + 8);
        let ro = if rwx & 1 == 1 { rd64(uc, (rwx & !1) + 0) & 0x7f_ffff_ffff } else { rwx & 0x7f_ffff_ffff };
        let name = rd_str(uc, rd64(uc, ro + 24) & 0x7f_ffff_ffff);
        let ml = rd64(uc, ro + 32) & 0x7f_ffff_ffff;
        let mut b = [0u8; 8];
        uc.mem_read(ml, &mut b).ok();
        let (ef, cnt) = (u32::from_le_bytes(b[..4].try_into().unwrap()), u32::from_le_bytes(b[4..].try_into().unwrap()));
        eprintln!("[obj] cls={cls:#x} bits={bits:#x} rw.flags={:#x} rwx={rwx:#x} ro={ro:#x} nom={name:?} méthodes@{ml:#x} entsize/flags={ef:#x} n={cnt}", rd64(uc, rw) & 0xffff_ffff);
        if ml != 0 && cnt < 400 {
            for i in 0..cnt as u64 {
                let (e, small) = if ef & 0x8000_0000 != 0 { (ml + 8 + i * 12, true) } else { (ml + 8 + i * 24, false) };
                let sel = if small {
                    let mut w = [0u8; 4];
                    uc.mem_read(e, &mut w).ok();
                    let off = i32::from_le_bytes(w) as i64;
                    let a = if ef & 0x4000_0000 != 0 { sel_base.wrapping_add(off as u64) } else { rd64(uc, e.wrapping_add(off as u64)) & 0x7f_ffff_ffff };
                    rd_str(uc, a)
                } else {
                    rd_str(uc, rd64(uc, e) & 0x7f_ffff_ffff)
                };
                if sel.contains("dealloc") || cnt < 12 { eprintln!("[obj]   méthode {i}: {sel:?}"); }
            }
        }
        if rwx & 1 == 1 {
            let ext = rwx & !1;
            let w: Vec<String> = (0..6).map(|i| format!("{:#x}", rd64(uc, ext + i * 8))).collect();
            eprintln!("[obj]   rw_ext {ext:#x}: {}", w.join(" "));
            let arr = rd64(uc, ext + 8);
            let lists: Vec<u64> = if arr & 1 == 1 {
                let a = arr & !1;
                let n = rd64(uc, a) & 0xffff_ffff;
                eprintln!("[obj]   tableau {a:#x}: {:#x} {:#x} {:#x} {:#x}", rd64(uc, a), rd64(uc, a + 8), rd64(uc, a + 16), rd64(uc, a + 24));
                (0..n).map(|i| rd64(uc, a + 8 + i * 8)).collect()
            } else if arr != 0 { vec![arr] } else { vec![] };
            for l in lists {
                let l = l & 0x7f_ffff_ffff & !3;
                let mut h = [0u8; 8];
                uc.mem_read(l, &mut h).ok();
                let (ef, n) = (u32::from_le_bytes(h[..4].try_into().unwrap()), u32::from_le_bytes(h[4..].try_into().unwrap()));
                eprintln!("[obj]   liste {l:#x} ef={ef:#x} n={n}");
                for i in 0..n.min(80) as u64 {
                    if ef & 0x8000_0000 != 0 {
                        let mut w = [0u8; 4];
                        uc.mem_read(l + 8 + i * 12, &mut w).ok();
                        let off = i32::from_le_bytes(w) as i64;
                        let a = if ef & 0x4000_0000 != 0 { sel_base.wrapping_add(off as u64) } else { rd64(uc, (l + 8 + i * 12).wrapping_add(off as u64)) & 0x7f_ffff_ffff };
                        let nm = rd_str(uc, a);
                        if nm.contains("dealloc") { eprintln!("[obj]     {i}: {nm:?} sel={a:#x}"); }
                    }
                }
            }
        }
        cls = rd64(uc, cls + 8) & 0x7f_ffff_fff8;
    }
}

fn sym_of(c: &Cache, a: u64) -> Option<String> {
    c.symbolicate(a).or_else(|| c.export_near(a))
}

pub fn print_stack(uc: &mut Nu) {
    let mut fp = uc.reg_read(R::X29).unwrap_or(0);
    for _ in 0..14 {
        let mut fr = [0u8; 16];
        if fp == 0 || uc.mem_read(fp, &mut fr).is_err() { break; }
        let ret = u64::from_le_bytes(fr[8..16].try_into().unwrap());
        eprintln!("  [pile] {ret:#x} {:?}", sym_of(&uc.get_data().cache, ret));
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

#[cfg(test)]
mod tests_versions {
    use super::version_dylib;

    fn entete(commandes: &[(u32, &str, u32)]) -> Vec<u8> {
        let mut corps = vec![];
        for (cmd, chemin, version) in commandes {
            let taille = (24 + chemin.len() + 1).next_multiple_of(8);
            let mut c = vec![0u8; taille];
            c[0..4].copy_from_slice(&cmd.to_le_bytes());
            c[4..8].copy_from_slice(&(taille as u32).to_le_bytes());
            c[8..12].copy_from_slice(&24u32.to_le_bytes());
            c[16..20].copy_from_slice(&version.to_le_bytes());
            c[24..24 + chemin.len()].copy_from_slice(chemin.as_bytes());
            corps.extend_from_slice(&c);
        }
        let mut h = vec![0u8; 32];
        h[16..20].copy_from_slice(&(commandes.len() as u32).to_le_bytes());
        h.extend_from_slice(&corps);
        h
    }

    #[test]
    fn trouve_la_version_d_une_dependance_par_son_nom_court() {
        let h = entete(&[(0xc, "/usr/lib/libSystem.B.dylib", 0x4e0100), (0xc, "/System/Library/Frameworks/UIKit.framework/UIKit", 0x1234_5678)]);
        assert_eq!(version_dylib(&h, "UIKit", false), 0x1234_5678);
        assert_eq!(version_dylib(&h, "System", false), 0x4e0100);
    }

    #[test]
    fn renvoie_moins_un_quand_la_bibliotheque_est_absente() {
        let h = entete(&[(0xc, "/usr/lib/libSystem.B.dylib", 1)]);
        assert_eq!(version_dylib(&h, "UIKit", false), u32::MAX);
    }

    #[test]
    fn distingue_l_identifiant_des_dependances() {
        let h = entete(&[(0xd, "/System/Library/Frameworks/UIKit.framework/UIKit", 7), (0xc, "/System/Library/Frameworks/Foundation.framework/Foundation", 9)]);
        assert_eq!(version_dylib(&h, "UIKit", true), 7);
        assert_eq!(version_dylib(&h, "UIKit", false), u32::MAX);
        assert_eq!(version_dylib(&h, "Foundation", false), 9);
    }
}

#[cfg(test)]
mod tests_conteneurs {
    use super::chemin_groupe;

    #[test]
    fn chemin_stable_et_distinct() {
        let a = chemin_groupe("/r", "group.com.apple.notes");
        assert_eq!(a, chemin_groupe("/r", "group.com.apple.notes"));
        assert_ne!(a, chemin_groupe("/r", "group.com.apple.autre"));
        assert!(a.starts_with("/r/") && a.len() == 3 + 36);
    }
}

#[cfg(test)]
mod tests_fils {
    use super::*;

    #[test]
    fn la_structure_copiee_garde_une_signature_valide() {
        let (ancien_tsd, tsd, cle) = (0x1_0000u64, 0x9_0000u64, 0x5a5a_1234u64);
        let mut c = vec![0u8; PTHREAD_TAILLE];
        c[..8].copy_from_slice(&(cle ^ (ancien_tsd - PTHREAD_TSD)).to_le_bytes());
        let soi = PTHREAD_TSD as usize;
        c[soi..soi + 8].copy_from_slice(&(ancien_tsd - PTHREAD_TSD).to_le_bytes());
        let case = |slot: usize| soi + slot * 8;
        c[case(43)..case(43) + 8].copy_from_slice(&7u64.to_le_bytes());
        structure_de_fil(&mut c, ancien_tsd, tsd, 0x100);
        assert_eq!(c[case(43)..case(43) + 8], [0; 8]);
        assert_eq!(u64::from_le_bytes(c[..8].try_into().unwrap()) ^ cle, tsd - PTHREAD_TSD);
        assert_eq!(u64::from_le_bytes(c[soi..soi + 8].try_into().unwrap()), tsd - PTHREAD_TSD);
    }

    #[test]
    fn les_emplacements_des_fils_termines_sont_reutilises() {
        let mut fils = vec![fil_vide(TSD_BASE, false), fil_vide(0x1000, true), fil_vide(0x2000, false)];
        assert_eq!(fils_actifs(&fils), 2);
        let idx = placer_fil(&mut fils, fil_vide(0x3000, false));
        assert_eq!(idx, 1);
        assert_eq!(fils.len(), 3);
        assert_eq!(fils[1].tsd, 0x3000);
        assert_eq!(fils_actifs(&fils), 3);
        let idx2 = placer_fil(&mut fils, fil_vide(0x4000, false));
        assert_eq!(idx2, 3);
        assert_eq!(fils.len(), 4);
    }

    #[test]
    fn le_fil_principal_cede_aux_fils_prets() {
        let mut attente = fil_vide(0x1000, false);
        attente.bloque = Some(0x1234);
        let fils = vec![fil_vide(TSD_BASE, false), fil_vide(0x2000, true), attente, fil_vide(0x3000, false)];
        assert_eq!(fil_suivant_pret(&fils, 0), Some(3));
        assert_eq!(fil_suivant_pret(&fils, 3), Some(0));
    }

    #[test]
    fn les_drapeaux_de_demarrage_bsd_activent_le_bit_noyau_et_retirent_le_bit_interdit() {
        let fl = drapeaux_demarrage_fil(PTHREAD_START_CUSTOM | PTHREAD_START_INTERDIT);
        assert_ne!(fl & PTHREAD_START_NOYAU, 0);
        assert_eq!(fl & PTHREAD_START_INTERDIT, 0);
        assert_ne!(fl & PTHREAD_START_CUSTOM, 0);
    }
}

#[cfg(test)]
mod tests_sdk {
    use super::*;

    #[test]
    fn le_sdk_est_compare_par_plateforme_et_par_annee() {
        let programme = (2u32, 0x001b_0000u32);
        assert!(sdk_atteint(programme, 2 | 0x0008_0000u64 << 32));
        assert!(!sdk_atteint(programme, 2 | 0x001c_0000u64 << 32));
        assert!(!sdk_atteint(programme, 1 | 0x0008_0000u64 << 32));
        assert!(sdk_atteint(programme, u64::from(ENSEMBLE_DE_VERSIONS) | 0x07ea_0901u64 << 32));
        assert!(!sdk_atteint(programme, u64::from(ENSEMBLE_DE_VERSIONS) | 0x07eb_0901u64 << 32));
    }

    #[test]
    fn la_commande_de_construction_est_lue_dans_l_entete() {
        let mut e = vec![0u8; 64];
        for (o, v) in [(16, 1u32), (32, LC_BUILD_VERSION), (36, 24), (40, 2), (44, 0x000f_0000), (48, 0x001b_0000)] {
            e[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
        assert_eq!(version_de_construction(&e), Some((2, 0x001b_0000)));
    }
}

#[cfg(test)]
mod tests_conteneur {
    use super::{reponse_conteneur, CONTENEUR_DE_L_APP};
    use crate::kernel::PID_DE_L_APP;

    #[test]
    fn seul_le_processus_de_l_app_a_un_conteneur() {
        let reponse = reponse_conteneur(PID_DE_L_APP, 1024).expect("conteneur");
        assert_eq!(reponse.len(), CONTENEUR_DE_L_APP.len() + 1);
        assert_eq!(reponse.last(), Some(&0));
        assert!(reponse_conteneur(PID_DE_L_APP + 1, 1024).is_none());
        assert!(reponse_conteneur(PID_DE_L_APP, 8).is_none());
    }
}

#[cfg(test)]
mod tests_infos_dyld {
    use super::InfosDyld;

    #[test]
    fn la_structure_suit_la_disposition_de_dyld_images() {
        let o = InfosDyld { nombre: 3, tableau: 0x1000, executable: 0x2000, soi_meme: 0x3000, base_du_cache: 0x1_8000_0000, uuid_du_cache: [7; 16] }.octets();
        assert_eq!(u32::from_le_bytes(o[4..8].try_into().unwrap()), 3);
        assert_eq!(u64::from_le_bytes(o[8..16].try_into().unwrap()), 0x1000);
        assert_eq!(u64::from_le_bytes(o[104..112].try_into().unwrap()), 0x3000);
        assert_eq!(u64::from_le_bytes(o[176..184].try_into().unwrap()), 0x1_8000_0000);
        assert_eq!(o[160..176], [7; 16]);
    }
}

#[cfg(test)]
mod tests_chargement {
    use super::images_a_charger;

    #[test]
    fn seules_les_images_absentes_sont_chargees_dans_l_ordre_des_dependances() {
        assert_eq!(images_a_charger(&[3, 1, 2, 4], &[1, 4]), vec![3, 2]);
        assert!(images_a_charger(&[1], &[1]).is_empty());
    }
}

#[cfg(test)]
mod tests_reponse_xpc {
    use super::code_d_appel_de_reponse;

    #[test]
    fn l_appel_charge_l_erreur_placee_apres_les_instructions() {
        let code = code_d_appel_de_reponse(0x1122_3344_5566_7788);
        let premier = u32::from_le_bytes(code[0..4].try_into().unwrap());
        let decalage = ((premier >> 5) & 0x7_ffff) as usize * 4;
        assert_eq!(premier & 0x1f, 1);
        assert_eq!(u64::from_le_bytes(code[decalage..decalage + 8].try_into().unwrap()), 0x1122_3344_5566_7788);
    }
}

#[cfg(test)]
mod tests_attentes_temporisees {
    use super::*;

    fn dormeur(cond: u64, echeance: u64) -> Fil {
        let mut f = fil_vide(0, false);
        f.bloque = Some(ATTENTE_COND | cond);
        f.echeance = Some(echeance);
        f
    }

    #[test]
    fn le_dormeur_a_l_echeance_la_plus_proche_est_reveille() {
        let fils = [fil_vide(0, false), dormeur(1, 500), dormeur(2, 200)];
        assert_eq!(dormeur_le_plus_proche(&fils, 0), Some(2));
    }

    #[test]
    fn personne_n_est_reveille_quand_le_principal_attend_un_evenement() {
        let mut principal = fil_vide(0, false);
        principal.bloque = Some(ATTENTE_MACH | 7);
        let fils = [principal, dormeur(1, 500)];
        assert_eq!(dormeur_le_plus_proche(&fils, 1), None);
    }

    #[test]
    fn l_echeance_ajoute_le_delai_au_temps_virtuel() {
        assert_eq!(echeance_d_une_attente(10, 2, 500_000_000), 10 + 60_000_000);
    }
}
