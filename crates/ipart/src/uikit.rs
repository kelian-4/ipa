use crate::hle::{rd_u64, Action, Uc};
use std::collections::HashMap;
use unicorn_engine::RegisterARM64 as R;

#[derive(Clone, Debug)]
pub enum Op {
    Fill(Vec<(f64, f64)>, [u8; 4]),
    Stroke(Vec<(f64, f64)>, [u8; 4], f64),
    Text(String, f64, f64, f64, [u8; 4]),
}

#[derive(Default)]
pub struct UiKit {
    pub frames: HashMap<u64, [f64; 4]>,
    pub pad_view: u64,
    pub ops: Vec<Op>,
    pub paths: HashMap<u64, Vec<(f64, f64)>>,
    pub colors: HashMap<u64, [u8; 4]>,
    pub fill: [u8; 4],
    pub stroke: [u8; 4],
    pub seen: Vec<String>,
    pub fonts: HashMap<u64, f64>,
    pub lw: HashMap<u64, f64>,
    pub attr: HashMap<u64, (String, Vec<(u64, u64)>)>,
    pub rep_ptr: u64,
    pub upd: u64,
    pub ctx: u64,
    pub touch: HashMap<u64, (u8, f64, f64)>,
    pub cur_touch: u64,
    pub paysage: bool,
    pub make: u64,
    pub fond: Option<[u8; 4]>,
    pub transparent: bool,
}

fn ecran(uc: &Uc) -> [f64; 2] { crate::orientation::ecran(uc.get_data().objc.uik.paysage) }

pub fn creer_vue(uc: &mut Uc) -> Action {
    let (make, ctx, ptr) = { let u = &uc.get_data().objc.uik; (u.make, u.ctx, u.rep_ptr) };
    Action::Call { target: make, args: [ctx, 0, 0, 0, 0, 0], x8: 0, x20: ptr, then: Some(made) }
}

pub fn orientation_recue(uc: &mut Uc) -> Action {
    if let Some(paysage) = crate::orientation::paysage_selon_masque(crate::hle::x(uc, 0)) { uc.get_data_mut().objc.uik.paysage = paysage; }
    creer_vue(uc)
}

fn dreg(uc: &Uc, r: R) -> f64 { f64::from_bits(uc.reg_read(r).unwrap_or(0)) }

fn rect_regs(uc: &Uc) -> [f64; 4] {
    [dreg(uc, R::D0), dreg(uc, R::D1), dreg(uc, R::D2), dreg(uc, R::D3)]
}

fn set_rect_ret(uc: &mut Uc, r: [f64; 4]) {
    for (i, v) in r.iter().enumerate() { uc.reg_write(R::D0 as i32 + i as i32, v.to_bits()).ok(); }
}

