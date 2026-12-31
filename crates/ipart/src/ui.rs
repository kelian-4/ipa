use crate::hle::{alloc, in_app, rd_u64, size_of_meta, wr_u64, x, Action, Handler, Uc};
use unicorn_engine::RegisterARM64 as R;

#[derive(Clone, Debug)]
pub enum FormeCanvas {
    Rect(f64, f64, f64, f64),
    Ellipse(f64, f64, f64, f64),
    RRect(f64, f64, f64, f64, f64),
}

#[derive(Clone, Debug)]
pub enum RemplissageCanvas {
    Couleur(String),
    Lineaire { arrets: Vec<(f64, String)>, sx: f64, sy: f64, ex: f64, ey: f64 },
    Radial { arrets: Vec<(f64, String)>, cx: f64, cy: f64, r0: f64, r1: f64 },
}

#[derive(Clone, Debug)]
pub struct OpCanvas {
    pub forme: FormeCanvas,
    pub remplissage: RemplissageCanvas,
    pub opacite: f64,
    pub flou: f64,
    pub dx: f64,
    pub dy: f64,
}

#[derive(Clone, Debug, Default)]
pub struct CanvasDessin {
    pub largeur: f64,
    pub hauteur: f64,
    pub ops: Vec<OpCanvas>,
}

#[derive(Clone, Default, Debug)]
pub struct Node {
    pub kind: String,
    pub text: String,
    pub value: String,
    pub aux: Vec<u64>,
    pub font: u64,
    pub mods: Vec<String>,
    pub pad: Vec<crate::uikit::Op>,
    pub canvas: Option<CanvasDessin>,
}

#[derive(Clone, Debug)]
pub enum UiItem {
    Stack(String, f64),
    Group,
    Pad([f64; 4]),
    Frame(Option<f64>),
    Size(Option<f64>, Option<f64>),
    Ratio(f64),
    Mod(String),
    Leaf(Node),
    EnvFont(Node),
    EnvColor(String),
}

#[derive(Clone, Debug)]
pub enum Event {
    Onglet(usize),
    Tap(usize),
    Select(usize, Vec<u8>),
    Type(usize, String),
    Touch(u8, f64, f64),
    Tick(u64),
    Net(u64, Vec<u8>),
    NetState(u64, bool),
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

const SIZE_CLASS_COMPACT: u64 = 0;
const SCENE_PHASE_ACTIVE: u64 = 2;
const STORAGE_STRING: u64 = 0xA55A_0001;
const STORAGE_WORD: u64 = 0xA55A_0002;
const ENVIRONMENT_OBJECT_TAG: u64 = 2;
const ENVIRONMENT_VALUE_TAG: u64 = 1;

#[derive(Debug, PartialEq)]
enum StorageKind { Bool, Int, Double, Text }

fn storage_value_kind(name: &str) -> Option<StorageKind> {
    let at = name.find("ACy")? + 3;
    let tail = &name[at..];
    let end = tail.find('G')?;
    match &tail[..end] {
        "Sb" => Some(StorageKind::Bool),
        "Si" => Some(StorageKind::Int),
        "Sd" => Some(StorageKind::Double),
        "SS" => Some(StorageKind::Text),
        _ => None,
    }
}

pub fn resolve_environment_object(uc: &mut Uc, storage: u64, meta: u64) -> Option<u64> {
    let tag_at = storage + crate::hle::size_of_meta(uc, meta) - 1;
    let mut tag = [0u8; 1];
    uc.mem_read(tag_at, &mut tag).ok();
    if tag[0] as u64 != ENVIRONMENT_OBJECT_TAG { return None; }
    let object = rd_u64(uc, storage);
    let mut found = uc.get_data_mut().env_by_type.get(&object).copied();
    if found.is_none() {
        let wanted = crate::hle::desc_of(uc, object);
        let keys: Vec<(u64, u64)> = uc.get_data_mut().env_by_type.iter().map(|(k, v)| (*k, *v)).collect();
        found = keys.into_iter().find(|(k, _)| wanted != 0 && crate::hle::desc_of(uc, *k) == wanted).map(|(_, v)| v);
    }
    if uc.get_data_mut().trace { eprintln!("[env] type={object:#x} trouvé={found:x?} connus={:x?}", uc.get_data_mut().env_by_type.keys().collect::<Vec<_>>()); }
    found.map(|o| {
        wr_u64(uc, storage, o);
        uc.mem_write(tag_at, &[ENVIRONMENT_VALUE_TAG as u8]).ok();
        ENVIRONMENT_VALUE_TAG
    }).or(Some(ENVIRONMENT_OBJECT_TAG))
}

fn set_point(uc: &mut Uc, px: f64, py: f64) {
    uc.reg_write(unicorn_engine::RegisterARM64::D0, px.to_bits()).ok();
    uc.reg_write(unicorn_engine::RegisterARM64::D1, py.to_bits()).ok();
}

fn pass_self(uc: &mut Uc) {
    pass_self_with(uc, R::X1);
}

fn pass_self_with(uc: &mut Uc, meta_reg: R) {
    let out = uc.reg_read(R::X8).unwrap();
    let selfp = uc.reg_read(R::X20).unwrap();
    let m = uc.reg_read(meta_reg).unwrap_or(0);
    let sz = if m > 0x2_0000_0000 { size_of_meta(uc, m) } else { 8 }.min(65536) as usize;
    let mut b = vec![0u8; sz];
    uc.mem_read(selfp, &mut b).ok();
    if std::env::var("IPART_EV").is_ok() { eprintln!("[pass_self] self={selfp:#x} out={out:#x} sz={sz} {:02x?}", &b[..b.len().min(24)]); }
    uc.mem_write(out, &b).ok();
}

fn add_mod(uc: &mut Uc, name: &str) {
    add_mod_typed(uc, name, None);
}

fn add_mod_typed(uc: &mut Uc, name: &str, self_meta: Option<R>) {
    let out = uc.reg_read(R::X8).unwrap();
    let selfp = uc.reg_read(R::X20).unwrap();
    let m = self_meta.and_then(|r| uc.reg_read(r).ok()).unwrap_or(0);
    let sz = if m > 0x2_0000_0000 { size_of_meta(uc, m).clamp(64, 65536) } else { 4096 } as usize;
    let mut b = vec![0u8; sz];
    uc.mem_read(selfp, &mut b).ok();
    if std::env::var("IPART_EV").is_ok() { let tn = if m > 0x2_0000_0000 { crate::hle::type_name(uc, m) } else { String::new() }; eprintln!("[add_mod] {name} self={selfp:#x} sz={sz} meta={tn} {:02x?}", &b[..b.len().min(32)]); }
    let buf = alloc(uc, sz as u64 + 16, 16);
    uc.mem_write(buf, &b).ok();
    let mut aux = vec![buf];
    if self_meta.is_some() { aux.push(m); }
    let p = new_node(uc, "Mod", name, aux);
    wr_u64(uc, out, p);
    if std::env::var("IPART_EV").is_ok() { eprintln!("[add_mod-node] {name} node={p:#x} out={out:#x}"); }
}

fn tag_self_with(uc: &mut Uc, name: &str, meta_reg: R) {
    tag_self_aux(uc, "ModTag", name, meta_reg, vec![]);
}

fn tag_self_aux(uc: &mut Uc, kind: &str, name: &str, meta_reg: R, aux: Vec<u64>) {
    let out = uc.reg_read(R::X8).unwrap();
    let selfp = uc.reg_read(R::X20).unwrap();
    let m = uc.reg_read(meta_reg).unwrap_or(0);
    let sz = if m > 0x2_0000_0000 { size_of_meta(uc, m) } else { 8 }.min(65536) as usize;
    let mut b = vec![0u8; sz];
    uc.mem_read(selfp, &mut b).ok();
    uc.mem_write(out, &b).ok();
    let off = (sz as u64 + 7) & !7;
    let p = new_node(uc, kind, name, aux);
    wr_u64(uc, out + off, p);
}

fn nom_de_style(type_du_style: &str) -> &'static str {
    if type_du_style.contains("Prominent") { "prominent" }
    else if type_du_style.contains("BorderlessButtonStyle") || type_du_style.contains("DefaultButtonStyle") { "auto" }
    else if type_du_style.contains("BorderedButtonStyle") || type_du_style.contains("GlassButtonStyle") { "bordered" }
    else { "plain" }
}

fn style_de_bouton(uc: &mut Uc, meta: u64) -> &'static str {
    let importe = uc.get_data_mut().gmetas.iter().find(|(k, v)| **v == meta && k.starts_with("acc:")).map(|(k, _)| k.clone());
    let nom = match importe { Some(n) => n, None => crate::hle::type_name(uc, meta) };
    nom_de_style(&nom)
}

fn nom_de_style_picker(type_du_style: &str) -> &'static str {
    if type_du_style.contains("SegmentedPickerStyle") { "segmented" }
    else { "auto" }
}

fn style_de_picker(uc: &mut Uc, meta: u64) -> &'static str {
    let importe = uc.get_data_mut().gmetas.iter().find(|(k, v)| **v == meta && k.starts_with("acc:")).map(|(k, _)| k.clone());
    let nom = match importe { Some(n) => n, None => crate::hle::type_name(uc, meta) };
    nom_de_style_picker(&nom)
}

