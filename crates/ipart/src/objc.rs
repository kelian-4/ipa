use crate::hle::{rd_cstr, rd_u64, wr_u64, x, Action, Uc};
use std::collections::HashMap;
use unicorn_engine::RegisterARM64 as R;

#[derive(Default, Clone)]
pub struct Class {
    pub name: String,
    pub superclass: u64,
    pub inst_size: u64,
    pub inst_start: u64,
    pub protocols: Vec<u64>,
    pub imethods: HashMap<String, u64>,
    pub cmethods: HashMap<String, u64>,
}

#[derive(Default)]
pub struct Objc {
    pub classes: HashMap<u64, Class>,
    pub classlist: Vec<(u64, u64)>,
    pub catlist: Vec<(u64, u64)>,
    pub sels: HashMap<String, u64>,
    pub hobjs: HashMap<u64, crate::foundation::HObj>,
    pub empty_array: Option<u64>,
    pub defaults: Option<u64>,
    pub run_loop: Option<u64>,
    pub file_manager: Option<u64>,
    pub main_bundle: Option<u64>,
    pub singletons: std::collections::HashMap<&'static str, u64>,
    pub dirs: std::collections::BTreeSet<String>,
    pub hclasses: HashMap<String, u64>,
    pub assoc: HashMap<(u64, u64), u64>,
    pub protocols: HashMap<String, u64>,
    pub ivars: HashMap<(u64, String), u64>,
    pub uik: crate::uikit::UiKit,
}

fn rd_u32(uc: &Uc, a: u64) -> u32 {
    let mut b = [0u8; 4];
    uc.mem_read(a, &mut b).ok();
    u32::from_le_bytes(b)
}
fn rd_i32(uc: &Uc, a: u64) -> i64 { rd_u32(uc, a) as i32 as i64 }

fn printable(s: &str) -> bool {
    !s.is_empty() && s.len() < 200 && s.chars().all(|c| c.is_ascii_graphic())
}

fn method_list(uc: &mut Uc, list: u64) -> Vec<(String, u64)> {
    let mut out = vec![];
    if list == 0 { return out; }
    let (flags, count) = (rd_u32(uc, list), rd_u32(uc, list + 4) as u64);
    let small = flags & 0x8000_0000 != 0;
    let ent = if small { 12 } else { 24 };
    for i in 0..count.min(4096) {
        let e = list + 8 + i * ent;
        if small {
            let name_field = e;
            let off = rd_i32(uc, name_field);
            let p = rd_u64(uc, (name_field as i64 + off) as u64);
            let mut name = rd_cstr(uc, p);
            if !printable(&name) { name = rd_cstr(uc, (name_field as i64 + off) as u64); }
            let imp = (e as i64 + 8 + rd_i32(uc, e + 8)) as u64;
            out.push((name, imp));
        } else {
            let (n, imp) = (rd_u64(uc, e), rd_u64(uc, e + 16));
            out.push((rd_cstr(uc, n), imp));
        }
    }
    out
}

pub const PTR_MASK: u64 = 0x0000_7fff_ffff_fff8;
pub const ADRESSE_MASK: u64 = 0x0000_7fff_ffff_ffff;

pub fn class_addresses(uc: &mut Uc, list: (u64, u64)) -> Vec<(String, u64)> {
    let mut out = vec![];
    for i in 0..list.1 / 8 {
        let c = rd_u64(uc, list.0 + i * 8);
        let data = rd_u64(uc, c + 32) & PTR_MASK;
        out.push((rd_cstr(uc, rd_u64(uc, data + 24)), c));
    }
    out
}

pub fn load(uc: &mut Uc) {
    let lists = uc.get_data_mut().objc.classlist.clone();
    for (addr, size) in lists {
    for i in 0..size / 8 {
        let c = rd_u64(uc, addr + i * 8);
        let (isa, sup, data) = (rd_u64(uc, c), rd_u64(uc, c + 8), rd_u64(uc, c + 32) & PTR_MASK);
        let name = rd_cstr(uc, rd_u64(uc, data + 24));
        let inst_size = rd_u32(uc, data + 8) as u64;
        let inst_start = rd_u32(uc, data + 4) as u64;
        let mut cl = Class { name, superclass: sup, inst_size, inst_start, ..Default::default() };
        let plist = rd_u64(uc, data + 40) & PTR_MASK;
        if plist != 0 {
            let n = rd_u64(uc, plist);
            for k in 0..n.min(256) {
                let pr = rd_u64(uc, plist + 8 + k * 8) & PTR_MASK;
                cl.protocols.push(canon_protocol(uc, pr));
            }
        }
        for (s, imp) in method_list(uc, rd_u64(uc, data + 32)) { cl.imethods.insert(s, imp); }
        let mdata = rd_u64(uc, isa + 32) & PTR_MASK;
        for (s, imp) in method_list(uc, rd_u64(uc, mdata + 32)) { cl.cmethods.insert(s, imp); }
        if uc.get_data_mut().trace {
            eprintln!("[objc] classe {} @ {c:#x} super={sup:#x} taille={inst_size} i={:?} c={:?}", cl.name, cl.imethods.keys().collect::<Vec<_>>(), cl.cmethods.keys().collect::<Vec<_>>());
        }
        uc.get_data_mut().objc.classes.insert(c, cl);
    }
    }
}

