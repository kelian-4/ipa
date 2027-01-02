use crate::hle::{self, Action};
use macho::{Fixup, MachO};
use std::collections::HashMap;
use unicorn_engine::{Arch, Mode, Prot, RegisterARM64 as R, Unicorn};

const PAGE: u64 = 0x4000;
pub const STACK_TOP: u64 = 0x1_6f00_0000;
const STACK_SIZE: u64 = 0x80_0000;
const TLS_BASE: u64 = 0x1_7000_0000;
pub const STUB_BASE: u64 = 0x2_0000_0000;
const DATA_BASE: u64 = 0x2_1000_0000;
const HEAP_BASE: u64 = 0x3_0000_0000;
const HEAP_SIZE: u64 = 0x4000_0000;
const MARK: u64 = 0x7fff;

#[derive(Default, Clone)]
pub struct AppState { pub meta: u64, pub wt: u64, pub self_buf: u64, pub ret_buf: u64, pub content_fn: u64, pub content_ctx: u64, pub content_meta: u64, pub root_buf: u64 }

#[derive(Default, Clone, Copy)]
pub struct TlsTemplate { pub start: u64, pub data_addr: u64, pub data_size: u64, pub total: u64, pub block: u64 }

fn tls_template(m: &MachO) -> TlsTemplate {
    let secs: Vec<&macho::Section> = m.segments.iter().flat_map(|s| s.sections.iter()).filter(|x| x.sectname == "__thread_data" || x.sectname == "__thread_bss").collect();
    let Some(start) = secs.iter().map(|x| x.addr).min() else { return TlsTemplate::default() };
    let end = secs.iter().map(|x| x.addr + x.size).max().unwrap_or(start);
    let data = secs.iter().find(|x| x.sectname == "__thread_data");
    TlsTemplate { start, data_addr: data.map(|d| d.addr).unwrap_or(0), data_size: data.map(|d| d.size).unwrap_or(0), total: end - start, block: 0 }
}

pub struct Host {
    pub onglet: usize,
    pub data_names: HashMap<u64, String>,
    pub images: Vec<crate::deroulement::Image>,
    pub exceptions: HashMap<u64, u64>,
    pub reseau: crate::urlsession::Reseau,
    pub ajustees: HashMap<u64, u64>,
    pub erreurs_en_cours: Vec<(u64, u64)>,
    pub animations_figees: bool,
    pub stub_by_name: HashMap<String, u64>,
    pub metas: HashMap<u64, u64>,
    pub gmetas: HashMap<String, u64>,
    pub layouts: HashMap<u64, (u64, u64)>,
    pub wtables: HashMap<u64, Vec<(String, u64)>>,
    pub app: AppState,
    pub app_range: (u64, u64),
    pub swiftui_calls: Vec<String>,
    pub cont_slot: u64,
    pub cur_name: String,
    pub cont_ctx: u64,
    pub state_objects: HashMap<(u64, u64), u64>,
    pub objc: crate::objc::Objc,
    pub view_stack: Vec<(u64, u64, usize)>,
    pub foreach_q: Vec<(u64, u64, u64, u64)>,
    pub foreach_done: Vec<(u64, u64, usize)>,
    pub view_log: Vec<String>,
    pub events: Vec<crate::ui::Event>,
    pub timers: Vec<(u64, u64, u64)>,
    pub now_ns: u64,
    pub event_pos: usize,
    pub last_task: u64,
    pub net_out: Vec<String>,
    pub conns: HashMap<u64, crate::conn::Conn>,
    pub nw_params: HashMap<u64, (bool, bool)>,
    pub nw_stacks: HashMap<u64, u64>,
    pub nw_state_meta: u64,
    pub nw_endpoint_meta: u64,
    pub saved22: Vec<u64>,
    pub ret_stub: u64,
    pub typed: std::collections::HashMap<(u64, String), String>,
    pub ui_items: Vec<(usize, crate::ui::UiItem)>,
    pub gctx: Vec<u64>,
    pub lazy_stack: Vec<(u64, u64)>,
    pub canary: u64,
    pub interp: String,
    pub state_occ: HashMap<String, u32>,
    pub state_boxes: HashMap<(String, u32, u64), u64>,
    pub appeared: std::collections::HashSet<(u64, u64)>,
    pub appear_occ: HashMap<u64, u64>,
    pub pending_appears: Vec<(u64, u64)>,
    pub tasks_ran: std::collections::HashSet<(u64, u64)>,
    pub task_results: HashMap<u64, u64>,
    pub task_stack: Vec<u64>,
    pub saved_task_regs: Vec<[u64; 11]>,
    pub opaque_eval: Option<(u64, usize, u64, u64)>,
    pub hashers: HashMap<u64, Vec<u8>>,
    pub geo_out: u64,
    pub last_blocks: Vec<u64>,
    pub nodes: HashMap<u64, crate::ui::Node>,
    pub gradients: HashMap<u64, Vec<(f64, String)>>,
    pub canvas_paths: HashMap<u64, crate::ui::FormeCanvas>,
    pub canvas_shadings: HashMap<u64, crate::ui::RemplissageCanvas>,
    pub canvas_filters: HashMap<u64, f64>,
    pub canvas_ctxs: HashMap<u64, (f64, f64, f64, f64, Vec<crate::ui::OpCanvas>)>,
    pub canvas_eval: Option<(u64, usize, f64, f64)>,
    pub canvas_next: u64,
    pub pickers: Vec<(u64, u64, usize)>,
    pub foreach_tags: HashMap<u64, String>,
    pub animations: HashMap<u64, crate::ui::AnimationSpec>,
    pub pile_animations: Vec<Option<crate::ui::AnimationSpec>>,
    pub derniere_animation: Option<crate::ui::AnimationSpec>,
    pub anim_scopes: Vec<Option<crate::ui::AnimationSpec>>,
    pub anim_placeholders: Vec<(u64, u64)>,
    pub anim_body_eval: Option<(u64, u64, u64, u64, u64, usize)>,
    pub anim_etats: HashMap<(&'static str, usize), crate::ui::EtatAnime>,
    pub anim_occ: HashMap<&'static str, usize>,
    pub horloge_anim: f64,
    pub conformances: Vec<(u64, u64, String)>,
    pub gargs: HashMap<u64, Vec<u64>>,
    pub host_meta: u64,
    pub proto_section: (u64, u64),
    pub types_section: (u64, u64),
    pub meta_list: Vec<(u64, String)>,
    pub env_objs: Vec<u64>,
    pub environ: HashMap<String, String>,
    pub tls: TlsTemplate,
    pub uuid_counter: u64,
    pub env_by_type: HashMap<u64, u64>,
    pub storage_records: std::collections::HashSet<u64>,
    pub class_metas: HashMap<u64, u64>,
    pub exit: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub log: Vec<String>,
    pub names: Vec<String>,
    pub handlers: Vec<Option<hle::Handler>>,
    pub heap_next: u64,
    pub sizes: HashMap<u64, u64>,
    pub cont: Vec<(u64, Option<hle::Handler>, u64)>,
    pub flux: crate::flux::Etat,
    pub fils: crate::fils::Fils,
    pub unimpl: HashMap<String, u32>,
    pub trace: bool,
    pub calls: u64,
}

impl Host {
    pub fn a_animations_actives(&self) -> bool {
        self.anim_etats.values().any(|e| e.est_active(self.horloge_anim))
    }