pub fn msg(uc: &mut Uc, recv: u64, cn: &str, anc: &str, class_side: bool, sel: &str) -> Option<Action> {
    let key = format!("{}[{anc} {sel}] ({cn})", if class_side { "+" } else { "-" });
    if !uc.get_data_mut().objc.uik.seen.contains(&key) { uc.get_data_mut().objc.uik.seen.push(key.clone()); if std::env::var("IPART_UIK").is_ok() { eprintln!("[uikit] {key}"); } }
    if recv != 0 && recv == uc.get_data().objc.uik.pad_view {
        match sel {
            "setBackgroundColor:" => {
                let couleur = crate::hle::x(uc, 2);
                uc.get_data_mut().objc.uik.fond = rgba_of(uc, couleur);
                return Some(Action::Void);
            }
            "setOpaque:" => {
                uc.get_data_mut().objc.uik.transparent = crate::hle::x(uc, 2) & 1 == 0;
                return Some(Action::Void);
            }
            _ => {}
        }
    }
    if let Some(a) = draw_msg(uc, recv, cn, anc, class_side, sel) { return Some(a); }
    if cn == "UITouch" && !class_side {
        let (ph, x, y) = uc.get_data_mut().objc.uik.touch.get(&recv).copied().unwrap_or((0, 0.0, 0.0));
        return Some(match sel {
            "locationInView:" | "previousLocationInView:" => {
                uc.reg_write(R::D0, x.to_bits()).ok();
                uc.reg_write(R::D1, y.to_bits()).ok();
                Action::Void
            }
            "phase" => Action::Ret(ph as u64),
            "tapCount" => Action::Ret(1),
            "view" => Action::Ret(uc.get_data_mut().objc.uik.pad_view),
            _ => Action::Ret(0),
        });
    }
    let is_view = matches!(anc, "UIView" | "UIResponder" | "UIControl" | "UIScrollView");
    if is_view && !class_side {
        return Some(match sel {
            "initWithFrame:" => {
                let r = rect_regs(uc);
                uc.get_data_mut().objc.uik.frames.insert(recv, r);
                Action::Ret(recv)
            }
            "init" => {
                let class = rd_u64(uc, recv) & 0x0000_7fff_ffff_fff8;
                match crate::objc::find_method_pub(uc, class, "initWithFrame:") {
                    Some(imp) => {
                        let s = crate::objc::sel_ptr_pub(uc, "initWithFrame:");
                        set_rect_ret(uc, [0.0, 0.0, 0.0, 0.0]);
                        { uc.reg_write(R::X0, recv).ok(); uc.reg_write(R::X1, s).ok(); Action::Tail(imp) }
                    }
                    None => Action::Ret(recv),
                }
            }
            "initWithCoder:" => Action::Ret(recv),
            "setFrame:" | "setBounds:" => {
                let r = rect_regs(uc);
                uc.get_data_mut().objc.uik.frames.insert(recv, r);
                Action::Void
            }
            "frame" | "bounds" => {
                let taille = ecran(uc);
                let r = uc.get_data_mut().objc.uik.frames.get(&recv).copied().unwrap_or([0.0, 0.0, taille[0], taille[1]]);
                let r = if sel == "bounds" { [0.0, 0.0, r[2], r[3]] } else { r };
                set_rect_ret(uc, r);
                Action::Void
            }
            "layer" | "superview" | "window" => Action::Ret(0),
            _ => Action::Ret(0),
        });
    }
    None
}

pub fn made(uc: &mut Uc) -> Action {
    let view = crate::hle::x(uc, 0);
    uc.get_data_mut().objc.uik.pad_view = view;
    let [largeur, hauteur] = ecran(uc);
    uc.get_data_mut().objc.uik.frames.insert(view, [0.0, 0.0, largeur, hauteur]);
    update_then_draw(uc, view)
}

pub fn update_then_draw(uc: &mut Uc, view: u64) -> Action {
    let (upd, ptr, ctx) = { let u = &uc.get_data_mut().objc.uik; (u.upd, u.rep_ptr, u.ctx) };
    if upd == 0 { return draw(uc, view); }
    Action::Call { target: upd, args: [view, ctx, 0, 0, 0, 0], x8: 0, x20: ptr, then: Some(|uc| { let v = uc.get_data_mut().objc.uik.pad_view; draw(uc, v) }) }
}