pub fn lookup(name: &str) -> Option<Handler> {
    if !name.starts_with("_$s7SwiftUI") && !name.starts_with("_swift_getOpaque") && !name.starts_with("_$s21DeveloperToolsSupport13ImageResourceV4name6bundle") { return None; }
    Some(match name {
        "_swift_getOpaqueTypeConformance" | "_swift_getOpaqueTypeConformance2" => |uc| {
            let key = "opaque_wt".to_string();
            if let Some(w) = uc.get_data_mut().gmetas.get(&key) { return Action::Ret(*w); }
            let w = alloc(uc, 256, 16);
            uc.get_data_mut().gmetas.insert(key, w);
            Action::Ret(w)
        },
        n if n.contains("17VerticalAlignmentV3top") => |_| Action::Ret(2),
        n if n.contains("17VerticalAlignmentV6bottom") => |_| Action::Ret(5),
        n if n.contains("17VerticalAlignmentV6center") => |_| Action::Ret(1),
        n if n.contains("19HorizontalAlignmentV6center") => |_| Action::Ret(1),
        n if n.contains("9AlignmentV6center") => |_| Action::Ret2(1, 1),
        n if n.contains("9AlignmentV10topLeading") => |_| Action::Ret2(2, 3),
        n if n.contains("9AlignmentV11topTrailing") => |_| Action::Ret2(2, 4),
        n if n.contains("9AlignmentV13bottomLeading") => |_| Action::Ret2(5, 3),
        n if n.contains("9AlignmentV14bottomTrailing") => |_| Action::Ret2(5, 4),
        n if n.contains("9AlignmentV3top") => |_| Action::Ret2(2, 1),
        n if n.contains("9AlignmentV6bottom") => |_| Action::Ret2(5, 1),
        n if n.contains("9AlignmentV7leading") => |_| Action::Ret2(1, 3),
        n if n.contains("9AlignmentV8trailing") => |_| Action::Ret2(1, 4),
        n if n.contains("5ImageV10systemName") => |uc| {
            let s = swift_string(uc, x(uc, 0), x(uc, 1));
            let p = new_node(uc, "Image", &s, vec![]);
            if let Some(nd) = uc.get_data_mut().nodes.get_mut(&p) { nd.mods.push("symbole".into()); }
            Action::Ret(p)
        },
        n if n.contains("13ImageResourceV4name6bundle") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            for i in 0..3u32 { wr_u64(uc, out + 8 * i as u64, x(uc, i)); }
            Action::Void
        },
        n if n.contains("5ImageV_6bundle") || n.contains("5ImageVyAC21DeveloperToolsSupport0C8ResourceVcfC") => |uc| {
            let ressource = uc.get_data().cur_name.contains("0C8ResourceVcfC");
            let s = if ressource { let r = x(uc, 0); swift_string(uc, rd_u64(uc, r), rd_u64(uc, r + 8)) } else { swift_string(uc, x(uc, 0), x(uc, 1)) };
            let p = new_node(uc, "Image", &s, vec![]);
            if let Some(nd) = uc.get_data_mut().nodes.get_mut(&p) { nd.mods.push("asset".into()); }
            Action::Ret(p)
        },
        n if n.contains("4FontV6system4size") => |uc| {
            let sz = uc.reg_read(R::D0).unwrap_or(0);
            Action::Ret(new_node(uc, "Font", "system", vec![sz, 0]))
        },
        n if n.contains("4FontV6title2") => |uc| Action::Ret(new_node(uc, "Font", "title2", vec![])),
        "_$s7SwiftUI4FontV6WeightV4boldAEvgZ" => |_| Action::Ret(7),
        "_$s7SwiftUI4FontV6WeightV8semiboldAEvgZ" => |_| Action::Ret(6),
        "_$s7SwiftUI22HierarchicalShapeStyleV7primaryACvgZ" => |_| Action::Ret(0),
        "_$s7SwiftUI22HierarchicalShapeStyleV9secondaryACvgZ" => |_| Action::Ret(1),
        "_$s7SwiftUI22HierarchicalShapeStyleV8tertiaryACvgZ" => |_| Action::Ret(2),
        "_$s7SwiftUI14TintShapeStyleVACycfC" | "_$s7SwiftUI19SeparatorShapeStyleVACycfC" => |_| Action::Void,
        "_$s7SwiftUI8MaterialV9ultraThinACvgZ" => |_| Action::Ret(0),
        "_$s7SwiftUI8MaterialV4thinACvgZ" => |_| Action::Ret(1),
        "_$s7SwiftUI8MaterialV7regularACvgZ" => |_| Action::Ret(2),
        "_$s7SwiftUI8MaterialV3barACvgZ" => |_| Action::Ret(3),
        n if n.contains("4FontV6weightyA2C6WeightVF") => |uc| {
            let p = find_node(uc).unwrap_or(0);
            if let Some(nd) = uc.get_data_mut().nodes.get_mut(&p) { nd.aux.push(1); }
            Action::Ret(p)
        },
        n if n.contains("5ImageV9resizable9capInsets") => |uc| {
            let direct = find_node(uc);
            let via: Vec<u64> = [R::X20, R::X1, R::X0].iter().map(|r| { let a = uc.reg_read(*r).unwrap_or(0); rd_u64(uc, a) }).collect();
            let found = direct.or_else(|| via.into_iter().find(|v| uc.get_data_mut().nodes.contains_key(v)));
            Action::Ret(found.unwrap_or(0))
        },
        n if n.contains("4TextV15foregroundStyle") => |uc| {
            let (style_ptr, t, b, c, d, style_meta) = (x(uc, 0), x(uc, 1), x(uc, 2), x(uc, 3), x(uc, 4), x(uc, 5));
            let sname = if style_meta > 0x1_0000_0000 { crate::hle::type_name(uc, style_meta) } else { String::new() };
            let mod_str = if sname.contains("HierarchicalShapeStyle") {
                let mut byte = [0u8; 1];
                if style_ptr > 0x1000 { uc.mem_read(style_ptr, &mut byte).ok(); }
                let niv = match byte[0] { 1 => "secondary", 2 => "tertiary", 3 => "quaternary", _ => "primary" };
                Some(format!("teinte:{niv}"))
            } else if sname.contains("TintShapeStyle") {
                Some("couleur:accent".into())
            } else if style_ptr > 0x1000 {
                let id = rd_u64(uc, style_ptr);
                uc.get_data().nodes.get(&id).filter(|n| n.kind == "Color" && !n.text.is_empty()).map(|n| format!("couleur:{}", n.text))
            } else {
                None
            };
            if let (Some(m), Some(nd)) = (mod_str, uc.get_data_mut().nodes.get_mut(&t)) {
                nd.mods.push(m);
            }
            for (r, v) in [(R::X0, t), (R::X1, b), (R::X2, c), (R::X3, d)] { uc.reg_write(r, v).ok(); }
            Action::Void
        },
        n if n.contains("4FontV4bold") => |uc| {
            let p = find_node(uc).unwrap_or(0);
            if let Some(nd) = uc.get_data_mut().nodes.get_mut(&p) { nd.aux.push(1); }
            Action::Ret(p)
        },
        "_$s7SwiftUI5GlassV7regularACvgZ" => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            if out > 0x1000 { wr_u64(uc, out, 1); Action::Void } else { Action::Ret(1) }
        },
        n if n.contains("ViewPAAE11glassEffect_2in") => |uc| {
            let (shape_ptr, shape_meta) = (x(uc, 1), x(uc, 3));
            let sname = if shape_meta > 0x1_0000_0000 { crate::hle::type_name(uc, shape_meta) } else { String::new() };
            let r = if sname.contains("RoundedRectangle") && shape_ptr > 0x1000 {
                f64::from_bits(rd_u64(uc, shape_ptr)).clamp(0.0, 1000.0)
            } else if sname.contains("Capsule") || sname.contains("Circle") {
                1000.0
            } else if sname.contains("Rectangle") {
                0.0
            } else {
                16.0
            };
            tag_self_with(uc, &format!("glassEffect={r:.2}"), R::X2);
            Action::Void
        },
        "_$s7SwiftUI5ColorV_5white7opacityA2C13RGBColorSpaceO_S2dtcfC" => crate::uikit::color_init_white,
        "_$s7SwiftUI5ColorV02uiC0ACSo7UIColorC_tcfC" => crate::uikit::color_from_uicolor,
        "_$s7SwiftUI5ColorV3hue10saturation10brightness7opacityACSd_S3dtcfC" => |uc| {
            let d = |uc: &Uc, r| f64::from_bits(uc.reg_read(r).unwrap_or(0));
            let (r, g, b) = hsb_vers_rvb(d(uc, R::D0), d(uc, R::D1), d(uc, R::D2));
            let a = d(uc, R::D3).clamp(0.0, 1.0);
            Action::Ret(new_node(uc, "Color", &format!("rgb:{r},{g},{b},{a}"), vec![]))
        },
        "_$s7SwiftUI5ColorV6orangeACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "orange", vec![])),
        "_$s7SwiftUI5ColorV5blackACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "black", vec![])),
        "_$s7SwiftUI5ColorV5whiteACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "white", vec![])),
        "_$s7SwiftUI5ColorV4blueACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "blue", vec![])),
        "_$s7SwiftUI5ColorV6yellowACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "yellow", vec![])),
        "_$s7SwiftUI5ColorV5clearACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "clear", vec![])),
        "_$s7SwiftUI5ColorV3redACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "red", vec![])),
        "_$s7SwiftUI5ColorV5greenACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "green", vec![])),
        "_$s7SwiftUI5ColorV4pinkACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "pink", vec![])),
        "_$s7SwiftUI5ColorV6purpleACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "purple", vec![])),
        "_$s7SwiftUI5ColorV6indigoACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "indigo", vec![])),
        "_$s7SwiftUI5ColorV4tealACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "teal", vec![])),
        "_$s7SwiftUI5ColorV4grayACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "gray", vec![])),
        "_$s7SwiftUI5ColorV7primaryACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "primary", vec![])),
        "_$s7SwiftUI5ColorV9secondaryACvgZ" => |uc| Action::Ret(new_node(uc, "Color", "secondary", vec![])),
        n if n.contains("5ColorV06accent") => |uc| Action::Ret(new_node(uc, "Color", "accent", vec![])),
        n if n.contains("18LocalizedStringKeyV13stringLiteral") => |uc| {
            uc.reg_write(R::X2, 0).ok();
            Action::Void
        },
        n if n.contains("4TextV_9tableName") => |uc| {
            if std::env::var("IPART_EV").is_ok() {
                for i in 0..4 { let a = x(uc, i); let mut b = [0u8; 32]; if a > 0x1000 { uc.mem_read(a, &mut b).ok(); } eprintln!("[text-arg] x{i}={a:#x} {b:02x?}"); }
            }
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
        n if n.contains("9LazyStateV14projectedValue") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let s = uc.reg_read(R::X20).unwrap();
            let rec = rd_u64(uc, s);
            let (ptr, mode) = if rec > 0x2_0000_0000 { (rec, 1) } else { (s, 2) };
            for (i, v) in [ptr, mode, BINDING_MAGIC, 0].iter().enumerate() { wr_u64(uc, out + 8 * i as u64, *v); }
            Action::Void
        },
        n if n.contains("EnvironmentValuesV19horizontalSizeClass") => |_| Action::Ret(SIZE_CLASS_COMPACT),
        "_$s7SwiftUI7TabRoleV6searchACvgZ" => |_| Action::Ret(0),
        n if n.contains("10TabContentP15_identifiedView") => |uc| {
            let (out, selfp) = (uc.reg_read(R::X8).unwrap(), uc.reg_read(R::X20).unwrap());
            let node = rd_u64(uc, selfp);
            wr_u64(uc, out, node);
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI3TabVAASHRzAA4ViewR_AaDR0_rlE_11systemImage5value") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let title = swift_string(uc, x(uc, 0), x(uc, 1));
            let icon = swift_string(uc, x(uc, 4), x(uc, 5));
            let sp = uc.reg_read(R::SP).unwrap();
            let mut words = vec![x(uc, 6), x(uc, 7)];
            for i in 0..10u64 { words.push(rd_u64(uc, sp + 8 * i)); }
            let at = words.iter().position(|w| in_app(uc, *w)).unwrap_or(0);
            let (lf, lc) = (words[at], words.get(at + 1).copied().unwrap_or(0));
            let lm = words.get(at + 3).copied().unwrap_or(0);
            let sz = if lm > 0x2_0000_0000 { size_of_meta(uc, lm) } else { 64 };
            let lb = alloc(uc, sz + 128, 16);
            let p = new_node(uc, "Container", &title, vec![0, 0, lf, lc, lm, lb]);
            if let Some(nd) = uc.get_data_mut().nodes.get_mut(&p) { nd.mods.push(format!("icone:{icon}")); }
            wr_u64(uc, out, p);
            Action::Call { target: lf, args: [0, 0, 0, 0, 0, 0], x8: lb, x20: lc, then: Some(|_| Action::Void) }
        },
        n if n.contains("8BindableVAARlzC11Observation10ObservableRzlE12wrappedValueACyxGx_tcfC") => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let v = x(uc, 0);
            if out != 0 { wr_u64(uc, out, v); }
            Action::Void
        },
        n if n.contains("10FocusStateVACySbGycSbRszrlufC") => |_| Action::Ret2(0, 0),
        n if n.contains("9LazyVGridV7columns9alignment7spacing11pinnedViews7content") => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let regs: Vec<u64> = (0..7).map(|i| x(uc, i)).collect();
            let colonnes = rd_u64(uc, regs[0] + 16).clamp(1, 16);
            wr_u64(uc, out, colonnes);
            wr_u64(uc, out + 8, regs[2]);
            wr_u64(uc, out + 16, regs[3] & 0xff);
            Action::Call { target: regs[5], args: [0, 0, 0, 0, 0, 0], x8: out + 32, x20: regs[6], then: Some(|_| Action::Void) }
        },
        n if n.contains("7TabViewV9selection7content") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let (lf, lc, lm) = (x(uc, 1), x(uc, 2), x(uc, 4));
            let sz = if lm > 0x2_0000_0000 { size_of_meta(uc, lm) } else { 64 };
            let lb = alloc(uc, sz + 128, 16);
            let p = new_node(uc, "Container", "TabView", vec![0, 0, lf, lc, lm, lb]);
            wr_u64(uc, out, p);
            Action::Call { target: lf, args: [0, 0, 0, 0, 0, 0], x8: lb, x20: lc, then: Some(|_| Action::Void) }
        },
        n if n.contains("28SidebarAdaptableTabViewStyleVACycfC") => |_| Action::Void,
        n if n.contains("ViewPAAE03tabC5Style") || n.contains("ViewPAAE03tabC13Customization") => |uc| { pass_self_with(uc, R::X1); Action::Void },
        n if n.contains("ViewPAAE03tabC16SidebarBottomBar7content") => |uc| { pass_self_with(uc, R::X2); Action::Void },
        n if n.contains("5StateV14projectedValue") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let s = uc.reg_read(R::X20).unwrap();
            let bx = rd_u64(uc, s);
            let ptr = if bx > 0x2_0000_0000 { bx } else { s };
            for (i, v) in [ptr, 0, BINDING_MAGIC, 0].iter().enumerate() { wr_u64(uc, out + 8 * i as u64, *v); }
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
        n if n.contains("27RoundedBorderTextFieldStyleVACycfC") || n.contains("28BorderedProminentButtonStyleVACycfC") || n.contains("19BorderedButtonStyleVACycfC") || n.contains("16PlainButtonStyleVACycfC") || n.contains("20SegmentedPickerStyleVACycfC") || n.contains("7DividerVACycfC") || n.contains("27TextInputAutocapitalizationV5never") => |_| Action::Void,
        n if n.contains("14textFieldStyle") => |uc| { add_mod(uc, "textFieldStyle"); Action::Void },
        n if n.contains("12keyboardType") => |uc| { let k = uc.reg_read(R::X0).unwrap_or(0); add_mod(uc, &format!("keyboardType={k}")); Action::Void },
        n if n.contains("21disableAutocorrection") => |uc| { add_mod(uc, "disableAutocorrection"); Action::Void },
        n if n.contains("27textInputAutocapitalization") => |uc| { add_mod(uc, "textInputAutocapitalization"); Action::Void },
        n if n.contains("11buttonStyle") => |uc| { let style = style_de_bouton(uc, x(uc, 2)); add_mod(uc, &format!("buttonStyle={style}")); Action::Void },
        n if n.starts_with("_$s7SwiftUI6PickerVA2A4TextVRszrlE_9selection7content") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let title = swift_string(uc, x(uc, 0), x(uc, 1));
            let mut bind = (0u64, 0u64);
            for i in 0..5u32 {
                if x(uc, i + 2) == BINDING_MAGIC { bind = (x(uc, i), x(uc, i + 1)); break; }
            }
            if bind.0 == 0 {
                for i in 2..5u32 {
                    let p = x(uc, i);
                    if p > 0x1_0000_0000 && rd_u64(uc, p + 16) == BINDING_MAGIC {
                        bind = (rd_u64(uc, p), rd_u64(uc, p + 8));
                        break;
                    }
                }
            }
            let (lf, lc, sm) = (x(uc, 5), x(uc, 6), x(uc, 7));
            let sp = uc.reg_read(R::SP).unwrap();
            let lm = rd_u64(uc, sp);
            let sz = if lm > 0x2_0000_0000 { size_of_meta(uc, lm) } else { 64 };
            let lb = alloc(uc, sz + 128, 16);
            let p = new_node(uc, "Picker", &title, vec![bind.0, bind.1, lf, lc, lm, lb, sm]);
            wr_u64(uc, out, p);
            if in_app(uc, lf) {
                Action::Call { target: lf, args: [0, 0, 0, 0, 0, 0], x8: lb, x20: lc, then: Some(|_| Action::Void) }
            } else {
                Action::Void
            }
        },
        n if n.starts_with("_$s7SwiftUI14NavigationLinkV11destination5label") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let (lf, lc, lm) = (x(uc, 1), x(uc, 2), x(uc, 3));
            let sz = if lm > 0x2_0000_0000 { size_of_meta(uc, lm) } else { 64 };
            let lb = alloc(uc, sz + 128, 16);
            let p = new_node(uc, "Container", "NavigationLink", vec![0, 0, lf, lc, lm, lb]);
            wr_u64(uc, out, p);
            if in_app(uc, lf) {
                Action::Call { target: lf, args: [0, 0, 0, 0, 0, 0], x8: lb, x20: lc, then: Some(|_| Action::Void) }
            } else {
                Action::Void
            }
        },
        n if n.contains("ViewPAAE11pickerStyle") => |uc| {
            let style = style_de_picker(uc, x(uc, 2));
            add_mod_typed(uc, &format!("pickerStyle={style}"), Some(R::X1));
            Action::Void
        },
        n if n.contains("ViewPAAE12labelsHidden") => |uc| { pass_self_with(uc, R::X0); Action::Void },
        n if n.starts_with("_$s7SwiftUI4ViewPAAE8modifieryAA15ModifiedContentVyxqd__Gqd__lF") => |uc| {
            let (modp, selfm, modm) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let (selfp, out) = (uc.reg_read(R::X20).unwrap(), uc.reg_read(R::X8).unwrap());
            let sz_s = if selfm > 0x2_0000_0000 { size_of_meta(uc, selfm).min(65536) } else { 8 };
            let sz_m = if modm > 0x2_0000_0000 { size_of_meta(uc, modm).min(65536) } else { 8 };
            let al_m = if modm > 0x2_0000_0000 { crate::hle::align_of_meta(uc, modm).max(1) } else { 8 };
            let mo = crate::hle::align_up(sz_s, al_m);
            let mut bs = vec![0u8; sz_s as usize];
            uc.mem_read(selfp, &mut bs).ok();
            uc.mem_write(out, &bs).ok();
            let mut bm = vec![0u8; sz_m as usize];
            if modp > 0x1000 { uc.mem_read(modp, &mut bm).ok(); }
            uc.mem_write(out + mo, &bm).ok();
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI18_TaskValueModifierV") && n.ends_with("cfC") => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let (vp, afp, ctx, vm) = (x(uc, 0), x(uc, 2), x(uc, 3), x(uc, 4));
            let sz = if vm > 0x2_0000_0000 { size_of_meta(uc, vm).clamp(1, 256) as usize } else { 8 };
            let mut raw = vec![0u8; sz];
            if vp > 0x1000 { uc.mem_read(vp, &mut raw).ok(); }
            let h = empreinte_octets(&raw);
            if out > 0x1000 {
                wr_u64(uc, out, afp);
                wr_u64(uc, out + 8, ctx);
                wr_u64(uc, out + 16, h);
                wr_u64(uc, out + 24, 0x7A5C_7A5C_7A5C_7A5C);
            }
            Action::Void
        },
        n if (n.starts_with("_$s7SwiftUI14_TaskModifier2V") || n.starts_with("_$s7SwiftUI19_TaskValueModifier2V")) && n.ends_with("cfC") => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let sp = uc.reg_read(R::SP).unwrap_or(0);
            let mut mots = Vec::with_capacity(14);
            for i in 0..8u32 { mots.push(x(uc, i)); }
            for i in 0..6u64 { mots.push(rd_u64(uc, sp + 8 * i)); }
            let mut afp = 0u64;
            let mut ctx = 0u64;
            for w in mots.windows(2) {
                if in_app(uc, w[0]) {
                    let rel = crate::hle::rd_u32(uc, w[0]) as i32 as i64;
                    let tgt = (w[0] as i64 + rel) as u64;
                    if in_app(uc, tgt) {
                        afp = w[0];
                        ctx = w[1];
                        break;
                    }
                }
            }
            let h = if uc.get_data().cur_name.contains("Value") && x(uc, 0) > 0x1000 {
                let mut raw = [0u8; 8];
                uc.mem_read(x(uc, 0), &mut raw).ok();
                empreinte_octets(&raw)
            } else {
                0
            };
            if out > 0x1000 {
                wr_u64(uc, out, afp);
                wr_u64(uc, out + 8, ctx);
                wr_u64(uc, out + 16, h);
                wr_u64(uc, out + 24, 0x7A5C_7A5C_7A5C_7A5C);
            }
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI23_GeometryActionModifierV") && n.ends_with("cfC") => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            if out > 0x1000 { uc.mem_write(out, &[0u8; 32]).ok(); }
            Action::Void
        },
        n if n.contains("ViewPAAE21navigationDestination4item11destination") => |uc| {
            pass_self_with(uc, R::X3);
            Action::Void
        },
        "_$s7SwiftUI19AccessibilityTraitsV8isHeaderACvgZ" => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            if out > 0x1000 { wr_u64(uc, out, 1); Action::Void } else { Action::Ret(1) }
        },
        n if n.contains("ViewPAAE22accessibilityAddTraits") => |uc| { pass_self_with(uc, R::X1); Action::Void },
        n if n.contains("10FocusStateV14projectedValue") => |uc| {
            let (selfp, out) = (uc.reg_read(R::X20).unwrap_or(0), uc.reg_read(R::X8).unwrap_or(0));
            if out > 0x1000 { wr_u64(uc, out, selfp); Action::Void } else { Action::Ret(selfp) }
        },
        n if n.contains("10FocusStateV12wrappedValuexvg") => |uc| {
            let (meta, out) = (x(uc, 0), uc.reg_read(R::X8).unwrap_or(0));
            let sz = if meta > 0x2_0000_0000 { size_of_meta(uc, meta).clamp(1, 256) } else { 1 } as usize;
            if out > 0x1000 {
                let b = vec![0u8; sz];
                uc.mem_write(out, &b).ok();
                if meta > 0x2_0000_0000 && crate::hle::type_name(uc, meta).starts_with("Optional<") && sz >= 2 {
                    uc.mem_write(out + (sz as u64 - 1), &[1u8]).ok();
                }
            }
            Action::Void
        },
        n if n.contains("ViewPAAE8onAppear7perform") => |uc| {
            let (f, c) = (x(uc, 0), x(uc, 1));
            pass_self_with(uc, R::X2);
            if in_app(uc, f) && uc.get_data_mut().appeared.insert((f, c)) {
                Action::Call { target: f, args: [0; 6], x8: 0, x20: c, then: Some(|_| Action::Void) }
            } else {
                Action::Void
            }
        },
        n if n.contains("ViewPAAE11onDisappear7perform") => |uc| { pass_self_with(uc, R::X2); Action::Void },
        "_$s7SwiftUI16RedactionReasonsV11placeholderACvgZ" => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            if out > 0x1000 { wr_u64(uc, out, 1); Action::Void } else { Action::Ret(1) }
        },
        n if n.contains("ViewPAAE8redacted6reason") => |uc| { pass_self_with(uc, R::X1); Action::Void },
        n if n.contains("ViewPAAE12contentShape_6eoFill") => |uc| { pass_self_with(uc, R::X2); Action::Void },
        n if n.contains("18LocalizedStringKeyV0D13InterpolationV15literalCapacity") => |uc| {
            uc.get_data_mut().interp.clear();
            Action::Void
        },
        n if n.contains("18LocalizedStringKeyV0D13InterpolationV13appendLiteral") || n.contains("18LocalizedStringKeyV0D13InterpolationV06appendF0yySSF") => |uc| {
            let s = swift_string(uc, x(uc, 0), x(uc, 1));
            uc.get_data_mut().interp.push_str(&s);
            Action::Void
        },
        n if n.contains("18LocalizedStringKeyV19stringInterpolation") => |uc| {
            let s = uc.get_data_mut().interp.clone();
            let (a, b) = crate::hle::make_swift_string(uc, &s);
            uc.reg_write(R::X0, a).ok();
            uc.reg_write(R::X1, b).ok();
            uc.reg_write(R::X2, 0).ok();
            Action::Void
        },
        n if n.contains("5StateV12wrappedValuexvg") => |uc| {
            let (meta, selfp, out) = (x(uc, 0), uc.reg_read(R::X20).unwrap(), uc.reg_read(R::X8).unwrap());
            let vm = uc.get_data_mut().gargs.get(&meta).and_then(|a| a.first().copied()).unwrap_or(0);
            let sz = if vm > 0x2_0000_0000 { size_of_meta(uc, vm) } else { 8 }.min(256) as usize;
            let mut b = vec![0u8; sz];
            let src = rd_u64(uc, selfp);
            uc.mem_read(src, &mut b).ok();
            if std::env::var("IPART_EV").is_ok() { let tn = crate::hle::type_name(uc, vm); eprintln!("[state-get] meta={meta:#x} vm={vm:#x} {tn} sz={sz} self={selfp:#x} {b:02x?}"); }
            uc.mem_write(out, &b).ok();
            Action::Void
        },
        n if n.contains("5StateV12wrappedValuexvs") => |uc| {
            let (newp, meta, selfp) = (x(uc, 0), x(uc, 1), uc.reg_read(R::X20).unwrap());
            let vm = uc.get_data_mut().gargs.get(&meta).and_then(|a| a.first().copied()).unwrap_or(0);
            let sz = if vm > 0x2_0000_0000 { size_of_meta(uc, vm) } else { 8 }.min(256) as usize;
            let mut b = vec![0u8; sz];
            uc.mem_read(newp, &mut b).ok();
            let dst = rd_u64(uc, selfp);
            if std::env::var("IPART_EV").is_ok() { eprintln!("[state-set] meta={meta:#x} sz={sz} dst={dst:#x} {b:02x?}"); }
            uc.mem_write(dst, &b).ok();
            Action::Void
        },
        n if n.contains("10AppStorageV12wrappedValue_5store") || n.contains("12SceneStorageV12wrappedValue_") => |uc| {
            let name = uc.get_data_mut().cur_name.clone();
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let (bytes, value) = match storage_value_kind(&name) {
                Some(StorageKind::Bool) => (1, x(uc, 0) & 1),
                Some(StorageKind::Int) => (8, x(uc, 0)),
                _ => return Action::Ret(0),
            };
            let record = alloc(uc, 16, 16);
            wr_u64(uc, record, value);
            wr_u64(uc, record + 8, bytes);
            uc.get_data_mut().storage_records.insert(record);
            if out != 0 { wr_u64(uc, out, record); Action::Void } else { Action::Ret(record) }
        },
        n if n.contains("11EnvironmentVyACyxGxmcRlzC11Observation10ObservableRzlufC") => |uc| Action::Ret2(x(uc, 0), ENVIRONMENT_OBJECT_TAG),
        n if n.contains("ViewPAAE11environmentyQrqd__SgRld__C11Observation10ObservableRd__lF") => |uc| {
            let (obj, meta) = (x(uc, 0), x(uc, 2));
            if obj != 0 { uc.get_data_mut().env_by_type.insert(meta, obj); }
            pass_self(uc);
            Action::Void
        },
        n if n.contains("ViewPAAE9onOpenURL7perform") => |uc| { pass_self_with(uc, R::X2); Action::Void },
        n if n.contains("ViewPAAE22onContinueUserActivity_7perform") => |uc| { pass_self_with(uc, R::X4); Action::Void },
        "_$s7SwiftUI17EnvironmentValuesV10scenePhaseAA05SceneF0Ovg" => |_| Action::Ret(SCENE_PHASE_ACTIVE),
        n if n.contains("ViewPAAE8onChange2of7initial_") => |uc| { pass_self_with(uc, R::X4); Action::Void },
        n if n.contains("10AppStorageV12wrappedValuexvg") || n.contains("12SceneStorageV12wrappedValuexvg") => |uc| {
            let (selfp, out) = (uc.reg_read(R::X20).unwrap(), uc.reg_read(R::X8).unwrap());
            let record = rd_u64(uc, selfp);
            if uc.get_data_mut().storage_records.contains(&record) {
                let (value, bytes) = (rd_u64(uc, record), rd_u64(uc, record + 8) as usize);
                uc.mem_write(out, &value.to_le_bytes()[..bytes]).ok();
                return Action::Void;
            }
            let n = match rd_u64(uc, selfp + 0x18) { STORAGE_STRING => 16, STORAGE_WORD => 8, _ => 16 };
            let mut b = vec![0u8; n];
            uc.mem_read(selfp, &mut b).ok();
            uc.mem_write(out, &b).ok();
            Action::Void
        },
        "_$s7SwiftUI7BindingV12wrappedValuexvg" => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let selfp = uc.reg_read(R::X20).unwrap();
            let (getter, context) = (rd_u64(uc, selfp), rd_u64(uc, selfp + 8));
            Action::Call { target: getter, args: [0, 0, 0, 0, 0, 0], x8: out, x20: context, then: Some(|_| Action::Void) }
        },
        n if n.contains("7BindingV3get3set") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let w = [x(uc, 0), x(uc, 1), x(uc, 2), x(uc, 3)];
            for (i, v) in w.iter().enumerate() { wr_u64(uc, out + 8 * i as u64, *v); }
            Action::Void
        },
        "_$s7SwiftUI13GeometryProxyV4sizeSo6CGSizeVvg" => |uc| {
            let [largeur, hauteur] = crate::orientation::ecran(uc.get_data().objc.uik.paysage);
            uc.reg_write(R::D0, largeur.to_bits()).ok();
            uc.reg_write(R::D1, hauteur.to_bits()).ok();
            Action::Void
        },
        "_$s7SwiftUI13GeometryProxyV14safeAreaInsetsAA04EdgeG0Vvg" => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            uc.mem_write(out, &[0u8; 32]).ok();
            Action::Void
        },
        "_$s7SwiftUI3LogO013runtimeIssuesC0So9OS_os_logCvgZ" => |_| Action::Ret(0),
        "_$s7SwiftUI17EnvironmentValuesVACycfC" => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            uc.mem_write(out, &[0u8; 16]).ok();
            Action::Void
        },
        n if n.contains("ViewPAAE5alert") => |uc| { add_mod(uc, "alert"); Action::Void },
        "_$s7SwiftUI4AxisO3SetV8verticalAEvgZ" => |_| Action::Ret(2),
        "_$s7SwiftUI4AxisO3SetV10horizontalAEvgZ" => |_| Action::Ret(1),
        "_$s7SwiftUI9UnitPointV7leadingACvgZ" => |uc| { set_point(uc, 0.0, 0.5); Action::Void },
        "_$s7SwiftUI9UnitPointV8trailingACvgZ" => |uc| { set_point(uc, 1.0, 0.5); Action::Void },
        "_$s7SwiftUI9UnitPointV6centerACvgZ" => |uc| { set_point(uc, 0.5, 0.5); Action::Void },
        "_$s7SwiftUI9UnitPointV3topACvgZ" => |uc| { set_point(uc, 0.5, 0.0); Action::Void },
        "_$s7SwiftUI9UnitPointV6bottomACvgZ" => |uc| { set_point(uc, 0.5, 1.0); Action::Void },
        "_$s7SwiftUI9UnitPointV10topLeadingACvgZ" => |uc| { set_point(uc, 0.0, 0.0); Action::Void },
        "_$s7SwiftUI9UnitPointV14bottomTrailingACvgZ" => |uc| { set_point(uc, 1.0, 1.0); Action::Void },
        "_$s7SwiftUI9AnimationV6linear8durationACSd_tFZ" => |uc| {
            let d = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            Action::Ret(enregistrer_animation(uc, AnimationSpec::nouvelle(Courbe::Lineaire, d)))
        },
        "_$s7SwiftUI9AnimationV9easeInOut8durationACSd_tFZ" => |uc| {
            let d = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            Action::Ret(enregistrer_animation(uc, AnimationSpec::nouvelle(Courbe::EaseInOut, d)))
        },
        "_$s7SwiftUI9AnimationV6easeIn8durationACSd_tFZ" => |uc| {
            let d = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            Action::Ret(enregistrer_animation(uc, AnimationSpec::nouvelle(Courbe::EaseIn, d)))
        },
        "_$s7SwiftUI9AnimationV7easeOut8durationACSd_tFZ" => |uc| {
            let d = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            Action::Ret(enregistrer_animation(uc, AnimationSpec::nouvelle(Courbe::EaseOut, d)))
        },
        "_$s7SwiftUI9AnimationV11timingCurve____8durationACSd_S4dtFZ" => |uc| {
            let c1x = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            let c1y = f64::from_bits(uc.reg_read(R::D1).unwrap_or(0));
            let c2x = f64::from_bits(uc.reg_read(R::D2).unwrap_or(0));
            let c2y = f64::from_bits(uc.reg_read(R::D3).unwrap_or(0));
            let d = f64::from_bits(uc.reg_read(R::D4).unwrap_or(0));
            Action::Ret(enregistrer_animation(uc, AnimationSpec::nouvelle(Courbe::Cubique(c1x, c1y, c2x, c2y), d)))
        },
        "_$s7SwiftUI9AnimationV6spring8response15dampingFraction13blendDurationACSd_S2dtFZ" => |uc| {
            let d = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            Action::Ret(enregistrer_animation(uc, AnimationSpec::nouvelle(Courbe::EaseOut, d)))
        },
        "_$s7SwiftUI9AnimationV5delayyACSdF" => |uc| {
            let base_id = uc.reg_read(R::X20).unwrap_or(0);
            let delai = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            let mut spec = uc.get_data().animations.get(&base_id).copied().unwrap_or_else(|| AnimationSpec::nouvelle(Courbe::EaseInOut, 0.35));
            if delai.is_finite() && delai > 0.0 { spec.delai += delai; }
            Action::Ret(enregistrer_animation(uc, spec))
        },
        "_$s7SwiftUI9AnimationV7defaultACvgZ" => |uc| Action::Ret(enregistrer_animation(uc, AnimationSpec::nouvelle(Courbe::EaseInOut, 0.35))),
        "_$s7SwiftUI13withAnimationyxAA0D0VSg_xyKXEtKlF" => |uc| {
            let (anim_id, corps, ctx) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let spec = uc.get_data().animations.get(&anim_id).copied();
            uc.get_data_mut().pile_animations.push(spec);
            if in_app(uc, corps) {
                Action::Call {
                    target: corps,
                    args: [0; 6],
                    x8: out,
                    x20: ctx,
                    then: Some(|uc| {
                        let spec = uc.get_data_mut().pile_animations.pop().flatten();
                        if spec.is_some() { uc.get_data_mut().derniere_animation = spec; }
                        uc.reg_write(R::X21, 0).ok();
                        Action::Void
                    }),
                }
            } else {
                uc.get_data_mut().pile_animations.pop();
                uc.reg_write(R::X21, 0).ok();
                Action::Void
            }
        },
        n if n.starts_with("_$s7SwiftUI11StrokeStyleV9lineWidth") => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            if out > 0x1000 {
                wr_u64(uc, out, uc.reg_read(R::D0).unwrap_or(0));
                wr_u64(uc, out + 8, x(uc, 0));
                wr_u64(uc, out + 16, x(uc, 1));
                wr_u64(uc, out + 24, uc.reg_read(R::D1).unwrap_or(0));
                wr_u64(uc, out + 32, x(uc, 2));
            }
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI12ScaledMetricV12wrappedValue") && n.ends_with("cfC") => |uc| {
            let (src, meta, out) = (x(uc, 0), x(uc, 2), uc.reg_read(R::X8).unwrap_or(0));
            let sz = if meta > 0x2_0000_0000 { size_of_meta(uc, meta).clamp(1, 64) } else { 8 } as usize;
            let mut b = vec![0u8; sz];
            if src > 0x1000 { uc.mem_read(src, &mut b).ok(); }
            if out > 0x1000 { uc.mem_write(out, &b).ok(); }
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI12ScaledMetricV12wrappedValue") && n.ends_with("vg") => |uc| {
            let (meta, selfp, out) = (x(uc, 0), uc.reg_read(R::X20).unwrap_or(0), uc.reg_read(R::X8).unwrap_or(0));
            let sz = if meta > 0x2_0000_0000 { size_of_meta(uc, meta).clamp(1, 64) } else { 8 } as usize;
            let mut b = vec![0u8; sz];
            if selfp > 0x1000 { uc.mem_read(selfp, &mut b).ok(); }
            if out > 0x1000 { uc.mem_write(out, &b).ok(); }
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI6CanvasV") && n.contains("8renderer") => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let (f, ctx) = (x(uc, 3), x(uc, 4));
            let p = new_node(uc, "Canvas", "", vec![f, ctx]);
            if out > 0x1000 { wr_u64(uc, out, p); }
            Action::Void
        },
        "_$s7SwiftUI17EnvironmentValuesV25accessibilityReduceMotionSbvg" => |_| Action::Ret(0),
        "_$s7SwiftUI8GradientV4StopV5color8locationAeA5ColorV_12CoreGraphics7CGFloatVtcfC" => |_| Action::Void,
        "_$s7SwiftUI8GradientV6colorsACSayAA5ColorVG_tcfC" => |uc| {
            let arr = x(uc, 0);
            let arrets = lire_arrets_couleurs(uc, arr);
            if !arrets.is_empty() { uc.get_data_mut().gradients.insert(arr, arrets); }
            Action::Ret(arr)
        },
        "_$s7SwiftUI8GradientV5stopsACSayAC4StopVG_tcfC" => |uc| {
            let arr = x(uc, 0);
            let n = if arr > 0x1000 { rd_u64(uc, arr + 16).min(32) } else { 0 };
            let mut arrets = Vec::new();
            for i in 0..n {
                let cid = rd_u64(uc, arr + 32 + 16 * i);
                let loc = f64::from_bits(rd_u64(uc, arr + 40 + 16 * i)).clamp(0.0, 1.0);
                if let Some(c) = uc.get_data().nodes.get(&cid).filter(|x| x.kind == "Color" && !x.text.is_empty()) {
                    arrets.push((loc, c.text.clone()));
                }
            }
            if !arrets.is_empty() { uc.get_data_mut().gradients.insert(arr, arrets); }
            Action::Ret(arr)
        },
        "_$s7SwiftUI4PathVyACSo6CGRectVcfC" => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let (rx, ry, rw, rh) = lire_rect_d(uc);
            let id = prochain_id_canvas(uc);
            uc.get_data_mut().canvas_paths.insert(id, FormeCanvas::Rect(rx, ry, rw, rh));
            if out > 0x1000 { wr_u64(uc, out, id); }
            Action::Void
        },
        "_$s7SwiftUI4PathV9ellipseInACSo6CGRectV_tcfC" => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let (rx, ry, rw, rh) = lire_rect_d(uc);
            let id = prochain_id_canvas(uc);
            uc.get_data_mut().canvas_paths.insert(id, FormeCanvas::Ellipse(rx, ry, rw, rh));
            if out > 0x1000 { wr_u64(uc, out, id); }
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI4PathV11roundedRect12cornerRadius") => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let (rx, ry, rw, rh) = lire_rect_d(uc);
            let r = f64::from_bits(uc.reg_read(R::D4).unwrap_or(0));
            let id = prochain_id_canvas(uc);
            uc.get_data_mut().canvas_paths.insert(id, FormeCanvas::RRect(rx, ry, rw, rh, r));
            if out > 0x1000 { wr_u64(uc, out, id); }
            Action::Void
        },
        "_$s7SwiftUI15GraphicsContextV7ShadingV5coloryAeA5ColorVFZ" => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let cid = x(uc, 0);
            let nom = uc.get_data().nodes.get(&cid).map(|n| n.text.clone()).unwrap_or_default();
            let id = prochain_id_canvas(uc);
            uc.get_data_mut().canvas_shadings.insert(id, RemplissageCanvas::Couleur(nom));
            if out > 0x1000 { wr_u64(uc, out, id); }
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI15GraphicsContextV7ShadingV14radialGradient") => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let arrets = lire_arrets_degrade(uc, x(uc, 0));
            let (cx, cy, r0, r1) = lire_rect_d(uc);
            let id = prochain_id_canvas(uc);
            uc.get_data_mut().canvas_shadings.insert(id, RemplissageCanvas::Radial { arrets, cx, cy, r0, r1 });
            if out > 0x1000 { wr_u64(uc, out, id); }
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI15GraphicsContextV7ShadingV14linearGradient") => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let arrets = lire_arrets_degrade(uc, x(uc, 0));
            let (sx, sy, ex, ey) = lire_rect_d(uc);
            let id = prochain_id_canvas(uc);
            uc.get_data_mut().canvas_shadings.insert(id, RemplissageCanvas::Lineaire { arrets, sx, sy, ex, ey });
            if out > 0x1000 { wr_u64(uc, out, id); }
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI15GraphicsContextV4fill_4with5styley") => |uc| {
            let pid = rd_u64(uc, x(uc, 0));
            let sid = rd_u64(uc, x(uc, 1));
            let cand3 = x(uc, 3);
            let cand20 = {
                let p20 = uc.reg_read(R::X20).unwrap_or(0);
                if p20 > 0x1000 { rd_u64(uc, p20) } else { p20 }
            };
            let gc_id = if uc.get_data().canvas_ctxs.contains_key(&cand3) { cand3 } else { cand20 };
            let forme = uc.get_data().canvas_paths.get(&pid).cloned();
            let remplissage = uc.get_data().canvas_shadings.get(&sid).cloned();
            if let (Some(forme), Some(remplissage), Some(ctx)) = (forme, remplissage, uc.get_data_mut().canvas_ctxs.get_mut(&gc_id)) {
                let (opacite, dx, dy, flou) = (ctx.0, ctx.1, ctx.2, ctx.3);
                ctx.4.push(OpCanvas { forme, remplissage, opacite, flou, dx, dy });
            }
            Action::Void
        },
        "_$s7SwiftUI15GraphicsContextV7opacitySdvs" => |uc| {
            let p20 = uc.reg_read(R::X20).unwrap_or(0);
            let gc_id = if p20 > 0x1000 { rd_u64(uc, p20) } else { p20 };
            let op = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0)).clamp(0.0, 1.0);
            if let Some(ctx) = uc.get_data_mut().canvas_ctxs.get_mut(&gc_id) { ctx.0 = op; }
            Action::Void
        },
        "_$s7SwiftUI15GraphicsContextV11translateBy1x1yy04CoreC07CGFloatV_AItF" => |uc| {
            let p20 = uc.reg_read(R::X20).unwrap_or(0);
            let gc_id = if p20 > 0x1000 { rd_u64(uc, p20) } else { p20 };
            let dx = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            let dy = f64::from_bits(uc.reg_read(R::D1).unwrap_or(0));
            if let Some(ctx) = uc.get_data_mut().canvas_ctxs.get_mut(&gc_id) {
                ctx.1 += dx;
                ctx.2 += dy;
            }
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI15GraphicsContextV6FilterV4blur") => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let r = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0)).max(0.0);
            let id = prochain_id_canvas(uc);
            uc.get_data_mut().canvas_filters.insert(id, r);
            if out > 0x1000 { wr_u64(uc, out, id); }
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI15GraphicsContextV9addFilter") => |uc| {
            let fid = rd_u64(uc, x(uc, 0));
            let p20 = uc.reg_read(R::X20).unwrap_or(0);
            let gc_id = if p20 > 0x1000 { rd_u64(uc, p20) } else { p20 };
            if let Some(&r) = uc.get_data().canvas_filters.get(&fid) {
                if let Some(ctx) = uc.get_data_mut().canvas_ctxs.get_mut(&gc_id) { ctx.3 += r; }
            }
            Action::Void
        },
        "_$s7SwiftUI14LinearGradientV8gradient10startPoint03endG0AcA0D0V_AA04UnitG0VAJtcfC" => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            wr_u64(uc, out, x(uc, 0));
            for (i, r) in [unicorn_engine::RegisterARM64::D0, unicorn_engine::RegisterARM64::D1, unicorn_engine::RegisterARM64::D2, unicorn_engine::RegisterARM64::D3].into_iter().enumerate() {
                wr_u64(uc, out + 8 + 8 * i as u64, uc.reg_read(r).unwrap_or(0));
            }
            Action::Void
        },
        "_$s7SwiftUI9AnimationV13repeatForever12autoreversesACSb_tF" => |uc| {
            let base_id = uc.reg_read(R::X20).unwrap_or(0);
            let aller_retour = (x(uc, 0) & 1) != 0;
            let mut spec = uc.get_data().animations.get(&base_id).copied().unwrap_or_else(|| AnimationSpec::nouvelle(Courbe::EaseInOut, 0.35));
            spec.repete = true;
            spec.aller_retour = aller_retour;
            Action::Ret(enregistrer_animation(uc, spec))
        },
        "_$s7SwiftUI22ContentMarginPlacementV06scrollC0ACvgZ" => |_| Action::Ret(0),
        "_$s7SwiftUI22HierarchicalShapeStyleV10quaternaryACvgZ" => |_| Action::Ret(3),
        n if n.contains("ViewPAAE9animation_4body") => |uc| {
            let aux = vec![x(uc, 0), x(uc, 1), x(uc, 2), x(uc, 3), x(uc, 4)];
            tag_self_aux(uc, "AnimBody", "animation", R::X3, aux);
            Action::Void
        },
        n if n.contains("ViewPAAE9animation_5value") => |uc| {
            tag_self_aux(uc, "AnimValue", "animation", R::X2, vec![x(uc, 0)]);
            Action::Void
        },
        n if n.contains("ViewPAAE29navigationBarTitleDisplayMode") => |uc| { pass_self(uc); Action::Void },
        n if n.contains("ViewPAAE14scrollDisabled") => |uc| { pass_self(uc); Action::Void },
        n if n.contains("ViewPAAE14contentMargins") => |uc| { pass_self_with(uc, R::X4); Action::Void },
        "_$s7SwiftUI8BindableV12wrappedValuexvg" => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let v = rd_u64(uc, uc.reg_read(R::X20).unwrap());
            wr_u64(uc, out, v);
            Action::Void
        },
        n if n.contains("ViewPAAE21navigationDestination3for") => |uc| { pass_self_with(uc, R::X3); Action::Void },
        n if n.contains("ViewPAAE12fileImporter") => |uc| { pass_self_with(uc, R::X6); Action::Void },
        n if n.contains("ViewPAAE15navigationTitle") && n.contains("18LocalizedStringKeyV") => |uc| {
            let titre = swift_string(uc, x(uc, 0), x(uc, 1));
            tag_self_with(uc, &format!("navigationTitle={titre}"), R::X4);
            Action::Void
        },
        n if n.contains("ViewPAAE15navigationTitle") && n.contains("yQrAA4TextVF") => |uc| {
            let t = x(uc, 0);
            let titre = uc.get_data().nodes.get(&t).map(|n| n.text.clone()).unwrap_or_default();
            tag_self_with(uc, &format!("navigationTitle={titre}"), R::X4);
            Action::Void
        },
        n if n.contains("ViewPAAE15navigationTitle") => |uc| {
            let p = x(uc, 0);
            let titre = if p > 0x1000 { swift_string(uc, rd_u64(uc, p), rd_u64(uc, p + 8)) } else { String::new() };
            tag_self_with(uc, &format!("navigationTitle={titre}"), R::X1);
            Action::Void
        },
        n if n.contains("ViewPAAE7toolbar7content") || n.contains("ViewPAAE11refreshable6action") => |uc| { pass_self_with(uc, R::X2); Action::Void },
        n if n.contains("10ScrollViewV_15showsIndicators7content") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            Action::Call { target: x(uc, 2), args: [0; 6], x8: out, x20: x(uc, 3), then: Some(|_| Action::Void) }
        },
        "_$s7SwiftUI14GeometryReaderV7contentACyxGxAA0C5ProxyVc_tcfC" => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            wr_u64(uc, out, x(uc, 0));
            wr_u64(uc, out + 8, x(uc, 1));
            Action::Void
        },
        n if n.contains("15NavigationStackV4root") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            Action::Call { target: x(uc, 0), args: [0; 6], x8: out, x20: x(uc, 1), then: Some(|_| Action::Void) }
        },
        "_swift_getOpaqueTypeMetadata2" => crate::hle::opaque_type_metadata,
        n if n.contains("ViewPAAE9statusBar") => |uc| { pass_self(uc); Action::Void },
        n if n.contains("ViewPAAE24persistentSystemOverlays") => |uc| { pass_self(uc); Action::Void },
        n if n.contains("ViewPAAE15fullScreenCover") => |uc| { add_mod(uc, "fullScreenCover"); Action::Void },
        n if n.contains("ViewPAAE19accessibilityHidden") => |uc| { pass_self(uc); Action::Void },
        n if n.contains("ViewPAAE9menuOrder") => |uc| { add_mod(uc, "menuOrder"); Action::Void },
        n if n.contains("ViewPAAE20preferredColorScheme") => |uc| { add_mod(uc, "preferredColorScheme"); Action::Void },
        n if n.contains("ViewPAAE11environmentyQrs15WritableKeyPath") => |uc| { add_mod_typed(uc, "environment", Some(R::X2)); Action::Void },
        n if n.contains("ViewPAAE7overlay9alignment7content") => |uc| { add_mod_typed(uc, "overlay", Some(R::X4)); Action::Void },
        n if n.contains("9MenuOrderV5fixed") => |_| Action::Ret(0),
        n if n.contains("ViewPAAE5sheet") => |uc| { add_mod(uc, "sheet"); Action::Void },
        n if n.contains("16_FlexFrameLayoutV8minWidth") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let sp = uc.reg_read(R::SP).unwrap();
            for i in 0..8u32 { wr_u64(uc, out + 8 * i as u64, x(uc, i)); }
            for i in 0..6u64 { let v = rd_u64(uc, sp + 8 * i); wr_u64(uc, out + 64 + 8 * i, v); }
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
        n if n.contains("17VerticalAlignmentV6center") => |_| Action::Ret(1),
        n if n.contains("19HorizontalAlignmentV8trailing") => |_| Action::Ret(3),
        n if n.contains("19HorizontalAlignmentV7leading") => |_| Action::Ret(2),
        n if n.contains("12_FrameLayoutV5width6height9alignment") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            for i in 0..6u32 { wr_u64(uc, out + 8 * i as u64, x(uc, i)); }
            Action::Void
        },
        n if n.contains("4TextV15foregroundColor") => |uc| {
            let c = x(uc, 0);
            let (t, b, cc, d) = (x(uc, 1), x(uc, 2), x(uc, 3), x(uc, 4));
            let cn = uc.get_data_mut().nodes.get(&c).map(|n| n.text.clone()).unwrap_or_default();
            if let Some(nd) = uc.get_data_mut().nodes.get_mut(&t) { nd.mods.push(format!("couleur:{cn}")); }
            for (r, v) in [(R::X0, t), (R::X1, b), (R::X2, cc), (R::X3, d)] { uc.reg_write(r, v).ok(); }
            Action::Void
        },
        n if n.contains("4TextVyACxcSyRzlufC") => |uc| {
            let src = x(uc, 0);
            let (w0, w1) = (rd_u64(uc, src), rd_u64(uc, src + 8));
            let s = swift_string(uc, w0, w1);
            let p = new_node(uc, "Text", &s, vec![]);
            uc.reg_write(R::X0, p).ok();
            for r in [R::X1, R::X2, R::X3] { uc.reg_write(r, 0).ok(); }
            Action::Void
        },
        n if n.contains("5ColorV7opacity") => |uc| {
            let selfp = uc.reg_read(R::X20).unwrap_or(0);
            let x0 = x(uc, 0);
            let base = uc.get_data().nodes.get(&x0).or_else(|| uc.get_data().nodes.get(&selfp)).map(|n| n.text.clone()).unwrap_or_default();
            let d0 = uc.reg_read(R::D0).unwrap_or(0);
            let o = f64::from_bits(d0);
            Action::Ret(new_node(uc, "Color", &appliquer_opacite_couleur(&base, o), vec![]))
        },
        n if n.contains("6ButtonVA2A4TextVRszrlE_6action") => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let t = swift_string(uc, x(uc, 0), x(uc, 1));
            let (af, ac) = (x(uc, 4), x(uc, 5));
            let p = new_node(uc, "Button", &t, vec![af, ac]);
            wr_u64(uc, out, p);
            Action::Void
        },
        _ => return None,
    })
}