    pub fn memoire_presque_pleine(&self) -> bool {
        self.heap_next >= HEAP_BASE + HEAP_SIZE / 4 * 3
    }
}

impl Default for Host {
    fn default() -> Self {
        Host { flux: Default::default(), fils: Default::default(), images: Vec::new(), exceptions: HashMap::new(), ajustees: HashMap::new(), erreurs_en_cours: Vec::new(), animations_figees: false, reseau: Default::default(), onglet: 0, data_names: HashMap::new(), stub_by_name: HashMap::new(), metas: HashMap::new(), gmetas: HashMap::new(), layouts: HashMap::new(), wtables: HashMap::new(), app: AppState::default(), app_range: (0, 0), swiftui_calls: vec![], cont_slot: 0, cur_name: String::new(), cont_ctx: 0, state_objects: HashMap::new(), objc: Default::default(), view_stack: vec![], foreach_q: vec![], foreach_done: vec![], view_log: vec![], events: vec![], event_pos: 0, last_task: 0, net_out: vec![], conns: HashMap::new(), nw_params: HashMap::new(), nw_stacks: HashMap::new(), nw_state_meta: 0, nw_endpoint_meta: 0, saved22: vec![], ret_stub: 0, typed: HashMap::new(), ui_items: vec![], lazy_stack: vec![], gctx: vec![], canary: 0, interp: String::new(), state_occ: HashMap::new(), state_boxes: HashMap::new(), appeared: Default::default(), appear_occ: HashMap::new(), pending_appears: vec![], tasks_ran: Default::default(), task_results: HashMap::new(), task_stack: vec![], saved_task_regs: vec![], opaque_eval: None, hashers: HashMap::new(), timers: vec![], now_ns: 1_000_000_000_000, geo_out: 0, last_blocks: vec![], nodes: HashMap::new(), gradients: HashMap::new(), canvas_paths: HashMap::new(), canvas_shadings: HashMap::new(), canvas_filters: HashMap::new(), canvas_ctxs: HashMap::new(), canvas_eval: None, canvas_next: 1, pickers: vec![], foreach_tags: HashMap::new(), animations: HashMap::new(), pile_animations: vec![], derniere_animation: None, anim_scopes: vec![], anim_placeholders: vec![], anim_body_eval: None, anim_etats: HashMap::new(), anim_occ: HashMap::new(), horloge_anim: 0.0, conformances: vec![], gargs: HashMap::new(), host_meta: 0, proto_section: (0, 0), types_section: (0, 0), meta_list: Vec::new(), env_objs: Vec::new(), environ: HashMap::new(), tls: TlsTemplate::default(), uuid_counter: 0, env_by_type: HashMap::new(), storage_records: Default::default(), class_metas: HashMap::new(), exit: None, stdout: vec![], stderr: vec![], log: vec![], names: vec![], handlers: vec![], heap_next: HEAP_BASE,
               sizes: HashMap::new(), cont: vec![], unimpl: HashMap::new(), trace: false, calls: 0 }
    }
}

pub fn apply(uc: &mut Unicorn<'_, Host>, act: Action, lr: u64) {
    match act {
        Action::Ret(v) => { uc.reg_write(R::X0, v).ok(); uc.reg_write(R::X17, lr).ok(); }
        Action::Ret2(v, w) => { uc.reg_write(R::X0, v).ok(); uc.reg_write(R::X1, w).ok(); uc.reg_write(R::X17, lr).ok(); }
        Action::Void => { uc.reg_write(R::X17, lr).ok(); }
        Action::Tail(t) => { uc.reg_write(R::X17, t).ok(); }
        Action::Call { target, args, x8, x20, then } => {
            if std::env::var("IPART_CONT").is_ok() { eprintln!("[cont] push lr={lr:#x} target={target:#x} depth={}", uc.get_data_mut().cont.len() + 1); }
            let saved_x20 = uc.reg_read(R::X20).unwrap_or(0);
            uc.get_data_mut().cont.push((lr, then, saved_x20));
            for (i, a) in args.iter().enumerate() { uc.reg_write(R::X0 as i32 + i as i32, *a).ok(); }
            uc.reg_write(R::X8, x8).ok();
            uc.reg_write(R::X20, x20).ok();
            uc.reg_write(R::LR, STUB_BASE).ok();
            uc.reg_write(R::X17, target).ok();
        }
    }
}

fn align_up(v: u64, a: u64) -> u64 { (v + a - 1) & !(a - 1) }

fn stub_code(idx: u32) -> [u8; 16] {
    let movz = 0xD280_0000u32 | ((idx & 0xffff) << 5) | 16;
    let movk = 0xF2A0_0000u32 | ((MARK as u32) << 5) | 16;
    let svc = 0xD400_1001u32;
    let br17 = 0xD61F_0220u32;
    let mut o = [0u8; 16];
    for (i, w) in [movz, movk, svc, br17].iter().enumerate() { o[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes()); }
    o
}

pub fn is_type_metadata_symbol(raw: &str) -> bool {
    raw.strip_prefix('_').and_then(|n| n.strip_prefix("$s")).map_or(false, |n| n.ends_with('N') && !n.ends_with("Mn") && !n.ends_with("Ma"))
}

fn is_data_symbol(raw: &str) -> bool {
    let n = raw.strip_prefix('_').unwrap_or(raw);
    if n.starts_with("OBJC_CLASS_$_") || n.starts_with("OBJC_METACLASS_$_") || n.starts_with("OBJC_EHTYPE_$_") { return true; }
    if n.starts_with("_NSConcrete") || n == "_dispatch_main_q" || n.starts_with("_dispatch_") && n.contains("_s_") { return true; }
    if n.starts_with("_swiftEmpty") || n.starts_with("_objc_empty") || n == "_OBJC_EMPTY_CACHE" { return true; }
    if n == "__stack_chk_guard" || n == "_stack_chk_guard" { return true; }
    if let Some(sw) = n.strip_prefix("$s") {
        return ["Mn", "Mp", "Wp", "Mc", "MC", "Mf", "WV", "Wl", "Tq", "Tn", "Tl", "Tm", "WC"].iter().any(|s| sw.ends_with(s))
            || (sw.ends_with('N') && !sw.ends_with("Ma"));
    }
    n.chars().next().map_or(false, |c| c.is_ascii_uppercase())
        && !n.contains('$') && n.chars().filter(|c| c.is_ascii_uppercase()).count() >= 2
        && (n.ends_with("Name") || n.ends_with("Key") || n.starts_with("AVMediaType") || n.starts_with("AVLayerVideoGravity") || n.starts_with("kCF") || n.starts_with("NSFont") || n.starts_with("NSForeground") || n.starts_with("NSRunLoop"))
}

pub fn lower_pauth_lr(code: &mut [u8]) -> bool {
    let mut changed = false;
    for w in code.chunks_exact_mut(4) {
        let v = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
        let repl: u32 = if matches!(v, 0xdac1_a3fe | 0xdac1_a7fe | 0xdac1_a3ff | 0xdac1_a7ff | 0xdac1_bffe | 0xdac1_bfff) || v & 0xffc0_001f == 0xf380_001f {
            0xd503_201f
        } else if v & 0xffc0_001f == 0x5500_001f {
            0xd65f_03c0
        } else {
            continue;
        };
        w.copy_from_slice(&repl.to_le_bytes());
        changed = true;
    }
    changed
}

pub fn run(m: &MachO, fws: &[MachO], trace: bool, events: Vec<crate::ui::Event>, exe_path: &str) -> Result<Host, Box<dyn std::error::Error>> {
    let mut uc = start(m, fws, trace, events, exe_path)?;
    Ok(std::mem::take(uc.get_data_mut()))
}

struct Binding {
    names: Vec<String>,
    data_next: u64,
    afps: Vec<(u64, u64)>,
    enum_cases: Vec<(u64, u32)>,
    data_names: HashMap<u64, String>,
    by_name: HashMap<String, u64>,
}

fn bind_image(uc: &mut Unicorn<'static, Host>, m: &MachO, slide: u64, st: &mut Binding, exports: &HashMap<String, u64>) -> Result<(), Box<dyn std::error::Error>> {
    let Some(cf) = m.chained_fixups()? else { return Ok(()) };
    let base = m.text_base() + slide;
    let mut bind_addr: Vec<u64> = vec![];
    for imp in &cf.imports {
        let a = if let Some(a) = exports.get(&imp.name) {
            *a
        } else if let Some(a) = st.by_name.get(&imp.name) {
            *a
        } else {
            let a = if imp.name.ends_with("Tu") {
                let fname = imp.name[..imp.name.len() - 2].to_string();
                let idx = st.names.len() as u32;
                st.names.push(fname.clone());
                let stub = STUB_BASE + idx as u64 * 16;
                st.data_names.insert(stub, fname);
                let a = st.data_next;
                st.data_next += 0x100;
                st.afps.push((a, stub));
                a
            } else if is_data_symbol(&imp.name) {
                let a = st.data_next + if is_type_metadata_symbol(&imp.name) { hle::META_OFFSET } else { 0 };
                st.data_next += 0x100;
                st.data_names.insert(a, imp.name.clone());
                if imp.name.ends_with("WC") {
                    let v: u32 = if imp.name.contains("NWConnectionC5StateO") {
                        if imp.name.contains("5ready") { 4 } else if imp.name.contains("9cancelled") { 5 } else if imp.name.contains("7waiting") { 0 } else { 1 }
                    } else { 1 };
                    st.enum_cases.push((a, v));
                }
                a
            } else {
                let idx = st.names.len() as u32;
                st.names.push(imp.name.clone());
                st.data_names.insert(STUB_BASE + idx as u64 * 16, imp.name.clone());
                STUB_BASE + idx as u64 * 16
            };
            st.by_name.insert(imp.name.clone(), a);
            a
        };
        bind_addr.push(a.wrapping_add(imp.addend as u64));
    }
    for (a, s) in &st.afps { uc.mem_write(*a, &((*s as i64 - *a as i64) as i32).to_le_bytes())?; uc.mem_write(*a + 4, &0x200u32.to_le_bytes())?; }
    for (a, v) in &st.enum_cases { uc.mem_write(*a, &v.to_le_bytes())?; }
    for (loc, f) in &cf.fixups {
        let v = match *f {
            Fixup::Rebase { target, high8, is_offset } => {
                (if is_offset { base + target } else { target + slide }) | ((high8 as u64) << 56)
            }
            Fixup::Bind { import, addend } => bind_addr[import as usize].wrapping_add(addend as u64),
        };
        uc.mem_write(*loc + slide, &v.to_le_bytes())?;
    }
    Ok(())
}

pub fn start(m: &MachO, fws: &[MachO], trace: bool, events: Vec<crate::ui::Event>, exe_path: &str) -> Result<Unicorn<'static, Host>, Box<dyn std::error::Error>> {
    let mut uc = Unicorn::new_with_data(Arch::ARM64, Mode::LITTLE_ENDIAN, Host { trace, events, ..Host::default() })?;
    uc.get_data_mut().objc.uik.paysage = crate::orientation::paysage_du_paquet(exe_path);
    if m.is_arm64e() || fws.iter().any(|f| f.is_arm64e()) {
        uc.ctl_set_cpu_model(unicorn_engine::Arm64CpuModel::MAX as i32)?;
    }
    let base = m.text_base();
    let app_end = m.segments.iter().map(|s| s.vmaddr + s.vmsize).max().unwrap_or(0);
    let mut slides = vec![0u64];
    let mut next = align_up(app_end, 0x10_0000);
    for f in fws {
        slides.push(next);
        next = align_up(next + f.segments.iter().map(|s| s.vmaddr + s.vmsize).max().unwrap_or(0), 0x10_0000);
    }
    let images: Vec<&MachO> = std::iter::once(m).chain(fws.iter()).collect();
    for (img, slide) in images.iter().zip(&slides) {
        let section = |nom: &str| img.segments.iter().flat_map(|s| s.sections.iter()).find(|x| x.sectname == nom).map_or((0, 0), |x| (x.addr + slide, x.size));
        uc.get_data_mut().images.push(crate::deroulement::Image { base: img.text_base() + slide, unwind_info: section("__unwind_info"), eh_frame: section("__eh_frame") });
    }
    for (img, slide) in images.iter().zip(&slides) {
        for s in img.segments.iter().filter(|s| s.name != "__PAGEZERO" && s.vmsize > 0) {
            uc.mem_map(s.vmaddr + slide, align_up(s.vmsize, PAGE), Prot::ALL)?;
            uc.mem_write(s.vmaddr + slide, img.segment_bytes(s)?)?;
        }
        if img.is_arm64e() {
            for sec in img.segments.iter().flat_map(|g| g.sections.iter()).filter(|s| s.sectname == "__text") {
                let mut code = vec![0u8; sec.size as usize];
                uc.mem_read(sec.addr + slide, &mut code)?;
                if lower_pauth_lr(&mut code) {
                    uc.mem_write(sec.addr + slide, &code)?;
                }
            }
        }
    }
    uc.mem_map(STACK_TOP - STACK_SIZE, STACK_SIZE, Prot::READ | Prot::WRITE)?;
    uc.mem_map(TLS_BASE, PAGE, Prot::READ | Prot::WRITE)?;
    uc.reg_write(R::TPIDRRO_EL0, TLS_BASE)?;
    uc.mem_map(HEAP_BASE, HEAP_SIZE, Prot::READ | Prot::WRITE)?;
    uc.mem_map(STUB_BASE, 0x10_0000, Prot::ALL)?;
    uc.mem_map(DATA_BASE, 0x100_0000, Prot::READ | Prot::WRITE)?;