pub fn draw(uc: &mut Uc, view: u64) -> Action {
    uc.get_data_mut().objc.uik.ops.clear();
    if std::env::var("IPART_UIK").is_ok() { eprintln!("[uikit] draw view={view:#x} isa={:#x}", rd_u64(uc, view)); }
    let class = rd_u64(uc, view) & 0x0000_7fff_ffff_fff8;
    let imp = crate::objc::find_method_pub(uc, class, "drawRect:");
    let Some(imp) = imp else { return drawn(uc) };
    let sel = crate::objc::sel_ptr_pub(uc, "drawRect:");
    let [largeur, hauteur] = ecran(uc);
    set_rect_ret(uc, [0.0, 0.0, largeur, hauteur]);
    Action::Call { target: imp, args: [view, sel, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(drawn) }
}

pub fn named_color(n: &str) -> [u8; 4] {
    let (base, op) = match n.split_once('@') { Some((b, o)) => (b, o.parse::<f64>().unwrap_or(1.0)), None => (n, 1.0) };
    let op = op.clamp(0.0, 1.0);
    if let Some(v) = base.strip_prefix("rgb:") {
        let p: Vec<f64> = v.split(',').filter_map(|t| t.parse().ok()).collect();
        if p.len() == 4 {
            let scale = if p[0] > 1.0 || p[1] > 1.0 || p[2] > 1.0 { 1.0 } else { 255.0 };
            return [
                (p[0] * scale).clamp(0.0, 255.0).round() as u8,
                (p[1] * scale).clamp(0.0, 255.0).round() as u8,
                (p[2] * scale).clamp(0.0, 255.0).round() as u8,
                (p[3].clamp(0.0, 1.0) * op * 255.0).round() as u8,
            ];
        }
    }
    let (c, base_a) = match base {
        "green" => ([52, 199, 89], 1.0),
        "red" => ([255, 59, 48], 1.0),
        "orange" => ([255, 149, 0], 1.0),
        "yellow" => ([255, 204, 0], 1.0),
        "pink" => ([255, 45, 85], 1.0),
        "purple" => ([175, 82, 222], 1.0),
        "indigo" => ([88, 86, 214], 1.0),
        "teal" => ([48, 176, 199], 1.0),
        "blue" | "accent" => ([0, 122, 255], 1.0),
        "black" | "primary" => ([0, 0, 0], 1.0),
        "white" => ([255, 255, 255], 1.0),
        "clear" => ([0, 0, 0], 0.0),
        "secondary" => ([60, 60, 67], 0.6),
        "tertiary" => ([60, 60, 67], 0.3),
        "quaternary" => ([60, 60, 67], 0.18),
        "gray" => ([142, 142, 147], 1.0),
        _ => ([142, 142, 147], 1.0),
    };
    [c[0], c[1], c[2], (base_a * op * 255.0).round() as u8]
}

pub fn color_init_rgb(uc: &mut Uc) -> Action {
    let (r, g, b, a) = (dreg(uc, R::D0), dreg(uc, R::D1), dreg(uc, R::D2), dreg(uc, R::D3));
    Action::Ret(crate::ui::new_node(uc, "Color", &format!("rgb:{r},{g},{b},{a}"), vec![]))
}

pub fn color_init_white(uc: &mut Uc) -> Action {
    let (w, a) = (dreg(uc, R::D0), dreg(uc, R::D1));
    Action::Ret(crate::ui::new_node(uc, "Color", &format!("rgb:{w},{w},{w},{a}"), vec![]))
}

pub fn color_from_uicolor(uc: &mut Uc) -> Action {
    let o = crate::hle::x(uc, 0);
    let rgba = uc.get_data().objc.uik.colors.get(&o).copied().unwrap_or([142, 142, 147, 255]);
    let (r, g, b, a) = (rgba[0] as f64 / 255.0, rgba[1] as f64 / 255.0, rgba[2] as f64 / 255.0, rgba[3] as f64 / 255.0);
    Action::Ret(crate::ui::new_node(uc, "Color", &format!("rgb:{r},{g},{b},{a}"), vec![]))
}

pub fn uicolor_from_color(uc: &mut Uc) -> Action {
    let c = crate::hle::x(uc, 0);
    let name = uc.get_data_mut().nodes.get(&c).map(|n| n.text.clone()).unwrap_or_default();
    let rgba = named_color(&name);
    let o = crate::foundation::new_obj(uc, "UIColor", crate::foundation::HObj::FileManager);
    uc.get_data_mut().objc.uik.colors.insert(o, rgba);
    Action::Ret(o)
}

pub fn cg_rect(uc: &mut Uc, which: u32) -> Action {
    let [x, y, w, h] = rect_regs(uc);
    if std::env::var("IPART_EV").is_ok() { eprintln!("[cgrect] {which} ({x},{y},{w},{h})"); }
    let v = match which { 0 => x + w / 2.0, 1 => y + h / 2.0, 2 => w, 3 => h, 4 => x, 5 => y, 6 => x + w, _ => y + h };
    uc.reg_write(R::D0, v.to_bits()).ok();
    Action::Void
}

fn color_obj(uc: &mut Uc, rgba: [u8; 4]) -> u64 {
    let o = crate::foundation::new_obj(uc, "UIColor", crate::foundation::HObj::FileManager);
    uc.get_data_mut().objc.uik.colors.insert(o, rgba);
    o
}

fn path_obj(uc: &mut Uc, pts: Vec<(f64, f64)>) -> u64 {
    let o = crate::foundation::new_obj(uc, "UIBezierPath", crate::foundation::HObj::FileManager);
    uc.get_data_mut().objc.uik.paths.insert(o, pts);
    o
}

fn oval(r: [f64; 4]) -> Vec<(f64, f64)> {
    (0..48).map(|i| { let a = i as f64 / 48.0 * std::f64::consts::TAU; (r[0] + r[2] / 2.0 + a.cos() * r[2] / 2.0, r[1] + r[3] / 2.0 + a.sin() * r[3] / 2.0) }).collect()
}

fn rrect(r: [f64; 4], rad: f64) -> Vec<(f64, f64)> {
    let rad = rad.min(r[2] / 2.0).min(r[3] / 2.0).max(0.0);
    let mut v = vec![];
    let corners = [(r[0] + r[2] - rad, r[1] + rad, -90.0), (r[0] + r[2] - rad, r[1] + r[3] - rad, 0.0), (r[0] + rad, r[1] + r[3] - rad, 90.0), (r[0] + rad, r[1] + rad, 180.0)];
    for (cx, cy, a0) in corners {
        for i in 0..=8 { let a = (a0 + i as f64 * 90.0 / 8.0).to_radians(); v.push((cx + a.cos() * rad, cy + a.sin() * rad)); }
    }
    v
}

fn rgba_of(uc: &mut Uc, o: u64) -> Option<[u8; 4]> { uc.get_data_mut().objc.uik.colors.get(&o).copied() }

fn draw_msg(uc: &mut Uc, recv: u64, cn: &str, anc: &str, class_side: bool, sel: &str) -> Option<Action> {
    let d = |uc: &Uc, i: u32| f64::from_bits(uc.reg_read(R::D0 as i32 + i as i32).unwrap_or(0));
    let c = if cn.is_empty() { anc } else { cn };
    if class_side && (c == "UIColor" || anc == "UIColor") {
        let col = match sel {
            "blackColor" | "labelColor" => [0, 0, 0, 255],
            "whiteColor" | "systemBackgroundColor" | "secondarySystemGroupedBackgroundColor" => [255, 255, 255, 255],
            "secondarySystemBackgroundColor" | "systemGroupedBackgroundColor" => [242, 242, 247, 255],
            "tertiarySystemBackgroundColor" | "tertiarySystemGroupedBackgroundColor" => [255, 255, 255, 255],
            "secondaryLabelColor" => [60, 60, 67, 153],
            "tertiaryLabelColor" => [60, 60, 67, 77],
            "quaternaryLabelColor" => [60, 60, 67, 46],
            "separatorColor" => [60, 60, 67, 74],
            "clearColor" => [0, 0, 0, 0],
            "redColor" | "systemRedColor" => [255, 59, 48, 255],
            "greenColor" | "systemGreenColor" => [52, 199, 89, 255],
            "blueColor" | "systemBlueColor" | "tintColor" => [0, 122, 255, 255],
            "orangeColor" | "systemOrangeColor" => [255, 149, 0, 255],
            "yellowColor" | "systemYellowColor" => [255, 204, 0, 255],
            "systemPinkColor" => [255, 45, 85, 255],
            "purpleColor" | "systemPurpleColor" => [175, 82, 222, 255],
            "systemIndigoColor" => [88, 86, 214, 255],
            "systemTealColor" => [48, 176, 199, 255],
            "grayColor" | "systemGrayColor" => [142, 142, 147, 255],
            "systemGray2Color" => [174, 174, 178, 255],
            "systemGray3Color" => [199, 199, 204, 255],
            "systemGray4Color" => [209, 209, 214, 255],
            "systemGray5Color" => [229, 229, 234, 255],
            "systemGray6Color" => [242, 242, 247, 255],
            "lightGrayColor" => [170, 170, 170, 255],
            "darkGrayColor" => [85, 85, 85, 255],
            "colorWithRed:green:blue:alpha:" => { let v: Vec<u8> = (0..4).map(|i| (d(uc, i).clamp(0.0, 1.0) * 255.0) as u8).collect(); [v[0], v[1], v[2], v[3]] }
            "colorWithWhite:alpha:" => { let w = (d(uc, 0).clamp(0.0, 1.0) * 255.0) as u8; [w, w, w, (d(uc, 1).clamp(0.0, 1.0) * 255.0) as u8] }
            _ => return None,
        };
        return Some(Action::Ret(color_obj(uc, col)));
    }
    if !class_side && uc.get_data_mut().objc.uik.colors.contains_key(&recv) {
        let rgba = rgba_of(uc, recv).unwrap();
        return Some(match sel {
            "colorWithAlphaComponent:" => { let a = d(uc, 0).clamp(0.0, 1.0); Action::Ret(color_obj(uc, [rgba[0], rgba[1], rgba[2], (rgba[3] as f64 * a) as u8])) }
            "setFill" => { uc.get_data_mut().objc.uik.fill = rgba; Action::Void }
            "setStroke" => { uc.get_data_mut().objc.uik.stroke = rgba; Action::Void }
            "set" => { uc.get_data_mut().objc.uik.fill = rgba; uc.get_data_mut().objc.uik.stroke = rgba; Action::Void }
            _ => Action::Ret(0),
        });
    }
    if class_side && (c == "UIFont" || anc == "UIFont") {
        let size = match sel { "systemFontOfSize:weight:" | "systemFontOfSize:" | "boldSystemFontOfSize:" | "monospacedSystemFontOfSize:weight:" | "monospacedDigitSystemFontOfSize:weight:" => d(uc, 0), _ => return None };
        let o = crate::foundation::new_obj(uc, "UIFont", crate::foundation::HObj::FileManager);
        uc.get_data_mut().objc.uik.fonts.insert(o, size);
        return Some(Action::Ret(o));
    }
    if class_side && (c == "UIBezierPath" || anc == "UIBezierPath") {
        let pts = match sel {
            "bezierPath" => vec![],
            "bezierPathWithOvalInRect:" => oval([d(uc, 0), d(uc, 1), d(uc, 2), d(uc, 3)]),
            "bezierPathWithRect:" => { let r = [d(uc, 0), d(uc, 1), d(uc, 2), d(uc, 3)]; vec![(r[0], r[1]), (r[0] + r[2], r[1]), (r[0] + r[2], r[1] + r[3]), (r[0], r[1] + r[3])] }
            "bezierPathWithRoundedRect:cornerRadius:" => rrect([d(uc, 0), d(uc, 1), d(uc, 2), d(uc, 3)], d(uc, 4)),
            _ => return None,
        };
        return Some(Action::Ret(path_obj(uc, pts)));
    }
    if !class_side && uc.get_data_mut().objc.uik.paths.contains_key(&recv) {
        return Some(match sel {
            "moveToPoint:" | "addLineToPoint:" => { let p = (d(uc, 0), d(uc, 1)); uc.get_data_mut().objc.uik.paths.get_mut(&recv).unwrap().push(p); Action::Void }
            "closePath" => Action::Void,
            "setLineWidth:" => { let w = d(uc, 0); uc.get_data_mut().objc.uik.lw.insert(recv, w); Action::Void }
            "addArcWithCenter:radius:startAngle:endAngle:clockwise:" => {
                let (cx, cy, r, a0, a1) = (d(uc, 0), d(uc, 1), d(uc, 2), d(uc, 3), d(uc, 4));
                let cw = crate::hle::x(uc, 2) & 1 == 1;
                let (mut a0, mut a1) = (a0, a1);
                if cw && a1 < a0 { a1 += std::f64::consts::TAU; }
                if !cw && a1 > a0 { a0 += std::f64::consts::TAU; }
                let steps = 32;
                let pts: Vec<(f64, f64)> = (0..=steps).map(|i| { let a = a0 + (a1 - a0) * i as f64 / steps as f64; (cx + a.cos() * r, cy + a.sin() * r) }).collect();
                uc.get_data_mut().objc.uik.paths.get_mut(&recv).unwrap().extend(pts);
                Action::Void
            }
            "fill" => {
                let (pts, col) = { let u = &uc.get_data_mut().objc.uik; (u.paths[&recv].clone(), u.fill) };
                uc.get_data_mut().objc.uik.ops.push(Op::Fill(pts, col));
                Action::Void
            }
            "stroke" => {
                let (pts, col, lw) = { let u = &uc.get_data_mut().objc.uik; (u.paths[&recv].clone(), u.stroke, u.lw.get(&recv).copied().unwrap_or(1.0)) };
                uc.get_data_mut().objc.uik.ops.push(Op::Stroke(pts, col, lw));
                Action::Void
            }
            "addClip" | "setLineCapStyle:" | "setLineJoinStyle:" | "setFlatness:" => Action::Void,
            _ => Action::Ret(0),
        });
    }
    if !class_side && (anc == "NSAttributedString" || c == "NSAttributedString" || c == "NSMutableAttributedString") {
        match sel {
            "initWithString:attributes:" => {
                let text = crate::foundation::str_of(uc, crate::hle::x(uc, 2)).unwrap_or_default();
                let dict = crate::hle::x(uc, 3);
                let pairs = match uc.get_data_mut().objc.hobjs.get(&dict) { Some(crate::foundation::HObj::Dict(v)) => v.clone(), _ => vec![] };
                uc.get_data_mut().objc.uik.attr.insert(recv, (text, pairs));
                return Some(Action::Ret(recv));
            }
            "initWithString:" => {
                let text = crate::foundation::str_of(uc, crate::hle::x(uc, 2)).unwrap_or_default();
                uc.get_data_mut().objc.uik.attr.insert(recv, (text, vec![]));
                return Some(Action::Ret(recv));
            }
            "string" => {
                let t = uc.get_data_mut().objc.uik.attr.get(&recv).map(|a| a.0.clone()).unwrap_or_default();
                return Some(Action::Ret(crate::foundation::new_str(uc, &t)));
            }
            "size" | "drawAtPoint:" | "drawInRect:" => {
                let (text, pairs) = uc.get_data_mut().objc.uik.attr.get(&recv).cloned().unwrap_or_default();
                let (size, col) = text_style(uc, &pairs);
                let w = text.chars().count() as f64 * size * 0.56;
                let h = size * 1.2;
                if sel == "size" {
                    uc.reg_write(R::D0, w.to_bits()).ok();
                    uc.reg_write(R::D1, h.to_bits()).ok();
                    return Some(Action::Void);
                }
                let (x0, y0) = if sel == "drawAtPoint:" { (d(uc, 0), d(uc, 1)) } else { (d(uc, 0) + (d(uc, 2) - w) / 2.0, d(uc, 1)) };
                uc.get_data_mut().objc.uik.ops.push(Op::Text(text, x0, y0, size, col));
                return Some(Action::Void);
            }
            _ => return Some(Action::Ret(0)),
        }
    }
    if !class_side && (anc == "NSString" || c == "NSString") && (sel.starts_with("drawAtPoint:") || sel.starts_with("drawInRect:") || sel.starts_with("sizeWithAttributes:")) {
        let text = crate::foundation::str_of(uc, recv).unwrap_or_default();
        let attrs_reg = if sel.starts_with("drawAtPoint:") { 2 } else if sel.starts_with("drawInRect:") { 2 } else { 2 };
        let dict = crate::hle::x(uc, attrs_reg);
        let pairs = match uc.get_data_mut().objc.hobjs.get(&dict) { Some(crate::foundation::HObj::Dict(v)) => v.clone(), _ => vec![] };
        let (size, col) = text_style(uc, &pairs);
        let w = text.chars().count() as f64 * size * 0.56;
        let h = size * 1.2;
        if sel.starts_with("sizeWithAttributes:") {
            uc.reg_write(R::D0, w.to_bits()).ok();
            uc.reg_write(R::D1, h.to_bits()).ok();
            return Some(Action::Void);
        }
        let (x0, y0) = if sel.starts_with("drawAtPoint:") { (d(uc, 0), d(uc, 1)) } else { (d(uc, 0) + (d(uc, 2) - w) / 2.0, d(uc, 1)) };
        uc.get_data_mut().objc.uik.ops.push(Op::Text(text, x0, y0, size, col));
        return Some(Action::Void);
    }
    None
}

pub fn touch(uc: &mut Uc, phase: u8, x: f64, y: f64) -> Action {
    let view = uc.get_data_mut().objc.uik.pad_view;
    if uc.get_data_mut().trace || std::env::var("IPART_EV").is_ok() { eprintln!("[touch-event] phase={phase} {x},{y}"); }
    if view == 0 { return crate::hle::resume_walk_root(uc); }
    let mut t = uc.get_data_mut().objc.uik.cur_touch;
    if phase == 0 || t == 0 { t = crate::foundation::new_obj(uc, "UITouch", crate::foundation::HObj::Num(0.0)); }
    uc.get_data_mut().objc.uik.cur_touch = if phase == 2 { 0 } else { t };
    uc.get_data_mut().objc.uik.touch.insert(t, (phase, x, y));
    let set = crate::foundation::new_obj(uc, "NSSet", crate::foundation::HObj::Arr(vec![t]));
    let name = match phase { 0 => "touchesBegan:withEvent:", 1 => "touchesMoved:withEvent:", _ => "touchesEnded:withEvent:" };
    let class = rd_u64(uc, view) & 0x0000_7fff_ffff_fff8;
    match crate::objc::find_method_pub(uc, class, name) {
        Some(imp) => {
            let sel = crate::objc::sel_ptr_pub(uc, name);
            Action::Call { target: imp, args: [view, sel, set, 0, 0, 0], x8: 0, x20: 0, then: Some(crate::hle::resume_walk_root) }
        }
        None => crate::hle::resume_walk_root(uc),
    }
}

fn fond_de_vue(fond: Option<[u8; 4]>, transparent: bool) -> Option<[u8; 4]> {
    fond.or((!transparent).then_some([0, 0, 0, 255]))
}

pub fn drawn(uc: &mut Uc) -> Action {
    let [largeur, hauteur] = ecran(uc);
    let mut ops = uc.get_data_mut().objc.uik.ops.clone();
    let (fond, transparent) = { let u = &uc.get_data().objc.uik; (u.fond, u.transparent) };
    if let Some(couleur) = fond_de_vue(fond, transparent) {
        ops.insert(0, Op::Fill(vec![(0.0, 0.0), (largeur, 0.0), (largeur, hauteur), (0.0, hauteur)], couleur));
    }
    if std::env::var("IPART_UIK").is_ok() { eprintln!("[uikit] ops={} {:?}", ops.len(), ops.iter().take(6).collect::<Vec<_>>()); }
    for (_, it) in uc.get_data_mut().ui_items.iter_mut().rev() {
        if let crate::ui::UiItem::Leaf(n) = it { if n.kind == "PadSurface" { n.pad = ops; break; } }
    }
    crate::hle::resume_walk(uc)
}

fn text_style(uc: &mut Uc, pairs: &[(u64, u64)]) -> (f64, [u8; 4]) {
    let mut size = 12.0;
    let mut col = [255u8, 255, 255, 255];
    for (_, v) in pairs {
        if let Some(f) = uc.get_data_mut().objc.uik.fonts.get(v) { size = *f; }
        if let Some(c) = uc.get_data_mut().objc.uik.colors.get(v) { col = *c; }
    }
    (size, col)
}

#[cfg(test)]
mod tests_fond {
    use super::*;

    #[test]
    fn une_vue_opaque_sans_couleur_est_noire_et_une_vue_transparente_laisse_voir() {
        assert_eq!(fond_de_vue(None, false), Some([0, 0, 0, 255]));
        assert_eq!(fond_de_vue(None, true), None);
        assert_eq!(fond_de_vue(Some([1, 2, 3, 255]), false), Some([1, 2, 3, 255]));
    }

    #[test]
    fn named_color_resout_couleurs_systeme_et_opacite_rgb() {
        assert_eq!(named_color("pink"), [255, 45, 85, 255]);
        assert_eq!(named_color("clear"), [0, 0, 0, 0]);
        assert_eq!(named_color("white@0.50"), [255, 255, 255, 128]);
        assert_eq!(named_color("rgb:1,0,0,1@0.50"), [255, 0, 0, 128]);
    }
}