pub fn load_categories(uc: &mut Uc) {
    let lists = uc.get_data_mut().objc.catlist.clone();
    for (addr, size) in lists {
        for i in 0..size / 8 {
            let cat = rd_u64(uc, addr + i * 8) & PTR_MASK;
            let cls = rd_u64(uc, cat + 8) & PTR_MASK;
            if cls == 0 { continue; }
            if !uc.get_data_mut().objc.classes.contains_key(&cls) {
                let Some(n) = host_class_name(uc, cls) else { continue };
                uc.get_data_mut().objc.hclasses.entry(n.clone()).or_insert(cls);
                uc.get_data_mut().objc.classes.insert(cls, Class { name: n, ..Default::default() });
            }
            let inst = method_list(uc, rd_u64(uc, cat + 16) & PTR_MASK);
            let cm = method_list(uc, rd_u64(uc, cat + 24) & PTR_MASK);
            let info = uc.get_data_mut().objc.classes.get_mut(&cls).unwrap();
            for (s, imp) in inst { info.imethods.insert(s, imp); }
            for (s, imp) in cm { info.cmethods.insert(s, imp); }
        }
    }
}

pub fn class_load_method(uc: &mut Uc, class: u64) -> Option<u64> {
    uc.get_data_mut().objc.classes.get(&class)?.cmethods.get("load").copied()
}

pub fn initialize_calls(uc: &mut Uc) -> Vec<(u64, u64)> {
    let mut classes: Vec<(usize, u64)> = vec![];
    let all: Vec<u64> = uc.get_data_mut().objc.classes.keys().copied().collect();
    for c in all {
        let mut depth = 0;
        let mut k = c;
        while let Some(i) = uc.get_data_mut().objc.classes.get(&k) {
            depth += 1;
            k = i.superclass;
            if depth > 64 { break; }
        }
        classes.push((depth, c));
    }
    classes.sort();
    classes.into_iter().filter_map(|(_, c)| find_method(uc, c, "initialize", true).map(|imp| (c, imp))).collect()
}

pub fn host_class_name(uc: &mut Uc, addr: u64) -> Option<String> {
    let n = uc.get_data_mut().data_names.get(&addr)?.clone();
    n.strip_prefix("_OBJC_CLASS_$_").map(|s| s.to_string())
}

pub fn host_class(uc: &mut Uc, name: &str) -> u64 {
    if let Some(a) = uc.get_data_mut().objc.hclasses.get(name) { return *a; }
    let key = format!("_OBJC_CLASS_$_{name}");
    let found = uc.get_data_mut().data_names.iter().find(|(_, n)| **n == key).map(|(a, _)| *a);
    let addr = match found {
        Some(a) => a,
        None => crate::hle::alloc(uc, 16, 16),
    };
    uc.get_data_mut().objc.hclasses.insert(name.to_string(), addr);
    uc.get_data_mut().objc.classes.entry(addr).or_insert_with(|| Class { name: name.to_string(), ..Default::default() });
    addr
}

fn is_class(uc: &mut Uc, a: u64) -> bool {
    uc.get_data_mut().objc.classes.contains_key(&a) || host_class_name(uc, a).is_some()
}

pub fn sel_ptr_pub(uc: &mut Uc, name: &str) -> u64 { sel_ptr(uc, name) }
pub fn find_method_pub(uc: &mut Uc, class: u64, sel: &str) -> Option<u64> { find_method(uc, class, sel, false) }

fn sel_ptr(uc: &mut Uc, name: &str) -> u64 {
    if let Some(p) = uc.get_data_mut().objc.sels.get(name) { return *p; }
    let p = crate::hle::alloc(uc, name.len() as u64 + 1, 1);
    uc.mem_write(p, name.as_bytes()).ok();
    uc.get_data_mut().objc.sels.insert(name.to_string(), p);
    p
}

fn find_method(uc: &mut Uc, mut class: u64, sel: &str, class_side: bool) -> Option<u64> {
    for _ in 0..64 {
        let Some(info) = uc.get_data_mut().objc.classes.get(&class).cloned() else { break };
        let m = if class_side { &info.cmethods } else { &info.imethods };
        if let Some(imp) = m.get(sel) { return Some(*imp); }
        class = info.superclass;
    }
    let root = *uc.get_data_mut().objc.hclasses.get("NSObject")?;
    uc.get_data_mut().objc.classes.get(&root)?.imethods.get(sel).copied()
}

fn instance_size(uc: &mut Uc, class: u64) -> u64 {
    let Some(info) = uc.get_data_mut().objc.classes.get(&class).map(|i| (i.inst_size, i.inst_start, i.superclass)) else { return 16 };
    let (size, start, sup) = info;
    let sup_size = if sup != 0 && uc.get_data_mut().objc.classes.contains_key(&sup) { instance_size(uc, sup) } else { 0 };
    let own = if sup_size > start && size >= start { size + (sup_size - start) } else { size };
    own.max(sup_size).max(8)
}