    let names: Vec<String> = vec!["__cont".into(), "__main_return".into(), "__vw_copy".into(), "__vw_destroy".into(), "__vw_enumtag".into(), "__vw_inject".into(), "__vw_getsp".into(), "__vw_storesp".into(), "__resume".into(), "__rappel_reseau".into()];
    let data_next = DATA_BASE;
    let enum_cases: Vec<(u64, u32)> = vec![];
    let afps: Vec<(u64, u64)> = vec![];
    let data_names: HashMap<u64, String> = HashMap::new();
    let mut st = Binding { names, data_next, afps, enum_cases, data_names, by_name: HashMap::new() };
    let mut exports: HashMap<String, u64> = HashMap::new();
    let mut order: Vec<usize> = (1..images.len()).collect();
    order.push(0);
    for i in order {
        bind_image(&mut uc, images[i], slides[i], &mut st, &exports)?;
        if i != 0 {
            let cl = images[i].segments.iter().flat_map(|s| s.sections.iter()).find(|x| x.sectname == "__objc_classlist").map(|x| (x.addr + slides[i], x.size)).unwrap_or((0, 0));
            for (name, addr) in crate::objc::class_addresses(&mut uc, cl) {
                exports.insert(format!("_OBJC_CLASS_$_{name}"), addr);
            }
        }
    }
    let Binding { names, data_names, .. } = st;
    for (i, _) in names.iter().enumerate() {
        uc.mem_write(STUB_BASE + i as u64 * 16, &stub_code(i as u32))?;
    }
    {
        let h = uc.get_data_mut();
        h.handlers = names.iter().map(|n| hle::lookup(n)).collect();
        h.stub_by_name = names.iter().enumerate().map(|(i, n)| (n.clone(), STUB_BASE + i as u64 * 16)).collect();
        h.names = names;
        h.data_names = data_names;
        h.objc.classlist = images.iter().zip(&slides).filter_map(|(img, sl)| img.segments.iter().flat_map(|s| s.sections.iter()).find(|x| x.sectname == "__objc_classlist").map(|x| (x.addr + sl, x.size))).collect();
        h.objc.catlist = images.iter().zip(&slides).filter_map(|(img, sl)| img.segments.iter().flat_map(|s| s.sections.iter()).find(|x| x.sectname == "__objc_catlist").map(|x| (x.addr + sl, x.size))).collect();
        h.proto_section = m.segments.iter().flat_map(|s| s.sections.iter()).find(|x| x.sectname == "__swift5_proto").map(|x| (x.addr, x.size)).unwrap_or((0, 0));
        h.types_section = m.segments.iter().flat_map(|s| s.sections.iter()).find(|x| x.sectname == "__swift5_types").map(|x| (x.addr, x.size)).unwrap_or((0, 0));
        h.tls = tls_template(m);
        h.app_range = (base, slides.iter().zip(&images).map(|(sl, img)| img.segments.iter().map(|s| s.vmaddr + s.vmsize).max().unwrap_or(0) + sl).max().unwrap_or(0) - base);
    }