fn appliquer_opacite_couleur(base: &str, facteur: f64) -> String {
    let (nom, alpha0) = base
        .split_once('@')
        .map_or((base, 1.0), |(n, s)| (n, s.parse::<f64>().unwrap_or(1.0)));
    let alpha = (alpha0 * facteur).clamp(0.0, 1.0);
    format!("{nom}@{alpha:.2}")
}

fn prochain_id_canvas(uc: &mut Uc) -> u64 {
    let h = uc.get_data_mut();
    let id = h.canvas_next.max(1);
    h.canvas_next = id + 1;
    id
}

fn lire_rect_d(uc: &Uc) -> (f64, f64, f64, f64) {
    (
        f64::from_bits(uc.reg_read(R::D0).unwrap_or(0)),
        f64::from_bits(uc.reg_read(R::D1).unwrap_or(0)),
        f64::from_bits(uc.reg_read(R::D2).unwrap_or(0)),
        f64::from_bits(uc.reg_read(R::D3).unwrap_or(0)),
    )
}

fn lire_arrets_couleurs(uc: &Uc, arr: u64) -> Vec<(f64, String)> {
    let n = if arr > 0x1000 { rd_u64(uc, arr + 16).min(32) } else { 0 };
    let mut cols = Vec::new();
    for i in 0..n {
        let cid = rd_u64(uc, arr + 32 + 8 * i);
        if let Some(c) = uc.get_data().nodes.get(&cid).filter(|x| x.kind == "Color" && !x.text.is_empty()) {
            cols.push(c.text.clone());
        }
    }
    let len = cols.len();
    cols.into_iter()
        .enumerate()
        .map(|(i, c)| (if len > 1 { i as f64 / (len - 1) as f64 } else { 0.0 }, c))
        .collect()
}

