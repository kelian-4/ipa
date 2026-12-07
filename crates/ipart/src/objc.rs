use crate::hle::{rd_cstr, rd_u64, wr_u64, x, Action, Uc};
use std::collections::HashMap;
use unicorn_engine::RegisterARM64 as R;

#[derive(Default, Clone)]
pub struct Class {
    pub name: String,
    pub superclass: u64,
    pub inst_size: u64,
    pub imethods: HashMap<String, u64>,
    pub cmethods: HashMap<String, u64>,
}

#[derive(Default)]
pub struct Objc {
    pub classes: HashMap<u64, Class>,
    pub classlist: (u64, u64),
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

pub fn load(uc: &mut Uc) {
    let (addr, size) = uc.get_data_mut().objc.classlist;
    for i in 0..size / 8 {
        let c = rd_u64(uc, addr + i * 8);
        let (isa, sup, data) = (rd_u64(uc, c), rd_u64(uc, c + 8), rd_u64(uc, c + 32) & PTR_MASK);
        let name = rd_cstr(uc, rd_u64(uc, data + 24));
        let inst_size = rd_u32(uc, data + 8) as u64;
        let mut cl = Class { name, superclass: sup, inst_size, ..Default::default() };
        for (s, imp) in method_list(uc, rd_u64(uc, data + 32)) { cl.imethods.insert(s, imp); }
        let mdata = rd_u64(uc, isa + 32) & PTR_MASK;
        for (s, imp) in method_list(uc, rd_u64(uc, mdata + 32)) { cl.cmethods.insert(s, imp); }
        if uc.get_data_mut().trace {
            eprintln!("[objc] classe {} @ {c:#x} super={sup:#x} taille={inst_size} i={:?} c={:?}", cl.name, cl.imethods.keys().collect::<Vec<_>>(), cl.cmethods.keys().collect::<Vec<_>>());
        }
        uc.get_data_mut().objc.classes.insert(c, cl);
    }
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
        let info = uc.get_data_mut().objc.classes.get(&class)?.clone();
        let m = if class_side { &info.cmethods } else { &info.imethods };
        if let Some(imp) = m.get(sel) { return Some(*imp); }
        class = info.superclass;
    }
    None
}

fn instance_size(uc: &mut Uc, class: u64) -> u64 {
    uc.get_data_mut().objc.classes.get(&class).map(|i| i.inst_size.max(8)).unwrap_or(16)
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
        (false, "init") | (false, "self") | (false, "retain") | (false, "autorelease") => Action::Ret(recv),
        (false, "release") | (false, "dealloc") => Action::Void,
        (false, "class") => Action::Ret(rd_u64(uc, recv) & PTR_MASK),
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

pub fn msg_send_super(uc: &mut Uc) -> Action {
    let (sp, selp) = (x(uc, 0), x(uc, 1));
    let recv = rd_u64(uc, sp);
    let cls = rd_u64(uc, sp + 8);
    let sel = rd_cstr(uc, selp);
    let sup = uc.get_data_mut().objc.classes.get(&cls).map(|i| i.superclass).unwrap_or(0);
    uc.reg_write(R::X0, recv).ok();
    if let Some(imp) = find_method(uc, sup, &sel, false) { return Action::Tail(imp); }
    let anc = host_ancestor(uc, sup);
    let cn = class_name(uc, cls);
    if let Some(a) = crate::uikit::msg(uc, recv, &cn, &anc, false, &sel) { return a; }
    if let Some(a) = nsobject_msg(uc, recv, false, &sel) { return a; }
    uc.get_data_mut().log.push(format!("[objc] super non géré : -[{anc} {sel}]"));
    Action::Ret(0)
}

pub fn alloc_init(uc: &mut Uc) -> Action {
    let c = x(uc, 0);
    let o = alloc_instance(uc, c);
    match find_method(uc, c, "init", false) {
        Some(imp) => { let s = sel_ptr(uc, "init"); Action::Call { target: imp, args: [o, s, 0, 0, 0, 0], x8: 0, x20: 0, then: None } }
        None => Action::Ret(o),
    }
}

pub fn alloc_only(uc: &mut Uc) -> Action {
    let c = x(uc, 0);
    Action::Ret(alloc_instance(uc, c))
}

#[allow(dead_code)]
fn unused(uc: &mut Uc) { let _ = uc.reg_read(R::X0); }

fn app_class_named(uc: &mut Uc, name: &str) -> Option<u64> {
    uc.get_data_mut().objc.classes.iter().find(|(_, i)| i.name == name).map(|(a, _)| *a)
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