    if let Ok(v) = std::env::var("IPART_BREAK") {
        for a in v.split(',') {
            if let Ok(addr) = u64::from_str_radix(a.trim_start_matches("0x"), 16) {
                uc.add_code_hook(addr, addr, move |uc, pc, _| {
                    let g = |r| uc.reg_read(r).unwrap_or(0);
                    let x20 = g(R::X20);
                    let mut w = [0u8; 32];
                    uc.mem_read(x20, &mut w).ok();
                    let mut o = [0u8; 48];
                    uc.mem_read(g(R::X0), &mut o).ok();
                    eprintln!("[break] [x0]={o:02x?}");
                    { let f = g(R::X29); let mut t = [0u8; 8]; uc.mem_read(f + 8, &mut t).ok(); eprintln!("[break] [x29+8]={:#x}", u64::from_le_bytes(t)); }
                    eprintln!("[break] x22={:#x} x23={:#x} x24={:#x} x26={:#x}", g(R::X22), g(R::X23), g(R::X24), g(R::X26));
                    for r in [R::X8, R::X22] { let a = g(r); let mut t = [0u8; 64]; uc.mem_read(a, &mut t).ok(); eprintln!("[break] [{a:#x}]={t:02x?}"); }
                    eprintln!("[break {pc:#x}] sp={:#x} x29={:#x} lr={:#x} x0={:#x} x1={:#x} x8={:#x} x20={:#x} [x20]={w:02x?} x19={:#x} x21={:#x} x9={:#x} x28={:#x}", g(R::SP), g(R::X29), g(R::LR), g(R::X0), g(R::X1), g(R::X8), x20, g(R::X19), g(R::X21), g(R::X9), g(R::X28));
                    { let m0 = g(R::X0); if m0 > 0x2_0000_0000 { let tn = crate::hle::type_name(uc, m0); eprintln!("[break-type] x0={tn}"); } }
                    { let x0 = uc.reg_read(R::X0).unwrap_or(0); let n = uc.get_data().meta_list.iter().find(|m| m.0 == x0).map(|m| m.1.clone()); if let Some(n) = n { let sz = hle::rd_u64(uc, x0 - 8 + 0x40 + 0); let vw = hle::rd_u64(uc, x0 - 8); let size = hle::rd_u64(uc, vw + 0x40); eprintln!("[meta x0] {n} size={size} {sz:#x} {}", hle::type_name(uc, x0)); } }
                }).ok();
            }
        }
    }
    if std::env::var("IPART_BLOCKS").is_ok() {
        uc.add_block_hook(0x1_0000_0000, 0x1_0010_0000, move |uc, pc, _| {
            let h = uc.get_data_mut();
            h.last_blocks.push(pc);
            if h.last_blocks.len() > 60 { h.last_blocks.remove(0); }
        }).ok();
    }
    if let Ok(v) = std::env::var("IPART_WATCH") {
        if let Ok(addr) = u64::from_str_radix(v.trim_start_matches("0x"), 16) {
            uc.add_mem_hook(unicorn_engine::unicorn_const::HookType::MEM_WRITE, addr, addr + 0x20, move |uc, _t, a, sz, val| {
                eprintln!("[watch] écriture {a:#x} taille={sz} val={val:#x} pc={:#x} lr={:#x}", uc.reg_read(R::PC).unwrap_or(0), uc.reg_read(R::LR).unwrap_or(0));
                true
            }).ok();
        }
    }
    if std::env::var("IPART_RING").is_ok() {
        let ring = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::<u64>::new()));
        let r2 = ring.clone();
        uc.add_code_hook(0x1_0000_0000, 0x1_ffff_ffff, move |_uc, pc, _| {
            let mut q = r2.lock().unwrap();
            if q.len() >= 40 { q.pop_front(); }
            q.push_back(pc);
        }).ok();
        uc.add_mem_hook(unicorn_engine::unicorn_const::HookType::MEM_READ_UNMAPPED, 0, u64::MAX, move |_uc, _t, a, _sz, _v| {
            let q = ring.lock().unwrap();
            eprintln!("[ring] lecture invalide {a:#x} derniers pc : {}", q.iter().map(|p| format!("{p:#x}")).collect::<Vec<_>>().join(" "));
            false
        }).ok();
    }
    if let Ok(v) = std::env::var("IPART_WATCHR") {
        let (a, l) = v.split_once(':').unwrap();
        let lo = u64::from_str_radix(a.trim_start_matches("0x"), 16).unwrap();
        let len: u64 = l.parse().unwrap();
        uc.add_mem_hook(unicorn_engine::unicorn_const::HookType::MEM_WRITE, lo, lo + len, move |uc, _t, a, sz, val| {
            eprintln!("[watchr] +{} taille={sz} val={val:#x} pc={:#x} lr={:#x}", a - lo, uc.reg_read(R::PC).unwrap_or(0), uc.reg_read(R::LR).unwrap_or(0));
            true
        }).ok();
    }
    if let Ok(v) = std::env::var("IPART_PCDUMP") {
        let pc0 = u64::from_str_radix(v.trim_start_matches("0x"), 16).unwrap();
        uc.add_code_hook(pc0, pc0, move |uc, _pc, _| {
            for r in [R::X19, R::X20, R::X26, R::X28] {
                let a = uc.reg_read(r).unwrap_or(0);
                let mut b = [0u8; 0x80];
                uc.mem_read(a, &mut b).ok();
                eprintln!("[pcdump] {r:?}={a:#x} {:02x?}", &b[..]);
            }
        }).ok();
    }
    if let Ok(v) = std::env::var("IPART_DICT") {
        let pc0 = u64::from_str_radix(v.trim_start_matches("0x"), 16).unwrap();
        uc.add_code_hook(pc0, pc0, move |uc, _pc, _| {
            let st = uc.reg_read(if std::env::var("IPART_DICTREG").is_ok() { R::X8 } else { R::X9 }).unwrap_or(0);
            fn rd(uc: &Unicorn<'_, Host>, a: u64) -> u64 { let mut b = [0u8; 8]; uc.mem_read(a, &mut b).ok(); u64::from_le_bytes(b) }
            let (count, cap, scale, keys, vals, bm) = (rd(uc, st + 0x10), rd(uc, st + 0x18), rd(uc, st + 0x20) & 0xff, rd(uc, st + 0x30), rd(uc, st + 0x38), rd(uc, st + 0x40));
            eprintln!("[dict] st={st:#x} count={count} cap={cap} scale={scale} keys={keys:#x} vals={vals:#x} bm0={bm:#x}");
            for i in 0..(1u64 << scale) {
                let w = rd(uc, st + 0x40 + (i / 64) * 8);
                if w >> (i % 64) & 1 == 1 {
                    let (k0, k1, v0, v1) = (rd(uc, keys + i * 16), rd(uc, keys + i * 16 + 8), f64::from_bits(rd(uc, vals + i * 16)), f64::from_bits(rd(uc, vals + i * 16 + 8)));
                    eprintln!("[dict]  bucket {i}: key={k0:#x},{k1:#x} val=({v0}, {v1})");
                }
            }
        }).ok();
    }
    if let Ok(v) = std::env::var("IPART_VWT") {
        let pc0 = u64::from_str_radix(v.trim_start_matches("0x"), 16).unwrap();
        uc.add_code_hook(pc0, pc0, move |uc, _pc, _| {
            let m = uc.reg_read(R::X0).unwrap_or(0);
            let mut b = [0u8; 8];
            uc.mem_read(m - 8, &mut b).ok();
            let vwt = u64::from_le_bytes(b);
            let mut t = [0u8; 0x58];
            uc.mem_read(vwt, &mut t).ok();
            let size = u64::from_le_bytes(t[0x40..0x48].try_into().unwrap());
            let stride = u64::from_le_bytes(t[0x48..0x50].try_into().unwrap());
            eprintln!("[vwt] meta={m:#x} vwt={vwt:#x} size={size} stride={stride}");
        }).ok();
    }
    if let Ok(v) = std::env::var("IPART_FDUMP") {
        let pc0 = u64::from_str_radix(v.trim_start_matches("0x"), 16).unwrap();
        uc.add_code_hook(pc0, pc0, move |uc, _pc, _| {
            let v: Vec<f64> = [R::D8, R::D9, R::D10, R::D11, R::D12, R::D13, R::D14, R::D15, R::D0, R::D1].iter().map(|r| f64::from_bits(uc.reg_read(*r).unwrap_or(0))).collect();
            eprintln!("[fdump] d8..d15,d0,d1 = {v:?}");
        }).ok();
    }
    if std::env::var("IPART_X24W").is_ok() {
        let last = std::cell::Cell::new(0u64);
        uc.add_code_hook(0x1_0000_0000, 0x1_0008_0000, move |uc, pc, _| {
            let v = uc.reg_read(R::X24).unwrap_or(0);
            if v != last.get() { if last.get() == 0x16effc540 { eprintln!("[x24w] {:#x} -> {v:#x} avant pc={pc:#x} lr={:#x}", last.get(), uc.reg_read(R::LR).unwrap_or(0)); } last.set(v); }
        }).ok();
    }
    if std::env::var("IPART_METAREADS").is_ok() {
        uc.add_mem_hook(unicorn_engine::unicorn_const::HookType::MEM_READ, HEAP_BASE, HEAP_BASE + HEAP_SIZE, move |uc, _t, a, sz, _v| {
            let h = uc.get_data();
            for (m, d) in h.meta_list.iter() {
                if a >= *m + 0x10 && a < *m + 0x50 && sz == 4 {
                    eprintln!("[lecture-meta] meta={m:#x} {} +{:#x} pc={:#x}", d, a - *m, uc.reg_read(R::PC).unwrap_or(0));
                }
            }
            true
        }).ok();
    }
    uc.add_intr_hook(move |uc, intno| {
        if intno != 2 {
            let pc = uc.reg_read(R::PC).unwrap_or(0);
            let lr = uc.reg_read(R::LR).unwrap_or(0);
            uc.get_data_mut().log.push(format!("exception CPU {intno} à pc={pc:#x} lr={lr:#x}"));
            uc.emu_stop().ok();
            return;
        }
        let x16 = uc.reg_read(R::X16).unwrap();
        let (x0, x1, x2) = (uc.reg_read(R::X0).unwrap(), uc.reg_read(R::X1).unwrap(), uc.reg_read(R::X2).unwrap());
        if (x16 >> 16) & 0xffff == MARK {
            let idx = (x16 & 0xffff) as usize;
            let lr = uc.reg_read(R::LR).unwrap();
            uc.get_data_mut().calls += 1;
            if idx == 0 {
                if std::env::var("IPART_CONT").is_ok() { eprintln!("[cont] pop lr={lr:#x} depth={}", uc.get_data_mut().cont.len()); }
                let (r, then, saved_x20) = uc.get_data_mut().cont.pop().unwrap_or((0, None, 0));
                uc.reg_write(R::X20, saved_x20).ok();
                match then {
                    Some(h) => { let a = h(uc); apply(uc, a, r); }
                    None => { uc.reg_write(R::X17, r).ok(); }
                }
                return;
            }
            if idx == 1 {
                if uc.get_data().fils.courant() == 0 { uc.get_data_mut().exit = Some(x0 as i32); }
                if crate::fils::au_repos(uc) { return; }
                uc.emu_stop().ok();
                return;
            }
            let name = uc.get_data_mut().names[idx].clone();
            if let Ok(v) = std::env::var("IPART_PEEK") { if let Ok(a) = u64::from_str_radix(v.trim_start_matches("0x"), 16) { eprintln!("[peek] {a:#x}={:#x} avant {name}", crate::hle::rd_u64(uc, a)); } }
            if uc.get_data_mut().trace { eprintln!("[call] {name} x0={x0:#x} x1={x1:#x} x2={x2:#x} x3={:#x} x4={:#x} x8={:#x} x20={:#x} lr={lr:#x} sp={:#x}", uc.reg_read(R::X3).unwrap_or(0), uc.reg_read(R::X4).unwrap_or(0), uc.reg_read(R::X8).unwrap_or(0), uc.reg_read(R::X20).unwrap_or(0), uc.reg_read(R::SP).unwrap_or(0)); }
            uc.get_data_mut().cur_name = name.clone();
            let act = match uc.get_data_mut().handlers[idx] {
                Some(h) => h(uc),
                None if name.ends_with("Ma") => hle::accessor(uc),
                None => {
                    let regs: Vec<String> = (0..8).map(|i| format!("{:#x}", uc.reg_read(R::X0 as i32 + i).unwrap_or(0))).collect();
                    let (x8, x20) = (uc.reg_read(R::X8).unwrap_or(0), uc.reg_read(R::X20).unwrap_or(0));
                    let h = uc.get_data_mut();
                    let c = { let c = h.unimpl.entry(name.clone()).or_insert(0); *c += 1; *c };
                    if name.contains("SwiftUI") && h.swiftui_calls.len() < 400 {
                        h.swiftui_calls.push(format!("{name}({}) x8={x8:#x} x20={x20:#x} lr={lr:#x}", regs.join(", ")));
                    }
                    if c == 1 { h.log.push(format!("NON IMPLÉMENTÉ: {name} depuis lr={lr:#x}")); }
                    Action::Ret(0)
                }
            };
            apply(uc, act, lr);
            if uc.get_data_mut().fils.compter_un_appel() { uc.emu_stop().ok(); }
            if std::env::var("IPART_X24").is_ok() { eprintln!("[x24] {name} x24={:#x} sp={:#x}", uc.reg_read(R::X24).unwrap_or(0), uc.reg_read(R::SP).unwrap_or(0)); }
            if let Ok(v) = std::env::var("IPART_CANARY") {
                if let Ok(a) = u64::from_str_radix(v.trim_start_matches("0x"), 16) {
                    let cur = hle::rd_u64(uc, a);
                    let h = uc.get_data_mut();
                    if cur != h.canary { eprintln!("[canari] {a:#x} {:#x} -> {cur:#x} après {name} lr={lr:#x}", h.canary); h.canary = cur; }
                }
            }
            return;
        }
        let ret: i64 = match x16 as i64 {
            1 => { uc.get_data_mut().exit = Some(x0 as i32); uc.emu_stop().ok(); 0 }
            4 => {
                let mut buf = vec![0u8; x2 as usize];
                if uc.mem_read(x1, &mut buf).is_err() { 14 } else {
                    let d = uc.get_data_mut();
                    match x0 { 1 => d.stdout.extend_from_slice(&buf), 2 => d.stderr.extend_from_slice(&buf), _ => {} }
                    x2 as i64
                }
            }
            20 => std::process::id() as i64,
            n => { uc.get_data_mut().log.push(format!("syscall BSD non implémenté: {n}")); 78 }
        };
        uc.reg_write(R::X0, ret as u64).ok();
    })?;

    let mut path = exe_path.as_bytes().to_vec();
    path.push(0);
    let mut sp = STACK_TOP - 0x1000;
    sp -= path.len() as u64;
    let argv0 = sp;
    uc.mem_write(argv0, &path)?;
    sp &= !0xf;
    sp -= 0x40;
    let argv = sp;
    uc.mem_write(argv, &argv0.to_le_bytes())?;
    uc.mem_write(argv + 8, &0u64.to_le_bytes())?;
    uc.mem_write(argv + 16, &0u64.to_le_bytes())?;
    uc.mem_write(argv + 24, &argv0.to_le_bytes())?;
    uc.mem_write(argv + 32, &0u64.to_le_bytes())?;
    uc.reg_write(R::SP, sp - 0x100)?;
    uc.reg_write(R::X0, 1)?;
    uc.reg_write(R::X1, argv)?;
    uc.reg_write(R::X2, argv + 16)?;
    uc.reg_write(R::X3, argv + 24)?;
    uc.reg_write(R::LR, STUB_BASE + 16)?;

    hle::load_conformances(&mut uc);
    hle::scan_static_layouts(&mut uc);
    hle::prebuild_stdlib_metadata(&mut uc);
    crate::objc::load(&mut uc);
    crate::objc::load_categories(&mut uc);
    let entry = m.entry_vmaddr().ok_or("pas de LC_MAIN")?;
    let init_regs: Vec<u64> = [R::X0, R::X1, R::X2, R::X3].iter().map(|r| uc.reg_read(*r).unwrap_or(0)).collect();
    let init_sp = uc.reg_read(R::SP)?;
    let mut order: Vec<usize> = (1..images.len()).collect();
    order.push(0);
    for i in order {
        let img = images[i];
        let slide = slides[i];
        let mut inits: Vec<u64> = vec![];
        for sec in img.segments.iter().flat_map(|g| g.sections.iter()) {
            let mut raw = vec![0u8; sec.size as usize];
            uc.mem_read(sec.addr + slide, &mut raw)?;
            match sec.sectname.as_str() {
                "__init_offsets" => inits.extend(raw.chunks_exact(4).map(|c| img.text_base() + slide + u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as u64)),
                "__mod_init_func" => inits.extend(raw.chunks_exact(8).map(|c| u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]))),
                _ => {}
            }
        }
        for f in inits {
            for (r, v) in [R::X0, R::X1, R::X2, R::X3].iter().zip(&init_regs) { uc.reg_write(*r, *v)?; }
            uc.reg_write(R::SP, init_sp)?;
            uc.reg_write(R::LR, 0x7fff_dead_0000)?;
            let res = executer(&mut uc, f);
            if res.is_err() { log_stop(&mut uc, res); break; }
        }
    }
    let load_imps: Vec<u64> = images.iter().zip(&slides).flat_map(|(img, sl)| img.segments.iter().flat_map(|g| g.sections.iter()).filter(|x| x.sectname == "__objc_nlclslist").map(move |x| (x.addr + sl, x.size))).collect::<Vec<_>>().into_iter().flat_map(|(addr, size)| (0..size / 8).map(move |i| addr + i * 8)).filter_map(|slot| {
        let class = hle::rd_u64(&uc, slot);
        crate::objc::class_load_method(&mut uc, class)
    }).collect();
    for f in load_imps {
        for (r, v) in [R::X0, R::X1, R::X2, R::X3].iter().zip(&init_regs) { uc.reg_write(*r, *v)?; }
        uc.reg_write(R::SP, init_sp)?;
        uc.reg_write(R::LR, 0x7fff_dead_0000)?;
        let res = executer(&mut uc, f);
        if res.is_err() { log_stop(&mut uc, res); break; }
    }
    let init_sel = crate::objc::sel_ptr_pub(&mut uc, "initialize");
    for (class, imp) in crate::objc::initialize_calls(&mut uc) {
        uc.reg_write(R::X0, class)?;
        uc.reg_write(R::X1, init_sel)?;
        uc.reg_write(R::SP, init_sp)?;
        uc.reg_write(R::LR, 0x7fff_dead_0000)?;
        let res = executer(&mut uc, imp);
        if res.is_err() { log_stop(&mut uc, res); break; }
    }
    for (r, v) in [R::X0, R::X1, R::X2, R::X3].iter().zip(&init_regs) { uc.reg_write(*r, *v)?; }
    uc.reg_write(R::SP, init_sp)?;
    uc.reg_write(R::LR, STUB_BASE + 16)?;
    let res = executer(&mut uc, entry);
    log_stop(&mut uc, res);
    Ok(uc)
}