pub fn lire_arrets_degrade(uc: &Uc, grad: u64) -> Vec<(f64, String)> {
    if let Some(a) = uc.get_data().gradients.get(&grad) {
        return a.clone();
    }
    lire_arrets_couleurs(uc, grad)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_cadre_flexible_garde_ses_six_bornes_et_son_alignement() {
        use unicorn_engine::unicorn_const::{Arch, Mode, Prot};
        use unicorn_engine::RegisterARM64 as R;
        const BASE: u64 = 0x2_0000_0000;
        let mut uc = unicorn_engine::Unicorn::new_with_data(Arch::ARM64, Mode::LITTLE_ENDIAN, crate::emu::Host::default()).unwrap();
        uc.mem_map(BASE, 0x1000, Prot::ALL).unwrap();
        for (i, r) in [R::X0, R::X1, R::X2, R::X3, R::X4, R::X5, R::X6, R::X7].into_iter().enumerate() {
            uc.reg_write(r, 100 + i as u64).unwrap();
        }
        for i in 0..6u64 { uc.mem_write(BASE + 0x800 + 8 * i, &(200 + i).to_le_bytes()).unwrap(); }
        uc.reg_write(R::SP, BASE + 0x800).unwrap();
        uc.reg_write(R::X8, BASE).unwrap();
        let h = super::lookup("_$s7SwiftUI16_FlexFrameLayoutV8minWidth05idealG003maxG00F6Height0hJ00iJ09alignmentAC12CoreGraphics7CGFloatVSg_A5nA9AlignmentVtcfC").unwrap();
        h(&mut uc);
        let lu: Vec<u64> = (0..14).map(|i| crate::hle::rd_u64(&uc, BASE + 8 * i)).collect();
        assert_eq!(lu, [100, 101, 102, 103, 104, 105, 106, 107, 200, 201, 202, 203, 204, 205]);
    }

    #[test]
    fn un_environnement_d_objet_est_rendu_en_registres_sans_ecrire_en_memoire() {
        use unicorn_engine::unicorn_const::{Arch, Mode, Prot};
        const BASE: u64 = 0x2_0000_0000;
        let mut uc = unicorn_engine::Unicorn::new_with_data(Arch::ARM64, Mode::LITTLE_ENDIAN, crate::emu::Host::default()).unwrap();
        uc.mem_map(BASE, 0x1000, Prot::ALL).unwrap();
        uc.reg_write(unicorn_engine::RegisterARM64::X0, 0x1234).unwrap();
        uc.reg_write(unicorn_engine::RegisterARM64::X8, BASE).unwrap();
        let h = super::lookup("_$s7SwiftUI11EnvironmentVyACyxGxmcRlzC11Observation10ObservableRzlufC").unwrap();
        assert!(matches!(h(&mut uc), crate::hle::Action::Ret2(0x1234, super::ENVIRONMENT_OBJECT_TAG)));
        let mut memoire = [0u8; 16];
        uc.mem_read(BASE, &mut memoire).unwrap();
        assert_eq!(memoire, [0u8; 16]);
    }

    #[test]
    fn storage_value_type_is_read_from_the_mangled_initializer() {
        assert_eq!(storage_value_kind("_$s7SwiftUI10AppStorageV12wrappedValue_5storeACySbGSb_SSSo14NSUserDefaultsCSgtcSbRszlufC"), Some(StorageKind::Bool));
        assert_eq!(storage_value_kind("_$s7SwiftUI12SceneStorageV12wrappedValue_ACySiGSi_SStcSiRszlufC"), Some(StorageKind::Int));
        assert_eq!(storage_value_kind("_$s7SwiftUI10AppStorageV12wrappedValue_5storeACySdGSd_SSSo14NSUserDefaultsCSgtcSdRszlufC"), Some(StorageKind::Double));
        assert_eq!(storage_value_kind("_$s7SwiftUI10AppStorageV12wrappedValue_5storeACyxGxSS"), None);
    }
}

