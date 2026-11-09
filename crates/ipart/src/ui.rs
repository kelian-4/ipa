use crate::hle::{alloc, rd_u64, size_of_meta, wr_u64, x, Action, Handler, Uc};
use unicorn_engine::RegisterARM64 as R;

#[derive(Clone, Default, Debug)]
pub struct Node {
    pub kind: String,
    pub text: String,
    pub value: String,
    pub aux: Vec<u64>,
    pub font: u64,
    pub mods: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum UiItem {
    Stack(String, f64),
    Group,
    Pad([f64; 4]),
    Frame(Option<f64>),
    Mod(String),
    Leaf(Node),
    EnvFont(Node),
    EnvColor(Node),
}

#[derive(Clone, Debug)]
pub enum Event {
    Tap(usize),
    Type(usize, String),
}

pub const BINDING_MAGIC: u64 = 0xB1D1_B1D1_B1D1_B1D1;

pub fn new_node(uc: &mut Uc, kind: &str, text: &str, aux: Vec<u64>) -> u64 {
    let p = alloc(uc, 16, 16);
    wr_u64(uc, p, 0x4e4f_4445);
    if uc.get_data_mut().trace { eprintln!("[noeud] {kind} {text:?} -> {p:#x}"); }
    uc.get_data_mut().nodes.insert(p, Node { kind: kind.into(), text: text.into(), aux, ..Default::default() });
    p
}

pub fn swift_string(uc: &Uc, w0: u64, w1: u64) -> String {
    if (w1 >> 60) & 0xe == 0xe {
        let n = ((w1 >> 56) & 0xf) as usize;
        let mut b = [0u8; 16];
        b[..8].copy_from_slice(&w0.to_le_bytes());
        b[8..].copy_from_slice(&w1.to_le_bytes());
        return String::from_utf8_lossy(&b[..n.min(15)]).into_owned();
    }
    let n = (w0 & 0xffff_ffff_ffff) as usize;
    let addr = (w1 & 0x0fff_ffff_ffff_ffff) + 0x20;
    if n == 0 || n > 4096 { return String::new(); }
    let mut b = vec![0u8; n];
    uc.mem_read(addr, &mut b).ok();
    String::from_utf8_lossy(&b).into_owned()
}

fn find_node(uc: &mut Uc) -> Option<u64> {
    let mut cands: Vec<u64> = (0..4).map(|i| x(uc, i)).collect();
    cands.push(uc.reg_read(R::X20).unwrap());
    let h = uc.get_data_mut();
    cands.into_iter().find(|c| h.nodes.contains_key(c))
}

fn add_mod(uc: &mut Uc, name: &str) {
    let out = uc.reg_read(R::X8).unwrap();
    let selfp = uc.reg_read(R::X20).unwrap();
    let mut b = vec![0u8; 4096];
    uc.mem_read(selfp, &mut b).ok();
    let buf = alloc(uc, 4112, 16);
    uc.mem_write(buf, &b).ok();
    let p = new_node(uc, "Mod", name, vec![buf]);
    wr_u64(uc, out, p);
}

pub fn lookup(name: &str) -> Option<Handler> {
    if !name.starts_with("_$s7SwiftUI") && !name.starts_with("_swift_getOpaque") { return None; }
    Some(match name {
        "_swift_getOpaqueTypeConformance" | "_swift_getOpaqueTypeConformance2" => |uc| {
            let key = "opaque_wt".to_string();
            if let Some(w) = uc.get_data_mut().gmetas.get(&key) { return Action::Ret(*w); }
            let w = alloc(uc, 256, 16);
            uc.get_data_mut().gmetas.insert(key, w);
            Action::Ret(w)
        },
        n if n.contains("19HorizontalAlignmentV6center") => |_| Action::Ret(1),
        n if n.contains("9AlignmentV6center") => |_| Action::Ret2(1, 1),
        n if n.contains("5ImageV10systemName") => |uc| {
            let s = swift_string(uc, x(uc, 0), x(uc, 1));
            Action::Ret(new_node(uc, "Image", &s, vec![]))
        },
        n if n.contains("4FontV6system4size") => |uc| {
            let sz = uc.reg_read(R::D0).unwrap_or(0);
            Action::Ret(new_node(uc, "Font", "system", vec![sz, 0]))
        },
        n if n.contains("4FontV6title2") => |uc| Action::Ret(new_node(uc, "Font", "title2", vec![])),
        n if n.contains("4FontV4bold") => |uc| {
            let p = find_node(uc).unwrap_or(0);
            if let Some(nd) = uc.get_data_mut().nodes.get_mut(&p) { nd.aux.push(1); }
            Action::Ret(p)
        },
        "_$s7SwiftUI5ColorV6orangeACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "orange", vec![])),
        "_$s7SwiftUI5ColorV3redACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "red", vec![])),
        "_$s7SwiftUI5ColorV5greenACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "green", vec![])),
        "_$s7SwiftUI5ColorV4grayACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "gray", vec![])),
        n if n.contains("5ColorV06accent") => |uc| Action::Ret(new_node(uc, "Color", "accent", vec![])),
        n if n.contains("18LocalizedStringKeyV13stringLiteral") => |uc| {
            uc.reg_write(R::X2, 0).ok();
            Action::Void
        },
        n if n.contains("4TextV_9tableName") => |uc| {
            let s = swift_string(uc, x(uc, 0), x(uc, 1));
            let p = new_node(uc, "Text", &s, vec![]);
            uc.reg_write(R::X0, p).ok();
            for r in [R::X1, R::X2, R::X3] { uc.reg_write(r, 0).ok(); }
            Action::Void
        },
        n if n.contains("4TextV4fonty") => |uc| {
            let f = x(uc, 0);
            let (t, b, c, d) = (x(uc, 1), x(uc, 2), x(uc, 3), x(uc, 4));
            if let Some(nd) = uc.get_data_mut().nodes.get_mut(&t) { nd.font = f; }
            for (r, v) in [(R::X0, t), (R::X1, b), (R::X2, c), (R::X3, d)] { uc.reg_write(r, v).ok(); }
            Action::Void
        },
        n if n.contains("17EnvironmentObjectV14projectedValue") => |uc| Action::Ret(x(uc, 0)),
        n if n.contains("17EnvironmentObjectV7WrapperV13dynamicMember") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let (kp, obj) = (x(uc, 0), x(uc, 1));
            for (i, v) in [obj, kp, BINDING_MAGIC, 0].iter().enumerate() { wr_u64(uc, out + 8 * i as u64, *v); }
            Action::Void
        },
        n if n.contains("5StateV14projectedValue") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let s = uc.reg_read(R::X20).unwrap();
            for (i, v) in [s, 0, BINDING_MAGIC, 0].iter().enumerate() { wr_u64(uc, out + 8 * i as u64, *v); }
            Action::Void
        },
        n if n.contains("9TextFieldVA2A0C0VRszrlE_4text") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let s = swift_string(uc, x(uc, 0), x(uc, 1));
            let mut bind = (0, 0);
            for i in 0..6u32 {
                if x(uc, i + 2) == BINDING_MAGIC { bind = (x(uc, i), x(uc, i + 1)); break; }
            }
            let p = new_node(uc, "TextField", &s, vec![bind.0, bind.1]);
            wr_u64(uc, out, p);
            Action::Void
        },
        n if n.contains("27RoundedBorderTextFieldStyleVACycfC") || n.contains("28BorderedProminentButtonStyleVACycfC") || n.contains("27TextInputAutocapitalizationV5never") => |_| Action::Void,
        n if n.contains("14textFieldStyle") => |uc| { add_mod(uc, "textFieldStyle"); Action::Void },
        n if n.contains("12keyboardType") => |uc| { add_mod(uc, "keyboardType"); Action::Void },
        n if n.contains("21disableAutocorrection") => |uc| { add_mod(uc, "disableAutocorrection"); Action::Void },
        n if n.contains("27textInputAutocapitalization") => |uc| { add_mod(uc, "autocapitalization"); Action::Void },
        n if n.contains("11buttonStyle") => |uc| { add_mod(uc, "buttonStyle"); Action::Void },
        n if n.contains("ViewPAAE5sheet") => |uc| { add_mod(uc, "sheet"); Action::Void },
        n if n.contains("16_FlexFrameLayoutV8minWidth") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            for i in 0..6u32 { wr_u64(uc, out + 8 * i as u64, x(uc, i)); }
            Action::Void
        },
        n if n.contains("6ButtonV6action5label") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let (af, ac, lf, lc, lm) = (x(uc, 0), x(uc, 1), x(uc, 2), x(uc, 3), x(uc, 4));
            let sz = if lm > 0x2_0000_0000 { size_of_meta(uc, lm) } else { 64 };
            let lb = alloc(uc, sz + 128, 16);
            let p = new_node(uc, "Button", "", vec![af, ac, lf, lc, lm, lb]);
            wr_u64(uc, out, p);
            Action::Call { target: lf, args: [0, 0, 0, 0, 0, 0], x8: lb, x20: lc, then: Some(|_| Action::Void) }
        },
        n if n.contains("5LabelVA2A4TextV") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let t = swift_string(uc, x(uc, 0), x(uc, 1));
            let ic = swift_string(uc, x(uc, 4), x(uc, 5));
            let p = new_node(uc, "Label", &t, vec![]);
            if let Some(nd) = uc.get_data_mut().nodes.get_mut(&p) { nd.mods.push(format!("icone:{ic}")); }
            wr_u64(uc, out, p);
            Action::Void
        },
        n if n.contains("4FontV") && n.ends_with("ACvgZ") => |uc| {
            let name = uc.get_data_mut().cur_name.clone();
            let i = name.find("4FontV").unwrap() + 6;
            let digits: String = name[i..].chars().take_while(|c| c.is_ascii_digit()).collect();
            let len: usize = digits.parse().unwrap_or(0);
            let nm = name[i + digits.len()..i + digits.len() + len].to_string();
            Action::Ret(new_node(uc, "Font", &nm, vec![]))
        },
        n if n.contains("4EdgeO3SetV") => |uc| {
            let name = uc.get_data_mut().cur_name.clone();
            let v = if name.contains("8vertical") { 5 } else if name.contains("10horizontal") { 10 } else if name.contains("3all") { 15 } else if name.contains("3top") { 1 } else if name.contains("7leading") { 2 } else if name.contains("6bottom") { 4 } else { 8 };
            Action::Ret(v)
        },
        n if n.contains("10EdgeInsetsV4_all") => |uc| {
            let d = uc.reg_read(R::D0).unwrap_or(0);
            for r in [R::D0, R::D1, R::D2, R::D3] { uc.reg_write(r, d).ok(); }
            Action::Void
        },
        _ => return None,
    })
}