fn log_stop(uc: &mut Unicorn<'static, Host>, res: Result<(), unicorn_engine::unicorn_const::uc_error>) {
    let pc = uc.reg_read(R::PC).unwrap_or(0);
    let lr = uc.reg_read(R::LR).unwrap_or(0);
    let sp = uc.reg_read(R::SP).unwrap_or(0);
    let _ = sp;
    let regs: Vec<String> = [0, 1, 2, 8, 19, 20, 21, 22, 23, 24, 25].iter().map(|i| format!("x{i}={:#x}", uc.reg_read(R::X0 as i32 + *i).unwrap_or(0))).collect();
    let fp = uc.reg_read(R::X29).unwrap_or(0);
    let spv = uc.reg_read(R::SP).unwrap_or(0);
    let mut frames: Vec<String> = vec![];
    let mut f = fp;
    for _ in 0..12 {
        let mut b = [0u8; 16];
        if f == 0 || uc.mem_read(f, &mut b).is_err() { break }
        frames.push(format!("{:#x}", u64::from_le_bytes(b[8..].try_into().unwrap_or([0; 8]))));
        let next = u64::from_le_bytes(b[..8].try_into().unwrap_or([0; 8]));
        if next <= f { break }
        f = next;
    }
    let h = uc.get_data_mut();
    if let Err(e) = res {
        if h.exit.is_none() {
            if pc >> 48 == 0xf2af {
                let nom = h.names.get(((pc >> 5) & 0xffff) as usize).cloned().unwrap_or_default();
                h.log.push(format!("arrêt CPU: {nom} est lu comme une donnée alors qu'il est lié comme une fonction"));
            }
            h.log.push(format!("arrêt CPU: {e:?} à pc={pc:#x} lr={lr:#x} fp={fp:#x} sp={spv:#x} {} pile=[{}]", regs.join(" "), frames.join(" ")));
            if !h.last_blocks.is_empty() { let lb: Vec<String> = h.last_blocks.iter().map(|b| format!("{b:#x}")).collect(); h.log.push(format!("derniers blocs : {}", lb.join(" "))); }
        }
    }
}