fn hsb_vers_rvb(teinte: f64, saturation: f64, luminosite: f64) -> (f64, f64, f64) {
    let h = teinte.rem_euclid(1.0) * 6.0;
    let s = saturation.clamp(0.0, 1.0);
    let v = luminosite.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    ((r + m).clamp(0.0, 1.0), (g + m).clamp(0.0, 1.0), (b + m).clamp(0.0, 1.0))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Courbe {
    Lineaire,
    EaseInOut,
    EaseIn,
    EaseOut,
    Cubique(f64, f64, f64, f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimationSpec {
    pub courbe: Courbe,
    pub duree: f64,
    pub delai: f64,
    pub repete: bool,
    pub aller_retour: bool,
}

impl AnimationSpec {
    pub fn nouvelle(courbe: Courbe, duree: f64) -> Self {
        let d = if duree.is_finite() && duree >= 0.0 { duree } else { 0.35 };
        Self { courbe, duree: d, delai: 0.0, repete: false, aller_retour: false }
    }

    pub fn evaluer(&self, temps_ecoule: f64) -> f64 {
        if self.duree <= 0.0 || !temps_ecoule.is_finite() {
            return 1.0;
        }
        if temps_ecoule < self.delai {
            return 0.0;
        }
        let t = temps_ecoule - self.delai;
        let u = if self.repete {
            let rapport = (t.max(0.0)) / self.duree;
            let cycle = rapport.floor() as u64;
            let f = rapport.fract();
            if self.aller_retour && cycle % 2 == 1 { 1.0 - f } else { f }
        } else {
            (t / self.duree).clamp(0.0, 1.0)
        };
        match self.courbe {
            Courbe::Lineaire => u,
            Courbe::EaseInOut => bezier_cubique(0.42, 0.0, 0.58, 1.0, u),
            Courbe::EaseIn => bezier_cubique(0.42, 0.0, 1.0, 1.0, u),
            Courbe::EaseOut => bezier_cubique(0.0, 0.0, 0.58, 1.0, u),
            Courbe::Cubique(x1, y1, x2, y2) => bezier_cubique(x1, y1, x2, y2, u),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EtatAnime {
    pub debut: [f64; 2],
    pub cible: [f64; 2],
    pub t_debut: f64,
    pub spec: Option<AnimationSpec>,
}

impl EtatAnime {
    pub fn valeur_a(&self, horloge: f64) -> [f64; 2] {
        let Some(spec) = self.spec else { return self.cible; };
        let p = spec.evaluer(horloge - self.t_debut);
        [
            self.debut[0] + (self.cible[0] - self.debut[0]) * p,
            self.debut[1] + (self.cible[1] - self.debut[1]) * p,
        ]
    }

    pub fn est_active(&self, horloge: f64) -> bool {
        let Some(spec) = self.spec else { return false; };
        if spec.repete { return spec.duree > 0.0; }
        horloge < self.t_debut + spec.delai + spec.duree
    }
}

fn bezier_cubique(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    let mut t = x;
    for _ in 0..8 {
        let u = 1.0 - t;
        let bx = 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t;
        let dbx = 3.0 * u * u * x1 + 6.0 * u * t * (x2 - x1) + 3.0 * t * t * (1.0 - x2);
        if dbx.abs() < 1e-9 { break; }
        t = (t - (bx - x) / dbx).clamp(0.0, 1.0);
    }
    let u = 1.0 - t;
    3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t
}

fn enregistrer_animation(uc: &mut Uc, spec: AnimationSpec) -> u64 {
    let id = new_node(uc, "Animation", "", vec![spec.duree.to_bits()]);
    uc.get_data_mut().animations.insert(id, spec);
    id
}

pub fn empreinte_octets(octets: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in octets {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests_style {
    use super::{appliquer_opacite_couleur, empreinte_octets, hsb_vers_rvb, nom_de_style, nom_de_style_picker, AnimationSpec, Courbe, EtatAnime};

    #[test]
    fn l_opacite_se_compose_sans_dupliquer_l_arobase() {
        assert_eq!(appliquer_opacite_couleur("rgb:0.50,0.20,0.80@1.00", 0.5), "rgb:0.50,0.20,0.80@0.50");
        assert_eq!(appliquer_opacite_couleur("blue@0.50", 0.5), "blue@0.25");
        assert_eq!(appliquer_opacite_couleur("red", 0.8), "red@0.80");
    }

    #[test]
    fn un_style_de_bouton_est_reconnu_par_son_type() {
        assert_eq!(nom_de_style("acc:_$s7SwiftUI28BorderedProminentButtonStyleVMa"), "prominent");
        assert_eq!(nom_de_style("acc:_$s7SwiftUI19BorderedButtonStyleVMa"), "bordered");
        assert_eq!(nom_de_style("acc:_$s7SwiftUI21BorderlessButtonStyleVMa"), "auto");
        assert_eq!(nom_de_style("acc:_$s7SwiftUI16PlainButtonStyleVMa"), "plain");
        assert_eq!(nom_de_style("StyleDeLApp"), "plain");
    }

    #[test]
    fn un_style_de_picker_est_reconnu_par_son_type() {
        assert_eq!(nom_de_style_picker("acc:_$s7SwiftUI20SegmentedPickerStyleVMa"), "segmented");
        assert_eq!(nom_de_style_picker("AutreStyle"), "auto");
    }

    #[test]
    fn hsb_vers_rvb_convertit_les_teintes_primaires() {
        let (r, g, b) = hsb_vers_rvb(0.0, 1.0, 1.0);
        assert!((r - 1.0).abs() < 1e-6 && g.abs() < 1e-6 && b.abs() < 1e-6);
        let (r, g, b) = hsb_vers_rvb(1.0 / 3.0, 1.0, 1.0);
        assert!(r.abs() < 1e-6 && (g - 1.0).abs() < 1e-6 && b.abs() < 1e-6);
        let (r, g, b) = hsb_vers_rvb(2.0 / 3.0, 1.0, 0.5);
        assert!(r.abs() < 1e-6 && g.abs() < 1e-6 && (b - 0.5).abs() < 1e-6);
    }

    #[test]
    fn les_courbes_d_animation_interpolent_et_inversent_en_boucle() {
        let lin = AnimationSpec::nouvelle(Courbe::Lineaire, 2.0);
        assert!((lin.evaluer(0.5) - 0.25).abs() < 1e-6);
        assert!((lin.evaluer(5.0) - 1.0).abs() < 1e-6);
        let ease = AnimationSpec::nouvelle(Courbe::EaseInOut, 1.0);
        assert!(ease.evaluer(0.25) < 0.25);
        assert!((ease.evaluer(0.5) - 0.5).abs() < 1e-4);
        assert!(ease.evaluer(0.75) > 0.75);
        let mut boucle = AnimationSpec::nouvelle(Courbe::Lineaire, 1.0);
        boucle.repete = true;
        boucle.aller_retour = true;
        assert!((boucle.evaluer(1.25) - 0.75).abs() < 1e-6);
        let mut avec_delai = AnimationSpec::nouvelle(Courbe::Lineaire, 1.0);
        avec_delai.delai = 0.5;
        assert_eq!(avec_delai.evaluer(0.25), 0.0);
        assert!((avec_delai.evaluer(1.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn etat_anime_produit_des_valeurs_intermediaires_entre_debut_et_cible() {
        let spec = AnimationSpec::nouvelle(Courbe::Lineaire, 1.0);
        let etat = EtatAnime { debut: [-100.0, 0.0], cible: [100.0, 0.0], t_debut: 2.0, spec: Some(spec) };
        assert!(etat.est_active(2.5));
        assert!(!etat.est_active(3.0));
        assert!((etat.valeur_a(2.0)[0] - (-100.0)).abs() < 1e-6);
        assert!((etat.valeur_a(2.5)[0] - 0.0).abs() < 1e-6);
        assert!((etat.valeur_a(3.0)[0] - 100.0).abs() < 1e-6);
    }

    #[test]
    fn empreinte_octets_distingue_deux_identifiants() {
        assert_eq!(empreinte_octets(&[1, 2, 3]), empreinte_octets(&[1, 2, 3]));
        assert_ne!(empreinte_octets(&[1, 2, 3]), empreinte_octets(&[1, 2, 4]));
    }
}