fn alloc_instance(uc: &mut Uc, class: u64) -> u64 {
    let sz = instance_size(uc, class);
    let p = crate::hle::alloc(uc, sz, 16);
    wr_u64(uc, p, class);
    p
}

pub fn class_name(uc: &mut Uc, c: u64) -> String {
    match uc.get_data_mut().objc.classes.get(&c) { Some(i) => i.name.clone(), None => host_class_name(uc, c).unwrap_or_default() }
}

pub fn nom_descend_de(nom: &str, ancetre: &str) -> bool {
    nom == ancetre || nom.strip_prefix("NSMutable").is_some_and(|reste| ancetre.strip_prefix("NS") == Some(reste)) || ancetre == "NSObject"
}

fn est_une_sorte_de(uc: &mut Uc, mut classe: u64, cherchee: u64) -> bool {
    let ancetre = class_name(uc, cherchee);
    for _ in 0..64 {
        let nom = class_name(uc, classe);
        if classe == cherchee || (!ancetre.is_empty() && nom_descend_de(&nom, &ancetre)) { return true; }
        match uc.get_data().objc.classes.get(&classe) { Some(c) if c.superclass != 0 => classe = c.superclass, _ => return false }
    }
    false
}

fn nsobject_msg(uc: &mut Uc, recv: u64, class_side: bool, sel: &str) -> Option<Action> {
    Some(match (class_side, sel) {
        (true, "alloc") | (true, "allocWithZone:") => Action::Ret(alloc_instance(uc, recv)),
        (true, "class") | (true, "self") | (true, "retain") | (true, "autorelease") => Action::Ret(recv),
        (true, "new") => {
            let o = alloc_instance(uc, recv);
            match find_method(uc, recv, "init", false) {
                Some(imp) => { let s = sel_ptr(uc, "init"); Action::Call { target: imp, args: [o, s, 0, 0, 0, 0], x8: 0, x20: 0, then: None } }
                None => Action::Ret(o),
            }
        }
        (true, "description") | (true, "name") => Action::Ret(0),
        (true, "instancesRespondToSelector:") => {
            let s = rd_cstr(uc, x(uc, 2));
            Action::Ret(find_method(uc, recv, &s, false).is_some() as u64)
        }
        (true, "respondsToSelector:") => {
            let s = rd_cstr(uc, x(uc, 2));
            Action::Ret(find_method(uc, recv, &s, true).is_some() as u64)
        }
        (false, "init") | (false, "self") | (false, "retain") | (false, "autorelease") => Action::Ret(recv),
        (false, "release") | (false, "dealloc") => Action::Void,
        (false, "instancesRespondToSelector:") => {
            let (classe, meta) = side_of(uc, recv);
            if !meta { return None; }
            let s = rd_cstr(uc, x(uc, 2));
            Action::Ret(find_method(uc, classe, &s, true).is_some() as u64)
        }
        (false, "class") => Action::Ret(rd_u64(uc, recv) & PTR_MASK),
        (false, "isKindOfClass:") => {
            let (classe, cherchee) = (rd_u64(uc, recv) & PTR_MASK, x(uc, 2));
            Action::Ret(est_une_sorte_de(uc, classe, cherchee) as u64)
        }
        (false, "isEqual:") => Action::Ret((recv == x(uc, 2)) as u64),
        (false, "hash") => Action::Ret(recv),
        (false, "respondsToSelector:") => {
            let s = rd_cstr(uc, x(uc, 2));
            let c = rd_u64(uc, recv) & PTR_MASK;
            Action::Ret(find_method(uc, c, &s, false).is_some() as u64)
        }
        _ => return None,
    })
}

pub fn msg_send(uc: &mut Uc) -> Action {
    let (recv, selp) = (x(uc, 0), x(uc, 1));
    if recv == 0 { return Action::Ret(0); }
    let sel = rd_cstr(uc, selp);
    let is_hobj = uc.get_data_mut().objc.hobjs.contains_key(&recv);
    let class_side = !is_hobj && is_class(uc, recv);
    let class = if class_side { recv } else { rd_u64(uc, recv) & PTR_MASK };
    if let Some(imp) = find_method(uc, class, &sel, class_side) { return Action::Tail(imp); }
    let cn = class_name(uc, class);
    if let Some(a) = crate::urlsession::msg(uc, recv, &cn, class_side, &sel) { return a; }
    if let Some(a) = crate::foundation::msg(uc, recv, &cn, class_side, &sel) { return a; }
    let anc = host_ancestor(uc, class);
    if std::env::var("IPART_UIK").is_ok() { eprintln!("[msg] recv={recv:#x} isa={:#x} class={class:#x} side={class_side} sel={sel} cn={cn:?} anc={anc:?} lr={:#x}", rd_u64(uc, recv), uc.reg_read(R::LR).unwrap_or(0)); }
    if let Some(a) = crate::uikit::msg(uc, recv, &cn, &anc, class_side, &sel) { return a; }
    if let Some(a) = nsobject_msg(uc, recv, class_side, &sel) { return a; }
    uc.get_data_mut().log.push(format!("[objc] message non géré : {}[{cn} {sel}]", if class_side { "+" } else { "-" }));
    Action::Ret(0)
}