pub fn pump_net(uc: &mut Unicorn<'static, Host>) -> bool {
    let mut got = false;
    let keys: Vec<u64> = uc.get_data().conns.keys().copied().collect();
    let log = std::env::var("IPART_NET").is_ok();
    for k in keys {
        let res = uc.get_data().conns.get(&k).and_then(|c| c.pending.as_ref()).and_then(|r| r.try_recv().ok());
        if let Some(r) = res {
            let c = uc.get_data_mut().conns.get_mut(&k).unwrap();
            c.pending = None;
            let ok = match r {
                Ok(l) => { c.link = Some(l); true }
                Err(e) => { eprintln!("[réseau] connexion {}:{} impossible: {e}", c.host, c.port); false }
            };
            if log && ok { eprintln!("[réseau] connexion {}{}:{} établie", if c.udp { "udp " } else if c.ws { "ws " } else { "tcp " }, c.host, c.port); }
            deliver(uc, crate::ui::Event::NetState(k, ok));
            got = true;
        }
        loop {
            let m = match uc.get_data().conns.get(&k).and_then(|c| c.link.as_ref()).map(|l| l.rx.try_recv()) { Some(Ok(m)) => m, _ => break };
            if log { eprintln!("[réseau ←] {}", String::from_utf8_lossy(&m)); }
            deliver(uc, crate::ui::Event::Net(k, m));
            got = true;
        }
    }
    got
}

const FIN: u64 = 0x7fff_dead_0000;
const DUREE_MAXIMALE: std::time::Duration = std::time::Duration::from_secs(20);

fn executer(uc: &mut Unicorn<'static, Host>, depart: u64) -> Result<(), unicorn_engine::unicorn_const::uc_error> {
    let debut = std::time::Instant::now();
    let mut pc = depart;
    loop {
        let res = uc.emu_start(pc, FIN, DUREE_MAXIMALE.as_micros() as u64, 0);
        if res.is_err() { return res; }
        if let Some(suite) = crate::fils::reprendre_interrompu(uc) { pc = suite; continue; }
        let coupure = uc.get_data_mut().fils.prendre_la_coupure();
        let delai = !coupure && uc.query(unicorn_engine::unicorn_const::Query::TIMEOUT).unwrap_or(0) != 0;
        if !coupure && !delai { return res; }
        if debut.elapsed() > DUREE_MAXIMALE {
            uc.get_data_mut().log.push(format!("arrêt CPU: plus de {} s sans rendre la main, exécution abandonnée", DUREE_MAXIMALE.as_secs()));
            return res;
        }
        pc = uc.reg_read(if coupure { R::X17 } else { R::PC }).unwrap_or(FIN);
        if let Some(suite) = crate::fils::preempter(uc) { pc = suite; }
    }
}