fn host_ancestor(uc: &mut Uc, mut class: u64) -> String {
    for _ in 0..64 {
        if let Some(n) = host_class_name(uc, class) { return n; }
        match uc.get_data_mut().objc.classes.get(&class) { Some(i) => class = i.superclass, None => break }
    }
    String::new()
}

pub fn msg_send_super(uc: &mut Uc) -> Action { send_super(uc, true) }

pub fn msg_send_super_direct(uc: &mut Uc) -> Action { send_super(uc, false) }

fn send_super(uc: &mut Uc, from_subclass: bool) -> Action {
    let (sp, selp) = (x(uc, 0), x(uc, 1));
    let recv = rd_u64(uc, sp);
    let cls = rd_u64(uc, sp + 8);
    let sel = rd_cstr(uc, selp);
    let (cls, meta) = side_of(uc, cls);
    let sup = if from_subclass { uc.get_data_mut().objc.classes.get(&cls).map(|i| i.superclass).unwrap_or(0) } else { cls };
    uc.reg_write(R::X0, recv).ok();
    if let Some(imp) = find_method(uc, sup, &sel, meta) { return Action::Tail(imp); }
    let anc = host_ancestor(uc, sup);
    let cn = class_name(uc, cls);
    if let Some(a) = crate::uikit::msg(uc, recv, &cn, &anc, meta, &sel) { return a; }
    if let Some(a) = nsobject_msg(uc, recv, meta, &sel) { return a; }
    uc.get_data_mut().log.push(format!("[objc] super non géré : {}[{anc} {sel}]", if meta { "+" } else { "-" }));
    Action::Ret(0)
}

fn init_object(uc: &mut Uc) -> Action {
    let o = x(uc, 0);
    let c = rd_u64(uc, o) & PTR_MASK;
    match find_method(uc, c, "init", false) {
        Some(imp) => { let s = sel_ptr(uc, "init"); Action::Call { target: imp, args: [o, s, 0, 0, 0, 0], x8: 0, x20: 0, then: None } }
        None => Action::Ret(o),
    }
}