pub fn deliver(uc: &mut Unicorn<'static, Host>, ev: crate::ui::Event) {
    let resume = uc.get_data_mut().stub_by_name["__resume"];
    uc.get_data_mut().events.push(ev);
    uc.get_data_mut().exit = None;
    uc.reg_write(R::SP, STACK_TOP - 0x2000).ok();
    uc.reg_write(R::LR, STUB_BASE + 16).ok();
    let res = executer(uc, resume);
    log_stop(uc, res);
}

#[cfg(test)]
mod tests {
    use super::lower_pauth_lr;

    fn word(c: &[u8], i: usize) -> u32 {
        u32::from_le_bytes(c[i * 4..i * 4 + 4].try_into().unwrap())
    }

    #[test]
    fn pauth_lr_instructions_become_nop_or_ret() {
        let mut code = Vec::new();
        for w in [0xdac1_a7feu32, 0xf3a0_c91f, 0x5520_0cff, 0xa9bb_67fa] {
            code.extend_from_slice(&w.to_le_bytes());
        }
        assert!(lower_pauth_lr(&mut code));
        assert_eq!(word(&code, 0), 0xd503_201f);
        assert_eq!(word(&code, 1), 0xd503_201f);
        assert_eq!(word(&code, 2), 0xd65f_03c0);
        assert_eq!(word(&code, 3), 0xa9bb_67fa);
    }

    #[test]
    fn pauth_lr_authentication_variants_become_nop() {
        let mut code = Vec::new();
        for w in [0xdac1_bffeu32, 0xdac1_bfff, 0xd503_201f] {
            code.extend_from_slice(&w.to_le_bytes());
        }
        assert!(lower_pauth_lr(&mut code));
        for i in 0..3 {
            assert_eq!(word(&code, i), 0xd503_201f);
        }
    }
}