pub fn alloc_init(uc: &mut Uc) -> Action {
    let c = x(uc, 0);
    if let Some(imp) = find_method(uc, c, "allocWithZone:", true) {
        let s = sel_ptr(uc, "allocWithZone:");
        return Action::Call { target: imp, args: [c, s, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(init_object) };
    }
    let o = alloc_instance(uc, c);
    uc.reg_write(R::X0, o).ok();
    init_object(uc)
}

pub fn alloc_only(uc: &mut Uc) -> Action {
    let c = x(uc, 0);
    if let Some(imp) = find_method(uc, c, "allocWithZone:", true) {
        let s = sel_ptr(uc, "allocWithZone:");
        return Action::Call { target: imp, args: [c, s, 0, 0, 0, 0], x8: 0, x20: 0, then: None };
    }
    Action::Ret(alloc_instance(uc, c))
}

#[allow(dead_code)]
fn unused(uc: &mut Uc) { let _ = uc.reg_read(R::X0); }

fn app_class_named(uc: &mut Uc, name: &str) -> Option<u64> {
    uc.get_data_mut().objc.classes.iter().find(|(_, i)| i.name == name).map(|(a, _)| *a)
}

pub fn demander_orientation(uc: &mut Uc) -> Option<Action> {
    const SELECTEUR: &str = "application:supportedInterfaceOrientationsForWindow:";
    let mut classes: Vec<u64> = uc.get_data().objc.classes.keys().copied().collect();
    classes.sort_unstable();
    let (classe, imp) = classes.into_iter().find_map(|c| find_method(uc, c, SELECTEUR, false).map(|imp| (c, imp)))?;
    let delegue = alloc_instance(uc, classe);
    let sel = sel_ptr(uc, SELECTEUR);
    Some(Action::Call { target: imp, args: [delegue, sel, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(crate::uikit::orientation_recue) })
}

pub fn ui_application_main(uc: &mut Uc) -> Action {
    let name = crate::foundation::str_of(uc, x(uc, 3)).unwrap_or_default();
    let class = match app_class_named(uc, &name) { Some(c) => c, None => return Action::Ret(0) };
    let delegate = alloc_instance(uc, class);
    let sel = sel_ptr(uc, "application:didFinishLaunchingWithOptions:");
    match find_method(uc, class, "application:didFinishLaunchingWithOptions:", false) {
        Some(imp) => Action::Call { target: imp, args: [delegate, sel, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(|_| Action::Ret(0)) },
        None => Action::Ret(0),
    }
}

fn classe_de(uc: &mut Uc, o: u64) -> u64 {
    if o == 0 { return 0; }
    let isa = rd_u64(uc, o) & PTR_MASK;
    if isa != 0 || !uc.get_data().objc.classes.contains_key(&o) { return isa; }
    let meta = crate::hle::alloc(uc, 40, 16);
    wr_u64(uc, o, meta);
    meta
}

fn side_of(uc: &mut Uc, cls: u64) -> (u64, bool) {
    if cls == 0 || uc.get_data_mut().objc.classes.contains_key(&cls) {
        return (cls, false);
    }
    let keys: Vec<u64> = uc.get_data_mut().objc.classes.keys().copied().collect();
    let meta = keys.into_iter().find(|c| rd_u64(uc, *c) & PTR_MASK == cls);
    (meta.unwrap_or(cls), meta.is_some())
}

fn method_object(uc: &mut Uc, sel: u64, types: u64, imp: u64) -> u64 {
    let m = crate::hle::alloc(uc, 24, 8);
    for (i, v) in [sel, types, imp].iter().enumerate() { wr_u64(uc, m + 8 * i as u64, *v); }
    m
}

pub fn get_class(uc: &mut Uc) -> Action {
    let name = rd_cstr(uc, x(uc, 0));
    Action::Ret(app_class_named(uc, &name).unwrap_or(0))
}

pub fn class_get_name(uc: &mut Uc) -> Action {
    let (c, _) = side_of(uc, x(uc, 0));
    let name = uc.get_data_mut().objc.classes.get(&c).map(|i| i.name.clone()).or_else(|| host_class_name(uc, c)).unwrap_or_default();
    let p = crate::hle::alloc(uc, name.len() as u64 + 1, 1);
    uc.mem_write(p, name.as_bytes()).ok();
    Action::Ret(p)
}

pub fn class_get_superclass(uc: &mut Uc) -> Action {
    let (c, meta) = side_of(uc, x(uc, 0));
    let sup = uc.get_data_mut().objc.classes.get(&c).map(|i| i.superclass).unwrap_or(0);
    Action::Ret(if meta && sup != 0 { rd_u64(uc, sup) & PTR_MASK } else { sup })
}

pub fn class_get_class_method(uc: &mut Uc) -> Action {
    let (c, _) = side_of(uc, x(uc, 0));
    let sel = x(uc, 1);
    let name = rd_cstr(uc, sel);
    match find_method(uc, c, &name, true) {
        Some(imp) => Action::Ret(method_object(uc, sel, 0, imp)),
        None => Action::Ret(0),
    }
}

pub fn method_get_type_encoding(uc: &mut Uc) -> Action {
    let m = x(uc, 0);
    let t = rd_u64(uc, m + 8);
    if t != 0 { return Action::Ret(t); }
    let sel = rd_cstr(uc, rd_u64(uc, m));
    let args = sel.matches(':').count() as u64;
    let total = 16 + 8 * args;
    let mut e = format!("@{total}@0:8");
    for k in 0..args { e.push_str(&format!("@{}", 16 + 8 * k)); }
    let mut b = e.into_bytes();
    b.push(0);
    let p = crate::hle::alloc(uc, b.len() as u64, 1);
    uc.mem_write(p, &b).ok();
    wr_u64(uc, m + 8, p);
    Action::Ret(p)
}

pub fn class_add_method(uc: &mut Uc) -> Action {
    let (c, meta) = side_of(uc, x(uc, 0));
    let name = rd_cstr(uc, x(uc, 1));
    let imp = x(uc, 2);
    if let Some(info) = uc.get_data_mut().objc.classes.get_mut(&c) {
        let table = if meta { &mut info.cmethods } else { &mut info.imethods };
        if table.contains_key(&name) { return Action::Ret(0); }
        table.insert(name, imp);
        return Action::Ret(1);
    }
    Action::Ret(0)
}

pub fn class_copy_method_list(uc: &mut Uc) -> Action {
    let (c, meta) = side_of(uc, x(uc, 0));
    let out_count = x(uc, 1);
    let list: Vec<(String, u64)> = match uc.get_data_mut().objc.classes.get(&c) {
        Some(i) => (if meta { &i.cmethods } else { &i.imethods }).iter().map(|(k, v)| (k.clone(), *v)).collect(),
        None => vec![],
    };
    if out_count != 0 { uc.mem_write(out_count, &(list.len() as u32).to_le_bytes()).ok(); }
    if list.is_empty() { return Action::Ret(0); }
    let arr = crate::hle::alloc(uc, 8 * list.len() as u64 + 8, 8);
    for (i, (n, imp)) in list.iter().enumerate() {
        let sel = sel_ptr(uc, n);
        let m = method_object(uc, sel, 0, *imp);
        wr_u64(uc, arr + 8 * i as u64, m);
    }
    Action::Ret(arr)
}

pub fn get_associated_object(uc: &mut Uc) -> Action {
    let k = (x(uc, 0), x(uc, 1));
    Action::Ret(uc.get_data_mut().objc.assoc.get(&k).copied().unwrap_or(0))
}

pub fn set_associated_object(uc: &mut Uc) -> Action {
    let k = (x(uc, 0), x(uc, 1));
    let v = x(uc, 2);
    uc.get_data_mut().objc.assoc.insert(k, v);
    Action::Void
}

fn canon_protocol(uc: &mut Uc, p: u64) -> u64 {
    let name = rd_cstr(uc, rd_u64(uc, p + 8) & ADRESSE_MASK);
    if let Some(c) = uc.get_data_mut().objc.protocols.get(&name) { return *c; }
    uc.get_data_mut().objc.protocols.insert(name, p);
    p
}

pub fn get_protocol(uc: &mut Uc) -> Action {
    let name = rd_cstr(uc, x(uc, 0));
    if let Some(p) = uc.get_data_mut().objc.protocols.get(&name) { return Action::Ret(*p); }
    let p = crate::hle::alloc(uc, 32, 8);
    let mut bytes = name.clone().into_bytes();
    bytes.push(0);
    let n = crate::hle::alloc(uc, bytes.len() as u64, 1);
    uc.mem_write(n, &bytes).ok();
    wr_u64(uc, p + 8, n);
    uc.get_data_mut().objc.protocols.insert(name, p);
    Action::Ret(p)
}

pub fn class_add_protocol(uc: &mut Uc) -> Action {
    let (c, _) = side_of(uc, x(uc, 0));
    let p = canon_protocol(uc, x(uc, 1));
    if let Some(i) = uc.get_data_mut().objc.classes.get_mut(&c) {
        if !i.protocols.contains(&p) { i.protocols.push(p); }
    }
    Action::Ret(1)
}

fn write_pointer_array(uc: &mut Uc, list: &[u64], out_count: u64) -> Action {
    if out_count != 0 { uc.mem_write(out_count, &(list.len() as u32).to_le_bytes()).ok(); }
    if list.is_empty() { return Action::Ret(0); }
    let arr = crate::hle::alloc(uc, 8 * list.len() as u64 + 8, 8);
    for (i, v) in list.iter().enumerate() { wr_u64(uc, arr + 8 * i as u64, *v); }
    wr_u64(uc, arr + 8 * list.len() as u64, 0);
    Action::Ret(arr)
}

pub fn object_get_class(uc: &mut Uc) -> Action {
    let o = x(uc, 0);
    Action::Ret(classe_de(uc, o))
}

pub fn sel_register_name(uc: &mut Uc) -> Action {
    let name = rd_cstr(uc, x(uc, 0));
    Action::Ret(sel_ptr(uc, &name))
}

pub fn method_get_name(uc: &mut Uc) -> Action {
    Action::Ret(rd_u64(uc, x(uc, 0)))
}

pub fn copy_protocol_list(uc: &mut Uc) -> Action {
    let (c, _) = side_of(uc, x(uc, 0));
    let list = uc.get_data_mut().objc.classes.get(&c).map(|i| i.protocols.clone()).unwrap_or_default();
    write_pointer_array(uc, &list, x(uc, 1))
}

pub fn protocol_copy_protocol_list(uc: &mut Uc) -> Action {
    let p = x(uc, 0);
    let plist = rd_u64(uc, p + 16) & PTR_MASK;
    let mut list = vec![];
    if plist != 0 {
        let n = rd_u64(uc, plist);
        for k in 0..n.min(256) {
            let pr = rd_u64(uc, plist + 8 + k * 8) & PTR_MASK;
            list.push(canon_protocol(uc, pr));
        }
    }
    write_pointer_array(uc, &list, x(uc, 1))
}

pub fn protocol_get_name(uc: &mut Uc) -> Action {
    Action::Ret(rd_u64(uc, x(uc, 0) + 8) & ADRESSE_MASK)
}

pub fn thread_specific_get(uc: &mut Uc) -> Action {
    let k = (u64::MAX - uc.get_data().fils.courant() as u64, x(uc, 0));
    Action::Ret(uc.get_data_mut().objc.assoc.get(&k).copied().unwrap_or(0))
}

pub fn thread_specific_set(uc: &mut Uc) -> Action {
    let (k, v) = ((u64::MAX - uc.get_data().fils.courant() as u64, x(uc, 0)), x(uc, 1));
    uc.get_data_mut().objc.assoc.insert(k, v);
    Action::Ret(0)
}

pub fn allocate_class_pair(uc: &mut Uc) -> Action {
    let sup = x(uc, 0);
    let name = rd_cstr(uc, x(uc, 1));
    let c = crate::hle::alloc(uc, 0x60, 16);
    let m = crate::hle::alloc(uc, 0x60, 16);
    let ro = crate::hle::alloc(uc, 0x48, 8);
    let n = crate::hle::alloc(uc, name.len() as u64 + 1, 1);
    uc.mem_write(n, name.as_bytes()).ok();
    wr_u64(uc, ro + 24, n);
    wr_u64(uc, c, m);
    wr_u64(uc, c + 8, sup);
    wr_u64(uc, c + 32, ro);
    wr_u64(uc, m, m);
    let size = if sup == 0 { 8 } else { instance_size(uc, sup) };
    uc.get_data_mut().objc.classes.insert(c, Class { name, superclass: sup, inst_size: size, inst_start: size, ..Default::default() });
    Action::Ret(c)
}

pub fn class_add_ivar(uc: &mut Uc) -> Action {
    let (c, _) = side_of(uc, x(uc, 0));
    let name = rd_cstr(uc, x(uc, 1));
    let (size, align) = (x(uc, 2), x(uc, 3) & 0xff);
    let Some(info) = uc.get_data_mut().objc.classes.get(&c).cloned() else { return Action::Ret(0) };
    let cur = instance_size(uc, c).max(info.inst_size);
    let a = 1u64 << align.min(6);
    let off = cur.div_ceil(a) * a;
    if let Some(i) = uc.get_data_mut().objc.classes.get_mut(&c) { i.inst_size = off + size; i.inst_start = i.inst_start.min(off + size); }
    uc.get_data_mut().objc.ivars.insert((c, name), off);
    Action::Ret(1)
}

pub fn class_get_instance_variable(uc: &mut Uc) -> Action {
    let (mut c, _) = side_of(uc, x(uc, 0));
    let name = rd_cstr(uc, x(uc, 1));
    for _ in 0..64 {
        if let Some(off) = uc.get_data_mut().objc.ivars.get(&(c, name.clone())).copied() {
            let cell = crate::hle::alloc(uc, 16, 8);
            uc.mem_write(cell + 8, &(off as u32).to_le_bytes()).ok();
            wr_u64(uc, cell, cell + 8);
            return Action::Ret(cell);
        }
        let Some(info) = uc.get_data_mut().objc.classes.get(&c).cloned() else { break };
        let ro = rd_u64(uc, c + 32) & PTR_MASK;
        let list = rd_u64(uc, ro + 48) & PTR_MASK;
        if list != 0 {
            let n = rd_u32(uc, list + 4) as u64;
            for k in 0..n.min(512) {
                let e = list + 8 + k * 32;
                if rd_cstr(uc, rd_u64(uc, e + 8) & ADRESSE_MASK) == name {
                    let cell = crate::hle::alloc(uc, 8, 8);
                    wr_u64(uc, cell, rd_u64(uc, e) & PTR_MASK);
                    return Action::Ret(cell);
                }
            }
        }
        c = info.superclass;
    }
    Action::Ret(0)
}

pub fn ivar_get_offset(uc: &mut Uc) -> Action {
    let cell = rd_u64(uc, x(uc, 0)) & PTR_MASK;
    Action::Ret(rd_i32(uc, cell) as u64)
}

pub fn class_is_meta(uc: &mut Uc) -> Action {
    let c = x(uc, 0);
    let keys: Vec<u64> = uc.get_data_mut().objc.classes.keys().copied().collect();
    Action::Ret(keys.into_iter().any(|k| rd_u64(uc, k) & PTR_MASK == c) as u64)
}

pub fn class_get_instance_method(uc: &mut Uc) -> Action {
    let (c, meta) = side_of(uc, x(uc, 0));
    let selp = x(uc, 1);
    let sel = rd_cstr(uc, selp);
    let enc = match sel.as_str() {
        "alloc" | "new" | "description" | "debugDescription" | "init" | "self" | "copy" | "mutableCopy" | "class" | "superclass" => Some("@16@0:8"),
        "allocWithZone:" => Some("@24@0:8^{_NSZone=}16"),
        "hash" => Some("Q16@0:8"),
        "_tryRetain" | "_isDeallocating" | "allowsWeakReference" | "retainWeakReference" => Some("c16@0:8"),
        "isEqual:" => Some("c24@0:8@16"),
        "retain" | "autorelease" => Some("@16@0:8"),
        "release" | "dealloc" => Some("v16@0:8"),
        _ => None,
    };
    let imp = find_method(uc, c, &sel, meta);
    if imp.is_none() && enc.is_none() { return Action::Ret(0); }
    let types = match enc {
        Some(e) => {
            let mut b = e.as_bytes().to_vec();
            b.push(0);
            let t = crate::hle::alloc(uc, b.len() as u64, 1);
            uc.mem_write(t, &b).ok();
            t
        }
        None => 0,
    };
    Action::Ret(method_object(uc, selp, types, imp.unwrap_or(0)))
}

pub fn object_get_class_name(uc: &mut Uc) -> Action {
    let o = x(uc, 0);
    let c = rd_u64(uc, o) & PTR_MASK;
    let n = class_name(uc, c);
    let p = crate::hle::alloc(uc, n.len() as u64 + 1, 1);
    uc.mem_write(p, n.as_bytes()).ok();
    Action::Ret(p)
}

fn protocol_find_method(uc: &mut Uc, proto: u64, sel: &str, required: bool, instance: bool, depth: u32) -> Option<u64> {
    if proto == 0 || depth > 8 { return None; }
    let slot = match (required, instance) { (true, true) => 0u64, (true, false) => 1, (false, true) => 2, (false, false) => 3 };
    let size = rd_u32(uc, proto + 64);
    let ext = if size >= 80 { rd_u64(uc, proto + 72) & PTR_MASK } else { 0 };
    let mut base = 0u64;
    for k in 0..4u64 {
        let list = rd_u64(uc, proto + 24 + 8 * k) & PTR_MASK;
        let count = if list == 0 { 0 } else { rd_u32(uc, list + 4) as u64 };
        if k == slot && list != 0 {
            let small = rd_u32(uc, list) & 0x8000_0000 != 0;
            let ent = if small { 12 } else { 24 };
            for i in 0..count.min(4096) {
                let e = list + 8 + i * ent;
                let (name, types) = if small {
                    let off = rd_i32(uc, e);
                    let p = rd_u64(uc, (e as i64 + off) as u64);
                    let mut n = rd_cstr(uc, p);
                    if !printable(&n) { n = rd_cstr(uc, (e as i64 + off) as u64); }
                    (n, (e as i64 + 4 + rd_i32(uc, e + 4)) as u64)
                } else {
                    (rd_cstr(uc, rd_u64(uc, e)), rd_u64(uc, e + 8))
                };
                if name == sel {
                    let t = if ext != 0 { rd_u64(uc, ext + 8 * (base + i)) } else { types };
                    return Some(if t != 0 { t } else { types });
                }
            }
        }
        base += count;
    }
    let sup = rd_u64(uc, proto + 16) & PTR_MASK;
    if sup != 0 {
        let n = rd_u64(uc, sup);
        for k in 0..n.min(64) {
            let sp = rd_u64(uc, sup + 8 + k * 8) & PTR_MASK;
            if let Some(t) = protocol_find_method(uc, sp, sel, required, instance, depth + 1) { return Some(t); }
        }
    }
    None
}

pub fn protocol_get_method_description(uc: &mut Uc) -> Action {
    let (proto, selp) = (x(uc, 0), x(uc, 1));
    let (required, instance) = (x(uc, 2) & 0xff != 0, x(uc, 3) & 0xff != 0);
    let sel = rd_cstr(uc, selp);
    match protocol_find_method(uc, proto, &sel, required, instance, 0) {
        Some(t) => Action::Ret2(selp, t),
        None => Action::Ret2(0, 0),
    }
}

#[cfg(test)]
mod tests_noms {
    use super::*;

    #[test]
    fn un_nom_de_protocole_non_aligne_est_lu_en_entier() {
        let mut uc = unicorn_engine::Unicorn::new_with_data(unicorn_engine::unicorn_const::Arch::ARM64, unicorn_engine::unicorn_const::Mode::LITTLE_ENDIAN, crate::emu::Host::default()).unwrap();
        uc.mem_map(0x10000, 0x1000, unicorn_engine::unicorn_const::Prot::ALL).unwrap();
        uc.mem_write(0x10105, b"Rappel\0").unwrap();
        wr_u64(&mut uc, 0x10008, 0x10105);
        uc.reg_write(unicorn_engine::RegisterARM64::X0, 0x10000).unwrap();
        let Action::Ret(nom) = protocol_get_name(&mut uc) else { panic!() };
        assert_eq!(rd_cstr(&uc, nom), "Rappel");
    }
}

#[cfg(test)]
mod tests_de_parente {
    use super::{classe_de, nom_descend_de, side_of};

    #[test]
    fn chaque_classe_hote_a_sa_propre_metaclasse() {
        use unicorn_engine::unicorn_const::{Arch, Mode, Prot};
        const BASE: u64 = 0x2_0000_0000;
        let mut uc = unicorn_engine::Unicorn::new_with_data(Arch::ARM64, Mode::LITTLE_ENDIAN, crate::emu::Host::default()).unwrap();
        uc.mem_map(BASE, 0x10_0000, Prot::ALL).unwrap();
        uc.get_data_mut().heap_next = BASE + 0x1000;
        let (a, b) = (super::host_class(&mut uc, "NSString"), super::host_class(&mut uc, "NSEnumerator"));
        let (ma, mb) = (classe_de(&mut uc, a), classe_de(&mut uc, b));
        assert!(ma != 0 && mb != 0 && ma != mb);
        assert_eq!(classe_de(&mut uc, a), ma);
        assert_eq!(side_of(&mut uc, mb), (b, true));
        assert_eq!(side_of(&mut uc, 0), (0, false));
    }

    #[test]
    fn une_classe_mutable_descend_de_sa_classe_immuable() {
        assert!(nom_descend_de("NSMutableCharacterSet", "NSCharacterSet"));
        assert!(nom_descend_de("NSString", "NSObject"));
        assert!(!nom_descend_de("NSCharacterSet", "NSMutableCharacterSet"));
        assert!(!nom_descend_de("NSMutableArray", "NSString"));
    }
}
