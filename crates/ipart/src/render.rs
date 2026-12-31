use crate::ui::{Node, UiItem};
use std::collections::HashMap;

pub enum N {
    Stack(bool, f64, u8, Vec<N>),
    ZStack(Vec<N>),
    Grid(usize, f64, Vec<N>),
    Picker(usize, String, Vec<N>),
    Group(Vec<N>),
    Pad([f64; 4], Box<N>),
    Frame(Option<f64>, Box<N>),
    Size(Option<f64>, Option<f64>, Box<N>),
    Ratio(f64, Box<N>),
    Mod(String, Box<N>),
    Font(Node, Box<N>),
    Color(String, Box<N>),
    Leaf(Node),
}

pub struct Fonts {
    pub regular: fontdue::Font,
    pub bold: fontdue::Font,
}

impl Fonts {
    pub fn load() -> Option<Fonts> {
        let mut dirs: Vec<std::path::PathBuf> = Vec::new();
        if let Ok(v) = std::env::var("IPART_FONT_DIRS") { dirs.extend(v.split(':').filter(|d| !d.is_empty()).map(std::path::PathBuf::from)); }
        if let Ok(v) = std::env::var("XDG_DATA_DIRS") {
            for d in v.split(':').filter(|d| !d.is_empty()) {
                dirs.push(std::path::Path::new(d).join("fonts"));
                dirs.push(std::path::Path::new(d).join("X11/fonts"));
            }
        }
        for d in ["/usr/share/fonts", "/usr/local/share/fonts", "/run/current-system/sw/share/X11/fonts", "/run/current-system/sw/share/fonts"] { dirs.push(d.into()); }
        if let Ok(h) = std::env::var("HOME") {
            dirs.push(std::path::Path::new(&h).join(".nix-profile/share/fonts"));
            dirs.push(std::path::Path::new(&h).join(".local/share/fonts"));
        }
        if let Ok(u) = std::env::var("USER") { dirs.push(std::path::Path::new("/etc/profiles/per-user").join(u).join("share/fonts")); }
        fn walk(d: &std::path::Path, depth: u32, out: &mut Vec<std::path::PathBuf>) {
            if depth > 7 { return; }
            let Ok(rd) = std::fs::read_dir(d) else { return };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() { walk(&p, depth + 1, out); } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ttf") || x.eq_ignore_ascii_case("otf")) { out.push(p); }
            }
        }
        let mut files = Vec::new();
        for d in &dirs { walk(d, 0, &mut files); }
        let pick = |prefs: &[&str]| -> Option<fontdue::Font> {
            for pref in prefs {
                for f in &files {
                    if f.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(pref)) {
                        if let Ok(b) = std::fs::read(f) {
                            if let Ok(font) = fontdue::Font::from_bytes(b, fontdue::FontSettings::default()) { return Some(font); }
                        }
                    }
                }
            }
            None
        };
        let extra: Vec<std::path::PathBuf> = std::env::var("IPART_FONT_DIRS").map(|v| v.split(':').filter(|d| !d.is_empty()).map(std::path::PathBuf::from).collect()).unwrap_or_default();
        let by_fontconfig = |weight: &str| -> Option<fontdue::Font> {
            let file = fontconfig_match(&format!("{SYSTEM_UI_FAMILIES}{weight}"), &extra)?;
            fontdue::Font::from_bytes(std::fs::read(file).ok()?, fontdue::FontSettings::default()).ok()
        };
        let regular = by_fontconfig("").or_else(|| pick(&["DejaVuSans.ttf", "LiberationSans-Regular.ttf", "NotoSans-Regular.ttf", "Roboto-Regular.ttf", "Arial.ttf"]))?;
        let bold = by_fontconfig(":bold").or_else(|| pick(&["DejaVuSans-Bold.ttf", "LiberationSans-Bold.ttf", "NotoSans-Bold.ttf", "Roboto-Bold.ttf"])).or_else(|| pick(&["DejaVuSans.ttf", "LiberationSans-Regular.ttf", "NotoSans-Regular.ttf", "Roboto-Regular.ttf", "Arial.ttf"]))?;
        Some(Fonts { regular, bold })
    }
}

const SYSTEM_UI_FAMILIES: &str = "SF Pro Text,San Francisco,.AppleSystemUIFont,sans-serif";

fn fontconfig_match(pattern: &str, extra_dirs: &[std::path::PathBuf]) -> Option<std::path::PathBuf> {
    let mut cmd = std::process::Command::new("fc-match");
    cmd.args(["-f", "%{file}", pattern]);
    if !extra_dirs.is_empty() {
        let conf = std::env::temp_dir().join(format!("ipart-fonts-{}.conf", std::process::id()));
        let dirs: String = extra_dirs.iter().map(|d| format!("<dir>{}</dir>", d.display())).collect();
        std::fs::write(&conf, format!("<?xml version=\"1.0\"?><fontconfig><include ignore_missing=\"yes\">/etc/fonts/fonts.conf</include>{dirs}</fontconfig>")).ok()?;
        cmd.env("FONTCONFIG_FILE", &conf);
    }
    let out = cmd.output().ok()?;
    let _ = std::fs::remove_file(std::env::temp_dir().join(format!("ipart-fonts-{}.conf", std::process::id())));
    let file = String::from_utf8(out.stdout).ok()?;
    let path = std::path::PathBuf::from(file.trim());
    if out.status.success() && path.is_file() { Some(path) } else { None }
}

fn largeur_de_cellule(largeur: f64, colonnes: usize, espacement: f64) -> f64 {
    let n = colonnes.max(1) as f64;
    ((largeur - espacement * (n - 1.0)) / n).max(0.0)
}

fn hauteurs_de_rangees(hauteurs: impl Iterator<Item = f64>, colonnes: usize) -> Vec<f64> {
    let toutes: Vec<f64> = hauteurs.collect();
    toutes.chunks(colonnes.max(1)).map(|r| r.iter().copied().fold(0.0, f64::max)).collect()
}

fn is_spacer(n: &N) -> bool { matches!(n, N::Leaf(l) if l.kind == "Spacer") }

pub fn build(items: &[(usize, UiItem)]) -> N {
    fn kids(items: &[(usize, UiItem)], i: usize) -> (Vec<N>, usize) {
        let d = items[i].0;
        let mut out = vec![];
        let mut j = i + 1;
        while j < items.len() && items[j].0 > d {
            let (n, nj) = node(items, j);
            if let Some(n) = n { out.push(n); }
            j = nj;
        }
        (out, j)
    }
    fn one(mut v: Vec<N>) -> N {
        if v.len() == 1 { v.pop().unwrap() } else { N::Group(v) }
    }
    fn node(items: &[(usize, UiItem)], i: usize) -> (Option<N>, usize) {
        let (ks, j) = kids(items, i);
        let n = match &items[i].1 {
            UiItem::Stack(k, sp) => {
                let (base, al) = match k.split_once('/') { Some((b, "lead")) => (b, 1u8), Some((b, _)) => (b, 2u8), None => (k.as_str(), 0u8) };
                if base == "Grid" {
                    let colonnes = k.split_once('/').and_then(|(_, n)| n.parse().ok()).unwrap_or(1);
                    N::Grid(colonnes, *sp, flatten(ks))
                } else if base == "ZStack" { N::ZStack(flatten(ks)) }
                else if let Some(reste) = base.strip_prefix("Picker:") {
                    let (id, sel) = reste.split_once(':').map(|(a, b)| (a.parse().unwrap_or(0), b.to_string())).unwrap_or((0, String::new()));
                    N::Picker(id, sel, flatten(ks))
                } else if base == "Picker" { N::Picker(0, String::new(), flatten(ks)) }
                else { N::Stack(base != "HStack", *sp, al, flatten(ks)) }
            }
            UiItem::Group => N::Group(ks),
            UiItem::Pad(p) => N::Pad(*p, Box::new(one(ks))),
            UiItem::Frame(w) => N::Frame(*w, Box::new(one(ks))),
            UiItem::Size(w, h) => N::Size(*w, *h, Box::new(one(ks))),
            UiItem::Ratio(r) => N::Ratio(*r, Box::new(one(ks))),
            UiItem::Mod(m) => N::Mod(m.clone(), Box::new(one(ks))),
            UiItem::EnvFont(f) => N::Font(f.clone(), Box::new(one(ks))),
            UiItem::EnvColor(c) => N::Color(c.clone(), Box::new(one(ks))),
            UiItem::Leaf(n) => {
                if n.kind == "Button" && !ks.is_empty() {
                    return (Some(N::Mod("button".into(), Box::new(one(ks)))), j);
                }
                if n.kind == "Button" && !n.text.is_empty() {
                    let titre = crate::ui::Node { kind: "Text".into(), text: n.text.clone(), ..Default::default() };
                    return (Some(N::Mod("button".into(), Box::new(N::Leaf(titre)))), j);
                }
                N::Leaf(n.clone())
            }
        };
        (Some(n), j)
    }
    fn flatten(v: Vec<N>) -> Vec<N> {
        let mut out = vec![];
        for n in v {
            match n { N::Group(g) => out.extend(flatten(g)), o => out.push(o) }
        }
        out
    }
    if items.is_empty() { return N::Group(vec![]); }
    let mut roots = vec![];
    let mut i = 0;
    while i < items.len() {
        let (n, j) = node(items, i);
        if let Some(n) = n { roots.push(n); }
        i = j;
    }
    one(flatten(roots))
}

#[derive(Clone, Default)]
pub struct Style {
    pub teinte: u8,
    pub alignement: u8,
    pub lignes: usize,
    pub bordure: bool,
    pub sans_teinte: bool,
    pub segmente: bool,
    pub size: f32,
    pub bold: bool,
    pub accent: bool,
    pub prominent: bool,
    pub couleur: Option<[u8; 4]>,
    pub rayon_clip: f64,
    pub a_titre_nav: bool,
}

pub type MatriceCouleur = [f32; 20];

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
    pub scale: f32,
    pub clip: Option<[i64; 4]>,
}

impl Canvas {
    pub fn new(w: usize, h: usize, scale: f32) -> Canvas {
        Canvas { w, h, px: vec![255; w * h * 4], scale, clip: None }
    }
    fn blend(&mut self, x: i64, y: i64, c: [u8; 3], a: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h || a <= 0.0 { return; }
        if let Some(c) = self.clip { if x < c[0] || y < c[1] || x >= c[2] || y >= c[3] { return; } }
        let i = (y as usize * self.w + x as usize) * 4;
        for k in 0..3 { self.px[i + k] = (self.px[i + k] as f32 * (1.0 - a) + c[k] as f32 * a) as u8; }
    }
    pub fn blit(&mut self, px: &crate::car::Pixels, x: f64, y: f64, tint: Option<[u8; 3]>) {
        let (x0, y0) = ((x * self.scale as f64).round() as i64, (y * self.scale as f64).round() as i64);
        for iy in 0..px.height as i64 {
            for ix in 0..px.width as i64 {
                let (dx, dy) = (x0 + ix, y0 + iy);
                if dx < 0 || dy < 0 || dx as usize >= self.w || dy as usize >= self.h { continue; }
                if let Some(c) = self.clip { if dx < c[0] || dy < c[1] || dx >= c[2] || dy >= c[3] { continue; } }
                let s = ((iy as u32 * px.width + ix as u32) * 4) as usize;
                let a = px.rgba[s + 3] as u32;
                if a == 0 { continue; }
                let d = (dy as usize * self.w + dx as usize) * 4;
                for k in 0..3 {
                    let src = match tint { Some(c) => c[k] as u32 * a / 255, None => px.rgba[s + k] as u32 };
                    self.px[d + k] = (src + self.px[d + k] as u32 * (255 - a) / 255).min(255) as u8;
                }
            }
        }
    }
    pub fn rrect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, c: [u8; 3], fill: bool, stroke: f64) {
        let s = self.scale as f64;
        let (x0, y0, x1, y1) = (x * s, y * s, (x + w) * s, (y + h) * s);
        let r = (r * s).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
        let sw = stroke * s;
        for py in (y0.floor() as i64 - 1)..(y1.ceil() as i64 + 1) {
            for px in (x0.floor() as i64 - 1)..(x1.ceil() as i64 + 1) {
                let (fx, fy) = (px as f64 + 0.5, py as f64 + 0.5);
                let cx = (fx - (x0 + x1) / 2.0).abs() - ((x1 - x0) / 2.0 - r);
                let cy = (fy - (y0 + y1) / 2.0).abs() - ((y1 - y0) / 2.0 - r);
                let d = (cx.max(0.0).powi(2) + cy.max(0.0).powi(2)).sqrt() + cx.max(cy).min(0.0) - r;
                let cov = if fill { (0.5 - d).clamp(0.0, 1.0) } else { (0.5 - (d.abs() - sw / 2.0)).clamp(0.0, 1.0) };
                if cov > 0.0 { self.blend(px, py, c, cov as f32); }
            }
        }
    }
    pub fn rrect_alpha(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, c: [u8; 3], alpha: f32) {
        let s = self.scale as f64;
        let (x0, y0, x1, y1) = (x * s, y * s, (x + w) * s, (y + h) * s);
        let r = (r * s).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
        for py in (y0.floor() as i64 - 1)..(y1.ceil() as i64 + 1) {
            for px in (x0.floor() as i64 - 1)..(x1.ceil() as i64 + 1) {
                let d = Self::sdf_rrect(px as f64 + 0.5, py as f64 + 0.5, x0, y0, x1, y1, r);
                let cov = (0.5 - d).clamp(0.0, 1.0) as f32 * alpha;
                if cov > 0.0 { self.blend(px, py, c, cov); }
            }
        }
    }

    fn sdf_rrect(fx: f64, fy: f64, x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> f64 {
        let cx = (fx - (x0 + x1) / 2.0).abs() - ((x1 - x0) / 2.0 - r);
        let cy = (fy - (y0 + y1) / 2.0).abs() - ((y1 - y0) / 2.0 - r);
        (cx.max(0.0).powi(2) + cy.max(0.0).powi(2)).sqrt() + cx.max(cy).min(0.0) - r
    }

    fn flouter_tampon(a: &mut [u8], bw: usize, bh: usize, canaux: usize, radius: i64) {
        if radius <= 0 || bw == 0 || bh == 0 { return; }
        let mut b = vec![0u8; a.len()];
        let r = radius as isize;
        for _ in 0..3 {
            for by in 0..bh {
                let mut sums = [0u32; 4];
                let mut n = 0u32;
                let init_hi = (r as usize).min(bw - 1);
                for xx in 0..=init_hi {
                    let i = (by * bw + xx) * canaux;
                    for k in 0..canaux { sums[k] += a[i + k] as u32; }
                    n += 1;
                }
                for bx in 0..bw {
                    let o = (by * bw + bx) * canaux;
                    for k in 0..canaux { b[o + k] = (sums[k] / n.max(1)) as u8; }
                    let entrer = bx as isize + r + 1;
                    if entrer >= 0 && (entrer as usize) < bw {
                        let i = (by * bw + entrer as usize) * canaux;
                        for k in 0..canaux { sums[k] += a[i + k] as u32; }
                        n += 1;
                    }
                    let sortir = bx as isize - r;
                    if sortir >= 0 && (sortir as usize) < bw {
                        let i = (by * bw + sortir as usize) * canaux;
                        for k in 0..canaux { sums[k] -= a[i + k] as u32; }
                        n -= 1;
                    }
                }
            }
            for bx in 0..bw {
                let mut sums = [0u32; 4];
                let mut n = 0u32;
                let init_hi = (r as usize).min(bh - 1);
                for yy in 0..=init_hi {
                    let i = (yy * bw + bx) * canaux;
                    for k in 0..canaux { sums[k] += b[i + k] as u32; }
                    n += 1;
                }
                for by in 0..bh {
                    let o = (by * bw + bx) * canaux;
                    for k in 0..canaux { a[o + k] = (sums[k] / n.max(1)) as u8; }
                    let entrer = by as isize + r + 1;
                    if entrer >= 0 && (entrer as usize) < bh {
                        let i = (entrer as usize * bw + bx) * canaux;
                        for k in 0..canaux { sums[k] += b[i + k] as u32; }
                        n += 1;
                    }
                    let sortir = by as isize - r;
                    if sortir >= 0 && (sortir as usize) < bh {
                        let i = (sortir as usize * bw + bx) * canaux;
                        for k in 0..canaux { sums[k] -= b[i + k] as u32; }
                        n -= 1;
                    }
                }
            }
        }
    }

    fn blurred_copy(&self, x0: i64, y0: i64, x1: i64, y1: i64, radius: i64) -> Vec<u8> {
        let (bw, bh) = ((x1 - x0).max(1) as usize, (y1 - y0).max(1) as usize);
        let mut a = vec![0u8; bw * bh * 3];
        for by in 0..bh {
            for bx in 0..bw {
                let sx = (x0 + bx as i64).clamp(0, self.w as i64 - 1) as usize;
                let sy = (y0 + by as i64).clamp(0, self.h as i64 - 1) as usize;
                let i = (sy * self.w + sx) * 4;
                a[(by * bw + bx) * 3..(by * bw + bx) * 3 + 3].copy_from_slice(&self.px[i..i + 3]);
            }
        }
        Self::flouter_tampon(&mut a, bw, bh, 3, radius);
        a
    }

    pub fn flouter_en_place(&mut self, rayon_points: f64) {
        let radius = ((rayon_points * self.scale as f64 * 0.6).round() as i64).clamp(0, 60);
        if radius == 0 { return; }
        Self::flouter_tampon(&mut self.px, self.w, self.h, 4, radius);
    }

    pub fn composer_sur(&mut self, source: &Canvas) {
        for (fond, pixel) in self.px.chunks_exact_mut(4).zip(source.px.chunks_exact(4)) {
            if pixel[3] == 0 { continue; }
            let a = pixel[3] as f32 / 255.0;
            for k in 0..3 {
                fond[k] = (pixel[k] as f32 + fond[k] as f32 * (1.0 - a)).clamp(0.0, 255.0).round() as u8;
            }
            fond[3] = (pixel[3] as f32 + fond[3] as f32 * (1.0 - a)).clamp(0.0, 255.0).round() as u8;
        }
    }

    pub fn poser_avec_matrice(&mut self, source: &Canvas, m: &MatriceCouleur) {
        for (fond, pixel) in self.px.chunks_exact_mut(4).zip(source.px.chunks_exact(4)) {
            if pixel[3] == 0 { continue; }
            let a = pixel[3] as f32 / 255.0;
            let e = [pixel[0] as f32 / 255.0 / a, pixel[1] as f32 / 255.0 / a, pixel[2] as f32 / 255.0 / a, a];
            let sortie: [f32; 4] = std::array::from_fn(|i| (m[i * 5] * e[0] + m[i * 5 + 1] * e[1] + m[i * 5 + 2] * e[2] + m[i * 5 + 3] * e[3] + m[i * 5 + 4]).clamp(0.0, 1.0));
            let alpha = sortie[3];
            for k in 0..3 { fond[k] = (sortie[k] * alpha * 255.0 + fond[k] as f32 * (1.0 - alpha)).round() as u8; }
            fond[3] = (alpha * 255.0 + fond[3] as f32 * (1.0 - alpha)).round() as u8;
        }
    }

    pub fn flou_arriere_plan(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, rayon_flou: f64, saturation: Option<f32>, teinte: Option<([u8; 3], f32)>, matrice: Option<&MatriceCouleur>) {
        if w <= 0.0 || h <= 0.0 { return; }
        let s = self.scale as f64;
        let (x0, y0, x1, y1) = (x * s, y * s, (x + w) * s, (y + h) * s);
        let r = (r * s).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        let bx0 = (x0.floor() as i64).clamp(0, self.w as i64);
        let by0 = (y0.floor() as i64).clamp(0, self.h as i64);
        let bx1 = (x1.ceil() as i64).clamp(0, self.w as i64);
        let by1 = (y1.ceil() as i64).clamp(0, self.h as i64);
        if bx1 <= bx0 || by1 <= by0 { return; }
        let radius = ((rayon_flou * s * 0.6).round() as i64).clamp(0, 60);
        let blur = self.blurred_copy(bx0, by0, bx1, by1, radius);
        let bw = (bx1 - bx0) as usize;
        for py in by0..by1 {
            for px in bx0..bx1 {
                if let Some(cl) = self.clip { if px < cl[0] || py < cl[1] || px >= cl[2] || py >= cl[3] { continue; } }
                let d = Self::sdf_rrect(px as f64 + 0.5, py as f64 + 0.5, x0, y0, x1, y1, r);
                let cov = (0.5 - d).clamp(0.0, 1.0) as f32;
                if cov <= 0.0 { continue; }
                let i = ((py - by0) as usize * bw + (px - bx0) as usize) * 3;
                let mut c = [blur[i] as f32, blur[i + 1] as f32, blur[i + 2] as f32];
                if let Some(sat) = saturation {
                    let lum = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
                    for v in c.iter_mut() { *v = (lum + (*v - lum) * sat).clamp(0.0, 255.0); }
                }
                if let Some(m) = matrice {
                    let e = [c[0] / 255.0, c[1] / 255.0, c[2] / 255.0, 1.0];
                    for k in 0..3 {
                        c[k] = ((m[k * 5] * e[0] + m[k * 5 + 1] * e[1] + m[k * 5 + 2] * e[2] + m[k * 5 + 3] * e[3] + m[k * 5 + 4]).clamp(0.0, 1.0)) * 255.0;
                    }
                }
                if let Some((tc, ta)) = teinte {
                    for k in 0..3 { c[k] = c[k] * (1.0 - ta) + tc[k] as f32 * ta; }
                }
                let o = (py as usize * self.w + px as usize) * 4;
                for k in 0..3 { self.px[o + k] = (self.px[o + k] as f32 * (1.0 - cov) + c[k] * cov).round() as u8; }
            }
        }
    }

    pub fn glass(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, tint: Option<([u8; 3], f32)>) {
        self.glass_avec_matrice(x, y, w, h, r, tint, None);
    }

    pub fn glass_avec_matrice(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, tint: Option<([u8; 3], f32)>, matrice: Option<&MatriceCouleur>) {
        if w <= 0.0 || h <= 0.0 { return; }
        let s = self.scale as f64;
        let (x0, y0, x1, y1) = (x * s, y * s, (x + w) * s, (y + h) * s);
        let r = (r * s).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
        let shadow = (14.0 * s).ceil() as i64;
        let (bx0, by0) = (x0.floor() as i64 - shadow, y0.floor() as i64 - shadow);
        let (bx1, by1) = (x1.ceil() as i64 + shadow, y1.ceil() as i64 + shadow);
        let blur = self.blurred_copy(bx0, by0, bx1, by1, ((8.0 * s) as i64).max(2));
        let bw = (bx1 - bx0).max(1) as usize;
        let bh = (by1 - by0).max(1) as usize;
        let bevel = (10.0 * s).max(2.0);
        for py in by0..by1 {
            for px in bx0..bx1 {
                let (fx, fy) = (px as f64 + 0.5, py as f64 + 0.5);
                let d = Self::sdf_rrect(fx, fy, x0, y0, x1, y1, r);
                if d > 0.0 {
                    let sh = (1.0 - d / shadow as f64).clamp(0.0, 1.0).powi(2) as f32 * 0.10;
                    if sh > 0.0 { self.blend(px, py, [0, 0, 0], sh); }
                    continue;
                }
                let depth = -d;
                let edge = (1.0 - depth / bevel).clamp(0.0, 1.0);
                let pull = edge * edge * 6.0 * s;
                let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                let (vx, vy) = (cx - fx, cy - fy);
                let vl = (vx * vx + vy * vy).sqrt().max(1e-6);
                let sx = (fx + vx / vl * pull - bx0 as f64).clamp(0.0, bw as f64 - 1.0) as usize;
                let sy = (fy + vy / vl * pull - by0 as f64).clamp(0.0, bh as f64 - 1.0) as usize;
                let i = (sy * bw + sx) * 3;
                let mut c = [blur[i] as f32, blur[i + 1] as f32, blur[i + 2] as f32];
                if let Some(m) = matrice {
                    let e = [c[0] / 255.0, c[1] / 255.0, c[2] / 255.0, 1.0];
                    for k in 0..3 {
                        c[k] = ((m[k * 5] * e[0] + m[k * 5 + 1] * e[1] + m[k * 5 + 2] * e[2] + m[k * 5 + 3] * e[3] + m[k * 5 + 4]).clamp(0.0, 1.0)) * 255.0;
                    }
                } else {
                    let lum = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
                    for v in c.iter_mut() { *v = (lum + (*v - lum) * 1.5).clamp(0.0, 255.0); }
                }
                let (tc, ta) = tint.unwrap_or(([255, 255, 255], 0.22));
                for k in 0..3 { c[k] = c[k] * (1.0 - ta) + tc[k] as f32 * ta; }
                let nx = (fx - cx) / ((x1 - x0) / 2.0).max(1.0);
                let ny = (fy - cy) / ((y1 - y0) / 2.0).max(1.0);
                let rim = (1.0 - depth / (1.6 * s)).clamp(0.0, 1.0);
                let light = ((-nx - ny) * 0.5 + 0.5).clamp(0.0, 1.0) as f32;
                let spec = rim as f32 * (0.25 + 0.55 * (light - 0.5).abs() * 2.0);
                for k in 0..3 { c[k] = c[k] * (1.0 - spec) + 255.0 * spec; }
                let cov = (0.5 - d).clamp(0.0, 1.0) as f32;
                let (ux, uy) = (px, py);
                if ux < 0 || uy < 0 || ux as usize >= self.w || uy as usize >= self.h { continue; }
                if let Some(cl) = self.clip { if ux < cl[0] || uy < cl[1] || ux >= cl[2] || uy >= cl[3] { continue; } }
                let o = (uy as usize * self.w + ux as usize) * 4;
                for k in 0..3 { self.px[o + k] = (self.px[o + k] as f32 * (1.0 - cov) + c[k] * cov) as u8; }
            }
        }
    }
    pub fn poly(&mut self, pts: &[(f64, f64)], c: [u8; 4]) {
        if pts.len() < 3 || c[3] == 0 { return; }
        let s = self.scale as f64;
        let p: Vec<(f64, f64)> = pts.iter().map(|q| (q.0 * s, q.1 * s)).collect();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for q in &p { x0 = x0.min(q.0); y0 = y0.min(q.1); x1 = x1.max(q.0); y1 = y1.max(q.1); }
        let a = c[3] as f32 / 255.0;
        for py in (y0.floor().max(0.0) as i64)..(y1.ceil().min(self.h as f64) as i64) {
            for px in (x0.floor().max(0.0) as i64)..(x1.ceil().min(self.w as f64) as i64) {
                let mut hit = 0;
                for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let (fx, fy) = (px as f64 + ox, py as f64 + oy);
                    let mut inside = false;
                    let mut j = p.len() - 1;
                    for i in 0..p.len() {
                        if (p[i].1 > fy) != (p[j].1 > fy) && fx < (p[j].0 - p[i].0) * (fy - p[i].1) / (p[j].1 - p[i].1) + p[i].0 { inside = !inside; }
                        j = i;
                    }
                    if inside { hit += 1; }
                }
                if hit > 0 { self.blend(px, py, [c[0], c[1], c[2]], a * hit as f32 / 4.0); }
            }
        }
    }
    pub fn polyline(&mut self, pts: &[(f64, f64)], c: [u8; 4], lw: f64) {
        let s = self.scale as f64;
        let half = (lw * s / 2.0).max(0.5);
        let a = c[3] as f32 / 255.0;
        let n = pts.len();
        if n < 2 { return; }
        let segs = if n > 2 { n } else { 1 };
        for i in 0..segs {
            let (p0, p1) = (pts[i], pts[(i + 1) % n]);
            let (ax, ay, bx, by) = (p0.0 * s, p0.1 * s, p1.0 * s, p1.1 * s);
            let (minx, maxx, miny, maxy) = (ax.min(bx) - half - 1.0, ax.max(bx) + half + 1.0, ay.min(by) - half - 1.0, ay.max(by) + half + 1.0);
            let (dx, dy) = (bx - ax, by - ay);
            let l2 = (dx * dx + dy * dy).max(1e-9);
            for py in (miny.floor() as i64)..(maxy.ceil() as i64) {
                for px in (minx.floor() as i64)..(maxx.ceil() as i64) {
                    let (fx, fy) = (px as f64 + 0.5, py as f64 + 0.5);
                    let t = (((fx - ax) * dx + (fy - ay) * dy) / l2).clamp(0.0, 1.0);
                    let d = ((fx - ax - t * dx).powi(2) + (fy - ay - t * dy).powi(2)).sqrt();
                    let cov = (half + 0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 { self.blend(px, py, [c[0], c[1], c[2]], a * cov as f32); }
                }
            }
        }
    }
    pub fn text(&mut self, f: &fontdue::Font, s: &str, x: f64, baseline: f64, size: f32, c: [u8; 3]) {
        self.text_alpha(f, s, x, baseline, size, c, 1.0);
    }

    pub fn text_alpha(&mut self, f: &fontdue::Font, s: &str, x: f64, baseline: f64, size: f32, c: [u8; 3], alpha: f32) {
        if alpha <= 0.0 { return; }
        let sc = self.scale;
        let mut pen = x as f32 * sc;
        for ch in s.chars() {
            let (m, bm) = f.rasterize(ch, size * sc);
            let gx = pen as i64 + m.xmin as i64;
            let gy = (baseline as f32 * sc) as i64 - m.height as i64 - m.ymin as i64;
            for yy in 0..m.height {
                for xx in 0..m.width {
                    let a = bm[yy * m.width + xx] as f32 / 255.0 * alpha;
                    self.blend(gx + xx as i64, gy + yy as i64, c, a);
                }
            }
            pen += m.advance_width;
        }
    }

    pub fn linear_gradient(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, stops: &[[u8; 4]], sx: f64, sy: f64, ex: f64, ey: f64) {
        if w <= 0.0 || h <= 0.0 || stops.is_empty() { return; }
        let s = self.scale as f64;
        let (x0, y0, x1, y1) = (x * s, y * s, (x + w) * s, (y + h) * s);
        let r = (r * s).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        let (dx, dy) = (ex - sx, ey - sy);
        let l2 = dx * dx + dy * dy;
        let last = stops.len() - 1;
        for py in (y0.floor() as i64 - 1)..(y1.ceil() as i64 + 1) {
            for px in (x0.floor() as i64 - 1)..(x1.ceil() as i64 + 1) {
                let (fx, fy) = (px as f64 + 0.5, py as f64 + 0.5);
                let d = Self::sdf_rrect(fx, fy, x0, y0, x1, y1, r);
                let cov = (0.5 - d).clamp(0.0, 1.0) as f32;
                if cov <= 0.0 { continue; }
                let u = ((fx - x0) / (x1 - x0).max(1e-6)).clamp(0.0, 1.0);
                let v = ((fy - y0) / (y1 - y0).max(1e-6)).clamp(0.0, 1.0);
                let t = if l2 > 1e-9 { (((u - sx) * dx + (v - sy) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                let (rgb, a) = if last == 0 {
                    ([stops[0][0], stops[0][1], stops[0][2]], stops[0][3] as f32 / 255.0)
                } else {
                    let pos = t * last as f64;
                    let idx = (pos.floor() as usize).min(last - 1);
                    let f = (pos - idx as f64) as f32;
                    let (a0, a1) = (stops[idx], stops[idx + 1]);
                    let mix = |k: usize| (a0[k] as f32 * (1.0 - f) + a1[k] as f32 * f).round() as u8;
                    ([mix(0), mix(1), mix(2)], (a0[3] as f32 * (1.0 - f) + a1[3] as f32 * f) / 255.0)
                };
                if a > 0.0 { self.blend(px, py, rgb, cov * a); }
            }
        }
    }

    pub fn dessiner_canvas(&mut self, x: f64, y: f64, w: f64, h: f64, r_clip: f64, dessin: &crate::ui::CanvasDessin) {
        if w <= 0.0 || h <= 0.0 || dessin.largeur <= 0.0 || dessin.hauteur <= 0.0 || dessin.ops.is_empty() { return; }
        let s = self.scale as f64;
        let (x0, y0, x1, y1) = (x * s, y * s, (x + w) * s, (y + h) * s);
        let r_clip_px = (r_clip * s).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        let (scx, scy) = (w / dessin.largeur, h / dessin.hauteur);
        let scr = scx.min(scy);
        let px0 = (x0.floor() as i64).clamp(0, self.w as i64);
        let py0 = (y0.floor() as i64).clamp(0, self.h as i64);
        let px1 = (x1.ceil() as i64).clamp(0, self.w as i64);
        let py1 = (y1.ceil() as i64).clamp(0, self.h as i64);
        for op in &dessin.ops {
            let op_a = op.opacite.clamp(0.0, 1.0) as f32;
            if op_a <= 0.0 { continue; }
            let arrets_resolus: Vec<(f64, [u8; 4])> = match &op.remplissage {
                crate::ui::RemplissageCanvas::Couleur(nom) => resoudre_couleur(nom).into_iter().map(|c| (0.0, c)).collect(),
                crate::ui::RemplissageCanvas::Lineaire { arrets, .. } | crate::ui::RemplissageCanvas::Radial { arrets, .. } => {
                    arrets.iter().filter_map(|(t, nom)| resoudre_couleur(nom).map(|c| (*t, c))).collect()
                }
            };
            if arrets_resolus.is_empty() { continue; }
            let (bw, bh) = ((px1 - px0).max(0) as usize, (py1 - py0).max(0) as usize);
            if bw == 0 || bh == 0 { continue; }
            let avec_flou = op.flou > 0.01;
            let mut calque = if avec_flou { vec![0u8; bw * bh * 4] } else { Vec::new() };
            for py in py0..py1 {
                for px in px0..px1 {
                    let (fx, fy) = (px as f64 + 0.5, py as f64 + 0.5);
                    let clip_cov = (0.5 - Self::sdf_rrect(fx, fy, x0, y0, x1, y1, r_clip_px)).clamp(0.0, 1.0) as f32;
                    if clip_cov <= 0.0 { continue; }
                    let lx = (fx - x0) / (s * scx) - op.dx;
                    let ly = (fy - y0) / (s * scy) - op.dy;
                    let forme_cov = match op.forme {
                        crate::ui::FormeCanvas::Rect(rx, ry, rw, rh) => {
                            if rw <= 0.0 || rh <= 0.0 { 0.0 } else { (0.5 - Self::sdf_rrect(lx * s * scx, ly * s * scy, rx * s * scx, ry * s * scy, (rx + rw) * s * scx, (ry + rh) * s * scy, 0.0)).clamp(0.0, 1.0) as f32 }
                        }
                        crate::ui::FormeCanvas::RRect(rx, ry, rw, rh, rr) => {
                            if rw <= 0.0 || rh <= 0.0 { 0.0 } else { (0.5 - Self::sdf_rrect(lx * s * scx, ly * s * scy, rx * s * scx, ry * s * scy, (rx + rw) * s * scx, (ry + rh) * s * scy, rr * s * scr)).clamp(0.0, 1.0) as f32 }
                        }
                        crate::ui::FormeCanvas::Ellipse(rx, ry, rw, rh) => {
                            if rw <= 0.0 || rh <= 0.0 { 0.0 } else {
                                let (ax, ay) = (rw * 0.5, rh * 0.5);
                                let nx = (lx - (rx + ax)) / ax;
                                let ny = (ly - (ry + ay)) / ay;
                                let dist = (nx * nx + ny * ny).sqrt();
                                ((1.0 - dist) * ax.min(ay) * s * scr + 0.5).clamp(0.0, 1.0) as f32
                            }
                        }
                    };
                    if forme_cov <= 0.0 { continue; }
                    let t = match &op.remplissage {
                        crate::ui::RemplissageCanvas::Couleur(_) => 0.0,
                        crate::ui::RemplissageCanvas::Lineaire { sx, sy, ex, ey, .. } => {
                            let (dx, dy) = (ex - sx, ey - sy);
                            let l2 = dx * dx + dy * dy;
                            if l2 > 1e-9 { (((lx - sx) * dx + (ly - sy) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 }
                        }
                        crate::ui::RemplissageCanvas::Radial { cx, cy, r0, r1, .. } => {
                            let d = ((lx - cx).powi(2) + (ly - cy).powi(2)).sqrt();
                            let span = r1 - r0;
                            if span.abs() > 1e-9 { ((d - r0) / span).clamp(0.0, 1.0) } else if d >= *r1 { 1.0 } else { 0.0 }
                        }
                    };
                    let rgba = evaluer_arrets(&arrets_resolus, t);
                    let a = (rgba[3] as f32 / 255.0) * forme_cov * clip_cov * op_a;
                    if a <= 0.0 { continue; }
                    if avec_flou {
                        let o = ((py - py0) as usize * bw + (px - px0) as usize) * 4;
                        for k in 0..3 { calque[o + k] = (rgba[k] as f32 * a).round() as u8; }
                        calque[o + 3] = (a * 255.0).round() as u8;
                    } else {
                        self.blend(px, py, [rgba[0], rgba[1], rgba[2]], a);
                    }
                }
            }
            if avec_flou {
                let r = ((op.flou * s * scr * 0.6).round() as i64).clamp(1, 60);
                Self::flouter_tampon(&mut calque, bw, bh, 4, r);
                for by in 0..bh {
                    for bx in 0..bw {
                        let o = (by * bw + bx) * 4;
                        let a = calque[o + 3] as f32 / 255.0;
                        if a <= 0.0 { continue; }
                        let (px, py) = (px0 + bx as i64, py0 + by as i64);
                        let (fx, fy) = (px as f64 + 0.5, py as f64 + 0.5);
                        let clip_cov = (0.5 - Self::sdf_rrect(fx, fy, x0, y0, x1, y1, r_clip_px)).clamp(0.0, 1.0) as f32;
                        if clip_cov <= 0.0 { continue; }
                        let rgb = [
                            (calque[o] as f32 / a).clamp(0.0, 255.0).round() as u8,
                            (calque[o + 1] as f32 / a).clamp(0.0, 255.0).round() as u8,
                            (calque[o + 2] as f32 / a).clamp(0.0, 255.0).round() as u8,
                        ];
                        self.blend(px, py, rgb, a * clip_cov);
                    }
                }
            }
        }
    }
}

fn evaluer_arrets(arrets: &[(f64, [u8; 4])], t: f64) -> [u8; 4] {
    if arrets.len() == 1 || t <= arrets[0].0 { return arrets[0].1; }
    let dernier = arrets.len() - 1;
    if t >= arrets[dernier].0 { return arrets[dernier].1; }
    for i in 0..dernier {
        let (t0, c0) = arrets[i];
        let (t1, c1) = arrets[i + 1];
        if t <= t1 {
            let f = if (t1 - t0).abs() > 1e-9 { ((t - t0) / (t1 - t0)).clamp(0.0, 1.0) as f32 } else { 0.0 };
            return std::array::from_fn(|k| (c0[k] as f32 * (1.0 - f) + c1[k] as f32 * f).round() as u8);
        }
    }
    arrets[dernier].1
}

pub fn couper_en_lignes(s: &str, largeur: f64, mesure: impl Fn(&str) -> f64) -> Vec<String> {
    let mut lignes = Vec::new();
    for paragraphe in s.split('\n') {
        let mut ligne = String::new();
        for mot in paragraphe.split(' ') {
            let essai = if ligne.is_empty() { mot.to_string() } else { format!("{ligne} {mot}") };
            if mesure(&essai) <= largeur + 0.5 { ligne = essai; continue; }
            if !ligne.is_empty() { lignes.push(std::mem::take(&mut ligne)); }
            for c in mot.chars() {
                ligne.push(c);
                if mesure(&ligne) > largeur + 0.5 && ligne.chars().count() > 1 {
                    ligne.pop();
                    lignes.push(std::mem::replace(&mut ligne, c.to_string()));
                }
            }
        }
        lignes.push(ligne);
    }
    lignes
}

fn limiter_les_lignes(mut lignes: Vec<String>, maximum: usize, largeur: f64, mesure: impl Fn(&str) -> f64) -> Vec<String> {
    if maximum == 0 || lignes.len() <= maximum { return lignes; }
    lignes.truncate(maximum);
    if let Some(derniere) = lignes.last_mut() {
        while !derniere.is_empty() && mesure(&format!("{derniere}…")) > largeur + 0.5 { derniere.pop(); }
        derniere.push('…');
    }
    lignes
}

pub fn partager_la_largeur(voulues: &[f64], disponible: f64) -> Vec<f64> {
    let mut ordre: Vec<usize> = (0..voulues.len()).collect();
    ordre.sort_by(|a, b| voulues[*a].total_cmp(&voulues[*b]));
    let mut reste = disponible.max(0.0);
    let mut accordees = vec![0.0; voulues.len()];
    for (rang, i) in ordre.into_iter().enumerate() {
        accordees[i] = voulues[i].min(reste / (voulues.len() - rang) as f64);
        reste -= accordees[i];
    }
    accordees
}

fn appliquer_modificateur(nom: &str, st: &mut Style) {
    if let Some(style) = nom.strip_prefix("buttonStyle=") {
        st.prominent = style == "prominent";
        st.bordure = style == "bordered";
        st.sans_teinte = style == "plain";
    } else if let Some(style) = nom.strip_prefix("pickerStyle=") {
        st.segmente = style == "segmented";
    } else if let Some(niveau) = nom.strip_prefix("teinte=") {
        st.teinte = match niveau { "secondary" => 1, "tertiary" => 2, "quaternary" => 3, _ => 0 };
    } else if let Some(v) = nom.strip_prefix("alignement=") {
        st.alignement = v.parse().unwrap_or(0);
    } else if let Some(v) = nom.strip_prefix("lignes=") {
        st.lignes = v.parse().unwrap_or(0);
    }
}

pub fn text_width(f: &fontdue::Font, s: &str, size: f32) -> f64 {
    s.chars().map(|c| f.metrics(c, size).advance_width as f64).sum()
}

fn font_style(nodes: &HashMap<u64, Node>, base: &Style, fnode: &Node) -> Style {
    let mut st = base.clone();
    let _ = nodes;
    match fnode.text.as_str() {
        "system" => {
            let v = f64::from_bits(*fnode.aux.first().unwrap_or(&0));
            if v.is_finite() && v > 4.0 && v < 200.0 { st.size = v as f32; }
        }
        "largeTitle" => st.size = 34.0,
        "title" => st.size = 28.0,
        "title2" => st.size = 22.0,
        "title3" => st.size = 20.0,
        "headline" => { st.size = 17.0; st.bold = true; }
        "subheadline" => st.size = 15.0,
        "callout" => st.size = 16.0,
        "footnote" => st.size = 13.0,
        "caption" => st.size = 12.0,
        "caption2" => st.size = 11.0,
        _ => {}
    }
    if fnode.aux.contains(&1) && fnode.text != "system" { st.bold = true; }
    st
}

pub struct Layout<'a> {
    pub fonts: &'a Fonts,
    pub nodes: &'a HashMap<u64, Node>,
    pub values: &'a HashMap<u64, String>,
    pub hits: std::cell::RefCell<Vec<(bool, [f64; 4])>>,
    pub picker_hits: std::cell::RefCell<Vec<(usize, String, [f64; 4])>>,
}

fn tag_de_noeud(n: &N) -> Option<&str> {
    match n {
        N::Mod(m, c) => m.strip_prefix("tag:").or_else(|| tag_de_noeud(c)),
        N::Group(g) if g.len() == 1 => tag_de_noeud(&g[0]),
        N::Font(_, c) | N::Color(_, c) | N::Pad(_, c) | N::Frame(_, c) | N::Size(_, _, c) | N::Ratio(_, c) => tag_de_noeud(c),
        _ => None,
    }
}

impl<'a> Layout<'a> {
    fn leaf_style(&self, n: &Node, st: &Style) -> Style {
        match self.nodes.get(&n.font) { Some(f) if n.font != 0 => font_style(self.nodes, st, f), _ => st.clone() }
    }

    fn lignes_de_texte(&self, texte: &str, largeur: f64, st: &Style) -> Vec<String> {
        let f = if st.bold { &self.fonts.bold } else { &self.fonts.regular };
        let mesure = |s: &str| text_width(f, s, st.size);
        limiter_les_lignes(couper_en_lignes(texte, largeur, mesure), st.lignes, largeur, mesure)
    }

    fn mesurer_une_rangee(&self, enfants: &[&N], largeur: f64, espace: f64, st: &Style) -> Vec<(f64, f64)> {
        let mut tailles: Vec<(f64, f64)> = enfants.iter().map(|k| self.measure(k, largeur, st)).collect();
        let presents = enfants.iter().zip(&tailles).filter(|(k, m)| m.0 > 0.0 || m.1 > 0.0 || is_spacer(k)).count();
        let disponible = largeur - espace * presents.saturating_sub(1) as f64;
        if tailles.iter().map(|m| m.0).sum::<f64>() <= disponible + 0.5 { return tailles; }
        let parts = partager_la_largeur(&tailles.iter().map(|m| m.0).collect::<Vec<_>>(), disponible);
        for ((k, taille), part) in enfants.iter().zip(tailles.iter_mut()).zip(parts) {
            if part + 0.5 < taille.0 { *taille = (part, self.measure(k, part, st).1); }
        }
        tailles
    }

    pub fn measure(&self, n: &N, avail: f64, st: &Style) -> (f64, f64) {
        match n {
            N::Group(g) => self.measure(&N::Stack(true, 8.0, 0, vec![]), avail, st).max_with(g.iter().map(|c| self.measure(c, avail, st))),
            N::Grid(colonnes, sp, ks) => {
                let cellule = largeur_de_cellule(avail, *colonnes, *sp);
                let hauteurs = hauteurs_de_rangees(ks.iter().map(|k| self.measure(k, cellule, st).1), *colonnes);
                if hauteurs.is_empty() { return (0.0, 0.0); }
                (avail, hauteurs.iter().sum::<f64>() + sp * (hauteurs.len() - 1) as f64)
            }
            N::Picker(_, _, ks) => {
                if ks.is_empty() { return (0.0, 0.0); }
                if st.segmente { (avail, 32.0) } else {
                    let s2 = Style { size: 15.0, ..st.clone() };
                    let ms: Vec<(f64, f64)> = ks.iter().map(|k| self.measure(k, avail, &s2)).collect();
                    let w: f64 = ms.iter().map(|m| m.0).sum::<f64>() + 12.0 * (ks.len().saturating_sub(1) as f64);
                    let h = ms.iter().map(|m| m.1).fold(0.0, f64::max);
                    (w.min(avail), h)
                }
            }
            N::ZStack(ks) => ks.iter().map(|k| self.measure(k, avail, st)).fold((0.0, 0.0), |a, m| (f64::max(a.0, m.0), f64::max(a.1, m.1))),
            N::Stack(v, sp, _, ks) => {
                let spacers = ks.iter().filter(|k| is_spacer(k)).count();
                let bruts = if *v { ks.iter().map(|k| self.measure(k, avail, st)).collect() } else { self.mesurer_une_rangee(&ks.iter().collect::<Vec<_>>(), avail, *sp, st) };
                let ms: Vec<(f64, f64)> = bruts.into_iter().filter(|m| m.0 > 0.0 || m.1 > 0.0).collect();
                if ms.is_empty() && spacers == 0 { return (0.0, 0.0); }
                let gap = sp * ((ms.len() + spacers) as f64 - 1.0).max(0.0);
                if *v { (ms.iter().map(|m| m.0).fold(0.0, f64::max), ms.iter().map(|m| m.1).sum::<f64>() + gap) }
                else {
                    let tot = ms.iter().map(|m| m.0).sum::<f64>() + gap;
                    (if spacers > 0 { avail.max(tot) } else { tot }, ms.iter().map(|m| m.1).fold(0.0, f64::max))
                }
            }
            N::Pad(p, c) => { let m = self.measure(c, avail - p[1] - p[3], st); (m.0 + p[1] + p[3], m.1 + p[0] + p[2]) }
            N::Frame(w, c) => { let m = self.measure(c, w.map(|w| w.min(avail)).unwrap_or(avail), st); (w.map(|w| w.min(avail)).unwrap_or(m.0), m.1) }
            N::Size(w, h, c) => { let m = self.measure(c, w.unwrap_or(avail), st); (w.unwrap_or(m.0), h.unwrap_or(m.1)) }
            N::Ratio(r, _) => (avail, avail / r),
            N::Mod(name, c) => {
                if let Some(titre) = name.strip_prefix("navigationTitle=") {
                    if titre.is_empty() || st.a_titre_nav { return self.measure(c, avail, st); }
                    let s2 = Style { a_titre_nav: true, ..st.clone() };
                    let m = self.measure(c, avail, &s2);
                    return (avail, m.1 + 52.0);
                }
                let mut s2 = st.clone();
                appliquer_modificateur(name, &mut s2);
                if name == "button" && s2.prominent { s2.bold = true; }
                let m = self.measure(c, avail, &s2);
                if name == "button" && (s2.prominent || s2.bordure) { (m.0 + 24.0, m.1 + 16.0) } else { m }
            }
            N::Font(f, c) => { let s2 = font_style(self.nodes, st, f); self.measure(c, avail, &s2) }
            N::Color(_, c) => self.measure(c, avail, st),
            N::Leaf(l) => {
                let s2 = self.leaf_style(l, st);
                match l.kind.as_str() {
                    "Text" => {
                        let f = if s2.bold { &self.fonts.bold } else { &self.fonts.regular };
                        let lignes = self.lignes_de_texte(&l.text, avail, &s2);
                        let large = lignes.iter().map(|x| text_width(f, x, s2.size)).fold(0.0, f64::max);
                        (large.min(avail), s2.size as f64 * 1.25 * lignes.len() as f64)
                    }
                    "Image" if l.mods.iter().any(|m| m == "asset") => crate::res::asset_size(&l.text).map(|(w, h)| (w as f64, h as f64)).unwrap_or((0.0, 0.0)),
                    "Image" => (s2.size as f64 * 1.2, s2.size as f64 * 1.2),
                    "Shape" if l.mods.iter().any(|m| m.starts_with("radius:")) => (avail, 12.0),
                    "Shape" => (9.0, 9.0),
                    "Divider" => (avail, 1.0),
                    "TextField" => (avail, 40.0),
                    "Label" => {
                        let f = &self.fonts.regular;
                        (s2.size as f64 * 1.4 + 8.0 + text_width(f, &l.text, s2.size), s2.size as f64 * 1.3)
                    }
                    _ => (0.0, 0.0),
                }
            }
        }
    }

    pub fn draw(&self, cv: &mut Canvas, n: &N, x: f64, y: f64, w: f64, h: f64, st: &Style) {
        match n {
            N::Group(g) if g.len() == 1 => self.draw(cv, &g[0], x, y, w, h, st),
            N::Group(g) => { let mut yy = y; for c in g { let m = self.measure(c, w, st); self.draw(cv, c, x, yy, w, m.1, st); yy += m.1 + 8.0; } }
            N::ZStack(ks) => { for k in ks { self.draw(cv, k, x, y, w, h, st); } }
            N::Grid(colonnes, sp, ks) => {
                let cellule = largeur_de_cellule(w, *colonnes, *sp);
                let hauteurs = hauteurs_de_rangees(ks.iter().map(|k| self.measure(k, cellule, st).1), *colonnes);
                let mut yy = y;
                for (rangee, hauteur) in ks.chunks((*colonnes).max(1)).zip(hauteurs) {
                    for (i, k) in rangee.iter().enumerate() {
                        self.draw(cv, k, x + i as f64 * (cellule + sp), yy, cellule, hauteur, st);
                    }
                    yy += hauteur + sp;
                }
            }
            N::Picker(id, sel, ks) => {
                if ks.is_empty() { return; }
                let n = ks.len() as f64;
                let tags: Vec<String> = ks.iter().enumerate().map(|(i, k)| tag_de_noeud(k).map(|t| t.to_string()).unwrap_or_else(|| format!("{i:02x}"))).collect();
                let sel_idx = if sel.is_empty() { 0 } else { tags.iter().position(|t| t == sel).unwrap_or(0) };
                if st.segmente {
                    cv.rrect(x, y, w, h, 8.0, [233, 233, 235], true, 0.0);
                    let cell_w = (w - 4.0) / n;
                    cv.rrect(x + 2.0 + sel_idx as f64 * cell_w, y + 2.0, cell_w, (h - 4.0).max(1.0), 6.5, [255, 255, 255], true, 0.0);
                    for (i, k) in ks.iter().enumerate() {
                        let sx = x + 2.0 + i as f64 * cell_w;
                        self.picker_hits.borrow_mut().push((*id, tags[i].clone(), [sx, y, cell_w, h]));
                        let s2 = Style { size: 13.0, bold: i == sel_idx, accent: false, ..st.clone() };
                        let m = self.measure(k, cell_w - 8.0, &s2);
                        let cx = sx + ((cell_w - m.0) / 2.0).max(0.0);
                        let cy = y + ((h - m.1) / 2.0).max(0.0);
                        self.draw(cv, k, cx, cy, m.0.min(cell_w - 8.0), m.1, &s2);
                    }
                } else {
                    let s2 = Style { size: 15.0, ..st.clone() };
                    let cell_w = w / n;
                    for (i, k) in ks.iter().enumerate() {
                        let sx = x + i as f64 * cell_w;
                        self.picker_hits.borrow_mut().push((*id, tags[i].clone(), [sx, y, cell_w, h]));
                        let m = self.measure(k, cell_w, &s2);
                        self.draw(cv, k, sx, y + ((h - m.1) / 2.0).max(0.0), m.0, m.1, &s2);
                    }
                }
            }
            N::Stack(v, sp, al, ks) => {
                let bruts = if *v { ks.iter().map(|k| self.measure(k, w, st)).collect() } else { self.mesurer_une_rangee(&ks.iter().collect::<Vec<_>>(), w, *sp, st) };
                let ms: Vec<(&N, (f64, f64))> = ks.iter().zip(bruts).filter(|m| m.1 .0 > 0.0 || m.1 .1 > 0.0 || is_spacer(m.0)).collect();
                let spacers = ms.iter().filter(|m| is_spacer(m.0)).count();
                if *v {
                    let mut yy = y;
                    for (k, m) in ms {
                        if is_spacer(k) { continue; }
                        let cw = m.0.min(w);
                        let cx = match al { 1 => x, 2 => x + w - cw, _ => x + (w - cw) / 2.0 };
                        self.draw(cv, k, cx, yy, cw, m.1, st);
                        yy += m.1 + sp;
                    }
                } else {
                    let used: f64 = ms.iter().filter(|m| !is_spacer(m.0)).map(|m| m.1 .0).sum::<f64>() + sp * (ms.len() as f64 - 1.0).max(0.0);
                    let free = if spacers > 0 { ((w - used) / spacers as f64).max(0.0) } else { 0.0 };
                    let mut xx = if spacers > 0 || used > w { x } else { x + (w - used) / 2.0 };
                    for (k, m) in ms {
                        if is_spacer(k) { xx += free + sp; continue; }
                        self.draw(cv, k, xx, y + (h - m.1) / 2.0, m.0, m.1, st);
                        xx += m.0 + sp;
                    }
                }
            }
            N::Pad(p, c) => self.draw(cv, c, x + p[1], y + p[0], w - p[1] - p[3], h - p[0] - p[2], st),
            N::Frame(fw, c) => {
                let cw = fw.map(|f| f.min(w)).unwrap_or(w);
                self.draw(cv, c, x + (w - cw) / 2.0, y, cw, h, st)
            }
            N::Ratio(r, c) => {
                let cw = w.min(h * r);
                self.draw(cv, c, x + (w - cw) / 2.0, y, cw, cw / r, st)
            }
            N::Size(fw, fh, c) => {
                let cw = fw.unwrap_or(w);
                let ch = fh.unwrap_or(h);
                let mw = self.measure(c, cw, st).0;
                let cw = if fw.is_none() && mw > cw + 0.5 { mw } else { cw };
                let cx = if cw > w { x } else { x + (w - cw) / 2.0 };
                self.draw(cv, c, cx, y + (h - ch) / 2.0, cw, ch, st)
            }
            N::Mod(name, c) if name.starts_with("navigationTitle=") => {
                let titre = name.strip_prefix("navigationTitle=").unwrap_or("");
                if titre.is_empty() || st.a_titre_nav {
                    self.draw(cv, c, x, y, w, h, st);
                } else {
                    cv.text(&self.fonts.bold, titre, x + 16.0, y + 36.0, 34.0, [0, 0, 0]);
                    let s2 = Style { a_titre_nav: true, ..st.clone() };
                    self.draw(cv, c, x, y + 52.0, w, (h - 52.0).max(0.0), &s2);
                }
            }
            N::Mod(name, c) if name.starts_with("bgColor=") => {
                let spec = name.strip_prefix("bgColor=").unwrap_or("");
                let (cn, r_str) = spec.split_once('|').unwrap_or((spec, "0"));
                let r = r_str.parse::<f64>().unwrap_or(0.0);
                let r_eff = if r > 0.0 { r } else { st.rayon_clip };
                if let Some(rgba) = resoudre_couleur(cn) {
                    cv.rrect_alpha(x, y, w, h, r_eff.min(w.min(h) / 2.0), [rgba[0], rgba[1], rgba[2]], rgba[3] as f32 / 255.0);
                }
                self.draw(cv, c, x, y, w, h, st);
            }
            N::Mod(name, c) if name.starts_with("bgMat=") => {
                let spec = name.strip_prefix("bgMat=").unwrap_or("");
                let (mat, r_str) = spec.split_once('|').unwrap_or((spec, "0"));
                let r = r_str.parse::<f64>().unwrap_or(0.0);
                let r_eff = (if r > 0.0 { r } else { st.rayon_clip }).min(w.min(h) / 2.0);
                let (flou, alpha) = match mat {
                    "ultraThin" => (10.0, 0.55),
                    "thin" => (14.0, 0.68),
                    "bar" => (18.0, 0.80),
                    _ => (16.0, 0.75),
                };
                cv.flou_arriere_plan(x, y, w, h, r_eff, flou, Some(1.15), Some(([242, 242, 247], alpha)), None);
                self.draw(cv, c, x, y, w, h, st);
            }
            N::Mod(name, c) if name.starts_with("glassEffect=") => {
                let r = name.strip_prefix("glassEffect=").and_then(|v| v.parse::<f64>().ok()).unwrap_or(16.0);
                let r_eff = r.min(w.min(h) / 2.0);
                cv.glass(x, y, w, h, r_eff, None);
                self.draw(cv, c, x, y, w, h, st);
            }
            N::Mod(name, c) if name.starts_with("offset=") => {
                let spec = name.strip_prefix("offset=").unwrap_or("");
                let (dx, dy) = spec.split_once(',').map(|(a, b)| (a.parse::<f64>().unwrap_or(0.0), b.parse::<f64>().unwrap_or(0.0))).unwrap_or((0.0, 0.0));
                self.draw(cv, c, x + dx, y + dy, w, h, st);
            }
            N::Mod(name, c) if name.starts_with("opacity=") => {
                let a = name.strip_prefix("opacity=").and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0).clamp(0.0, 1.0);
                if a <= 0.001 {
                    return;
                } else if a >= 0.999 {
                    self.draw(cv, c, x, y, w, h, st);
                } else {
                    let mut calque = Canvas { w: cv.w, h: cv.h, px: cv.px.clone(), scale: cv.scale, clip: cv.clip };
                    self.draw(&mut calque, c, x, y, w, h, st);
                    for (dst, src) in cv.px.chunks_exact_mut(4).zip(calque.px.chunks_exact(4)) {
                        for k in 0..3 {
                            dst[k] = (dst[k] as f32 * (1.0 - a) + src[k] as f32 * a) as u8;
                        }
                    }
                }
            }
            N::Mod(name, c) if name.starts_with("scale=") => {
                let spec = name.strip_prefix("scale=").unwrap_or("");
                let (sx, sy) = spec.split_once(',').map(|(a, b)| (a.parse::<f64>().unwrap_or(1.0), b.parse::<f64>().unwrap_or(1.0))).unwrap_or((1.0, 1.0));
                let (sw, sh) = (w * sx, h * sy);
                self.draw(cv, c, x + (w - sw) / 2.0, y + (h - sh) / 2.0, sw, sh, st);
            }
            N::Mod(name, c) if name.starts_with("clip=") || name.contains("_ClipEffect") => {
                let r_clip = name.strip_prefix("clip=").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
                let s = cv.scale as f64;
                let rect = [(x * s).floor() as i64, (y * s).floor() as i64, ((x + w) * s).ceil() as i64, ((y + h) * s).ceil() as i64];
                let prev = cv.clip;
                cv.clip = Some(match prev { Some(p) => [p[0].max(rect[0]), p[1].max(rect[1]), p[2].min(rect[2]), p[3].min(rect[3])], None => rect });
                let mut s2 = st.clone();
                if r_clip > 0.0 { s2.rayon_clip = r_clip; }
                self.draw(cv, c, x, y, w, h, &s2);
                cv.clip = prev;
            }
            N::Mod(name, c) => {
                let mut s2 = st.clone();
                appliquer_modificateur(name, &mut s2);
                if name == "button" { self.hits.borrow_mut().push((true, [x, y, w, h])); }
                if name == "button" && s2.prominent {
                    cv.rrect(x, y, w, h, 10.0, [0, 122, 255], true, 0.0);
                    let inner = Style { bold: true, accent: false, ..s2.clone() };
                    self.draw(cv, c, x + 12.0, y + 8.0, w - 24.0, h - 16.0, &inner);
                } else if name == "button" && s2.bordure {
                    cv.rrect(x, y, w, h, 10.0, [233, 233, 235], true, 0.0);
                    let inner = Style { accent: true, ..s2.clone() };
                    self.draw(cv, c, x + 12.0, y + 8.0, w - 24.0, h - 16.0, &inner);
                } else if name == "button" {
                    let inner = Style { accent: !s2.sans_teinte, ..s2.clone() };
                    self.draw(cv, c, x, y, w, h, &inner);
                } else { self.draw(cv, c, x, y, w, h, &s2) }
            }
            N::Font(f, c) => { let s2 = font_style(self.nodes, st, f); self.draw(cv, c, x, y, w, h, &s2) }
            N::Color(nom, c) => {
                let mut s2 = st.clone();
                if let Some(rgba) = resoudre_couleur(nom) {
                    s2.couleur = Some(rgba);
                    s2.accent = false;
                }
                self.draw(cv, c, x, y, w, h, &s2);
            }
            N::Leaf(l) => {
                let s2 = self.leaf_style(l, st);
                let f = if s2.bold { &self.fonts.bold } else { &self.fonts.regular };
                let col_feuille = couleur_de_feuille(l, &s2, st);
                let col = [col_feuille[0], col_feuille[1], col_feuille[2]];
                let alpha_feuille = col_feuille[3] as f32 / 255.0;
                match l.kind.as_str() {
                    "Text" => {
                        let lignes = self.lignes_de_texte(&l.text, w, &s2);
                        let larges: Vec<f64> = lignes.iter().map(|x| text_width(f, x, s2.size)).collect();
                        let bloc = larges.iter().copied().fold(0.0, f64::max);
                        let gauche = x + ((w - bloc) / 2.0).max(0.0);
                        for (i, (ligne, large)) in lignes.iter().zip(larges).enumerate() {
                            let tx = gauche + match s2.alignement { 1 => (bloc - large) / 2.0, 2 => bloc - large, _ => 0.0 };
                            cv.text_alpha(f, ligne, tx, y + s2.size as f64 * (1.0 + 1.25 * i as f64), s2.size, col, alpha_feuille);
                        }
                    }
                    "Image" if l.mods.iter().any(|m| m == "asset") => {
                        let k = cv.scale as f64;
                        if let Some(p) = crate::res::asset(&l.text, (w.max(h) * k).ceil() as u32) {
                            let (iw, ih) = (p.width as f64 / k, p.height as f64 / k);
                            let teinte = if s2.couleur.is_some() || s2.teinte > 0 { Some(col) } else { None };
                            cv.blit(&p, x + (w - iw) / 2.0, y + (h - ih) / 2.0, teinte);
                        }
                    }
                    "Image" => {
                        let k = cv.scale as f64;
                        let side = s2.size as f64 * 1.2;
                        if let Some(p) = crate::res::symbol(&l.text, (side * k).ceil() as u32) {
                            let (iw, ih) = (p.width as f64 / k, p.height as f64 / k);
                            cv.blit(&p, x + (w - iw) / 2.0, y + (h - ih) / 2.0, Some(col));
                        }
                    }
                    "Shape" => {
                        let rgba = if l.text.is_empty() {
                            s2.couleur.unwrap_or([142, 142, 147, 255])
                        } else {
                            crate::uikit::named_color(&l.text)
                        };
                        let c = [rgba[0], rgba[1], rgba[2]];
                        let alpha = rgba[3] as f32 / 255.0;
                        let radius = l.mods.iter().find_map(|m| m.strip_prefix("radius:").and_then(|v| v.parse::<f64>().ok()));
                        match radius {
                            Some(r) => cv.rrect_alpha(x, y, w, h, r.min(w.min(h) / 2.0), c, alpha),
                            None => cv.rrect_alpha(x, y, 9.0, 9.0, 4.5, c, alpha),
                        }
                    }
                    "LinearGradient" => {
                        let stops: Vec<[u8; 4]> = l.text.split('|').filter(|s| !s.is_empty()).filter_map(resoudre_couleur).collect();
                        let pts: Vec<f64> = l.mods.iter().find_map(|m| m.strip_prefix("pts:")).map(|s| s.split(',').filter_map(|v| v.parse().ok()).collect()).unwrap_or_default();
                        let (sx, sy, ex, ey) = if pts.len() == 4 { (pts[0], pts[1], pts[2], pts[3]) } else { (0.0, 0.0, 1.0, 1.0) };
                        cv.linear_gradient(x, y, w, h, st.rayon_clip, &stops, sx, sy, ex, ey);
                    }
                    "Canvas" => {
                        if let Some(dessin) = &l.canvas {
                            cv.dessiner_canvas(x, y, w, h, st.rayon_clip, dessin);
                        }
                    }
                    "Divider" => {
                        cv.rrect_alpha(x, y, w, 1.0, 0.0, [60, 60, 67], 0.22);
                    }
                    "TextField" => {
                        self.hits.borrow_mut().push((false, [x, y, w, h]));
                        cv.rrect(x, y, w, h, 8.0, [200, 200, 205], false, 1.0);
                        let val = if l.value.is_empty() { self.values.get(&n_key(l)).cloned().unwrap_or_default() } else { l.value.clone() };
                        let (txt, c) = if val.is_empty() { (l.text.clone(), [150, 150, 155]) } else { (val, [0, 0, 0]) };
                        cv.text(&self.fonts.regular, &txt, x + 10.0, y + 26.0, 17.0, c);
                    }
                    "Label" => {
                        let is = s2.size as f64 * 1.3;
                        let c2 = if s2.couleur.is_some() { col } else if s2.prominent && st.prominent { [255, 255, 255] } else { [0, 122, 255] };
                        if let Some(name) = l.mods.iter().find_map(|m| m.strip_prefix("icone:")) {
                            let k = cv.scale as f64;
                            if let Some(p) = crate::res::symbol(name, (is * k).ceil() as u32) {
                                let (iw, ih) = (p.width as f64 / k, p.height as f64 / k);
                                cv.blit(&p, x + (is - iw) / 2.0, y + (s2.size as f64 * 1.3 - ih) / 2.0, Some(c2));
                            }
                        }
                        cv.text_alpha(f, &l.text, x + is + 8.0, y + s2.size as f64 * 1.0, s2.size, c2, alpha_feuille);
                    }
                    _ => {}
                }
                let _ = h;
            }
        }
    }
}

fn resoudre_couleur(nom: &str) -> Option<[u8; 4]> {
    if nom.is_empty() { return None; }
    Some(crate::uikit::named_color(nom))
}

fn couleur_de_feuille(l: &Node, s2: &Style, st: &Style) -> [u8; 4] {
    for m in l.mods.iter().rev() {
        if let Some(cn) = m.strip_prefix("couleur:") {
            if let Some(rgba) = resoudre_couleur(cn) { return rgba; }
        }
        if let Some(niv) = m.strip_prefix("teinte:") {
            let rgb = match niv { "secondary" => [138, 138, 142], "tertiary" => [197, 197, 199], "quaternary" => [220, 220, 221], _ => [0, 0, 0] };
            return [rgb[0], rgb[1], rgb[2], 255];
        }
    }
    if let Some(rgba) = s2.couleur { return rgba; }
    if s2.prominent && st.prominent && !s2.accent { return [255, 255, 255, 255]; }
    if s2.accent { return [0, 122, 255, 255]; }
    let rgb = [[0, 0, 0], [138, 138, 142], [197, 197, 199], [220, 220, 221]][s2.teinte.min(3) as usize];
    [rgb[0], rgb[1], rgb[2], 255]
}

fn n_key(l: &Node) -> u64 {
    l.aux.get(1).copied().unwrap_or(0) ^ l.aux.first().copied().unwrap_or(0).rotate_left(17)
}

trait MaxWith { fn max_with(self, it: impl Iterator<Item = (f64, f64)>) -> (f64, f64); }
impl MaxWith for (f64, f64) {
    fn max_with(self, it: impl Iterator<Item = (f64, f64)>) -> (f64, f64) {
        let mut w = 0.0f64;
        let mut h = 0.0;
        let mut n = 0;
        for m in it { w = w.max(m.0); h += m.1; n += 1; }
        if n > 1 { h += 8.0 * (n as f64 - 1.0); }
        (w, h)
    }
}

pub fn zones_onglets(n: usize, w: usize, h: usize) -> Vec<[f64; 4]> {
    let (hauteur, marge, bas) = (62.0, 21.0, 25.0);
    let largeur = (w as f64 - 2.0 * marge) / n.max(1) as f64;
    (0..n).map(|i| [marge + largeur * i as f64, h as f64 - hauteur - bas, largeur, hauteur]).collect()
}

pub fn render(items: &[(usize, UiItem)], nodes: &HashMap<u64, Node>, values: &HashMap<u64, String>, w: usize, h: usize, scale: f32) -> Option<Canvas> {
    render_hits(items, nodes, values, w, h, scale).map(|r| r.0)
}

type RenduComplet = (Canvas, Vec<(bool, [f64; 4])>, Vec<(usize, String, [f64; 4])>);

fn render_interne(items: &[(usize, UiItem)], nodes: &HashMap<u64, Node>, values: &HashMap<u64, String>, w: usize, h: usize, scale: f32) -> Option<RenduComplet> {
    static CACHE: std::sync::OnceLock<Option<Fonts>> = std::sync::OnceLock::new();
    let fonts = CACHE.get_or_init(Fonts::load).as_ref()?;
    let tabs: Vec<(String, String)> = items.iter().find_map(|(_, it)| match it {
        UiItem::Leaf(n) if n.kind == "TabBar" => Some(n.mods.iter().filter_map(|m| m.split_once('|').map(|(t, i)| (t.to_string(), i.to_string()))).collect()),
        _ => None,
    }).unwrap_or_default();
    let body: Vec<(usize, UiItem)> = items.iter().filter(|(_, it)| !matches!(it, UiItem::Leaf(n) if n.kind == "TabBar")).cloned().collect();
    let tree = build(&body);
    let lay = Layout { fonts, nodes, values, hits: Default::default(), picker_hits: Default::default() };
    let mut cv = Canvas::new((w as f32 * scale) as usize, (h as f32 * scale) as usize, scale);
    let st = Style { size: 17.0, ..Default::default() };
    if let Some(pad) = items.iter().find_map(|(_, it)| match it { UiItem::Leaf(n) if n.kind == "PadSurface" => Some(n.pad.clone()), _ => None }) {
        for op in &pad {
            match op {
                crate::uikit::Op::Fill(pts, c) => cv.poly(pts, *c),
                crate::uikit::Op::Stroke(pts, c, lw) => cv.polyline(pts, *c, *lw),
                crate::uikit::Op::Text(t, x, y, sz, c) => cv.text(&fonts.regular, t, *x, *y + *sz as f64, *sz as f32, [c[0], c[1], c[2]]),
            }
        }
    }
    let m = lay.measure(&tree, w as f64, &st);
    let marges = if w < h { crate::profil::actif().marges_sures } else { [0.0; 4] };
    let y = if tabs.is_empty() { marges[0] + ((h as f64 - marges[0] - marges[2] - m.1) / 2.0).max(0.0) } else { marges[0] };
    lay.draw(&mut cv, &tree, 0.0, y, w as f64, m.1, &st);
    if !tabs.is_empty() {
        let zones = zones_onglets(tabs.len(), w, h);
        let [inset, top, slot, bar_h] = zones[0];
        let bar_w = slot * tabs.len() as f64;
        let choisi = items.iter().find_map(|(_, it)| match it { UiItem::Leaf(n) if n.kind == "TabBar" => n.value.parse::<usize>().ok(), _ => None }).unwrap_or(0).min(tabs.len() - 1);
        cv.glass(inset, top, bar_w, bar_h, bar_h / 2.0, None);
        let k = cv.scale as f64;
        cv.rrect_alpha(zones[choisi][0] + 4.0, top + 4.0, slot - 8.0, bar_h - 8.0, (bar_h - 8.0) / 2.0, [120, 120, 128], 0.16);
        for (i, (title, icon)) in tabs.iter().enumerate() {
            let cx = inset + slot * (i as f64 + 0.5);
            let c = if i == choisi { [0, 122, 255] } else { [60, 60, 67] };
            if let Some(p) = crate::res::symbol(icon, (24.0 * k).ceil() as u32) {
                let (iw, ih) = (p.width as f64 / k, p.height as f64 / k);
                cv.blit(&p, cx - iw / 2.0, top + 10.0 + (24.0 - ih) / 2.0, Some(c));
            }
            let tw = text_width(&fonts.regular, title, 10.0);
            cv.text(&fonts.regular, title, cx - tw / 2.0, top + 46.0, 10.0, c);
        }
    }
    let hits = lay.hits.borrow().clone();
    let picker_hits = lay.picker_hits.borrow().clone();
    Some((cv, hits, picker_hits))
}

pub fn render_hits(items: &[(usize, UiItem)], nodes: &HashMap<u64, Node>, values: &HashMap<u64, String>, w: usize, h: usize, scale: f32) -> Option<(Canvas, Vec<(bool, [f64; 4])>)> {
    render_interne(items, nodes, values, w, h, scale).map(|(cv, hits, _)| (cv, hits))
}

pub fn zone_picker_touchee(items: &[(usize, UiItem)], nodes: &HashMap<u64, Node>, values: &HashMap<u64, String>, w: usize, h: usize, mx: f64, my: f64) -> Option<(usize, String)> {
    let (_, _, pickers) = render_interne(items, nodes, values, w, h, 1.0)?;
    pickers.into_iter().find_map(|(id, tag, [x, y, rw, rh])| {
        if mx >= x && mx <= x + rw && my >= y && my <= y + rh { Some((id, tag)) } else { None }
    })
}

pub fn save_png(cv: &Canvas, path: &str) -> std::io::Result<()> {
    let f = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), cv.w as u32, cv.h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header().map_err(std::io::Error::other)?;
    let mut data = vec![0u8; cv.w * cv.h * 4];
    for i in 0..cv.w * cv.h {
        data[i * 4..i * 4 + 3].copy_from_slice(&cv.px[i * 4..i * 4 + 3]);
        data[i * 4 + 3] = 255;
    }
    wr.write_image_data(&data).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tinted_blit_uses_the_mask_alpha_and_the_given_color() {
        let mut cv = Canvas::new(4, 4, 1.0);
        let mask = crate::car::Pixels { width: 2, height: 2, rgba: vec![0, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255] };
        cv.blit(&mask, 1.0, 1.0, Some([10, 20, 30]));
        assert_eq!(&cv.px[(1 * 4 + 1) * 4..(1 * 4 + 1) * 4 + 3], &[10, 20, 30]);
        assert_eq!(&cv.px[(1 * 4 + 2) * 4..(1 * 4 + 2) * 4 + 3], &[255, 255, 255]);
        assert_eq!(&cv.px[(2 * 4 + 2) * 4..(2 * 4 + 2) * 4 + 3], &[10, 20, 30]);
    }

    #[test]
    fn la_matrice_de_couleur_recolore_la_source_sans_toucher_le_vide() {
        let mut fond = Canvas::new(2, 1, 1.0);
        let mut source = Canvas::new(2, 1, 1.0);
        source.px.copy_from_slice(&[255, 255, 255, 255, 0, 0, 0, 0]);
        let mut noircir = [0f32; 20];
        noircir[18] = 1.0;
        fond.poser_avec_matrice(&source, &noircir);
        assert_eq!(pixel(&fond, 0, 0), [0, 0, 0]);
        assert_eq!(pixel(&fond, 1, 0), [255, 255, 255]);
    }

    #[test]
    fn glass_blurs_the_backdrop_and_leaves_the_outside_untouched() {
        let mut cv = Canvas::new(120, 120, 1.0);
        for y in 0..120 { for x in 0..60 { let i = (y * 120 + x) * 4; cv.px[i..i + 3].copy_from_slice(&[0, 0, 0]); } }
        cv.glass(30.0, 40.0, 60.0, 40.0, 20.0, None);
        let inside = pixel(&cv, 58, 60);
        assert!(inside[0] > 60 && inside[0] < 230, "{inside:?}");
        assert_eq!(pixel(&cv, 5, 5), [0, 0, 0]);
        assert_eq!(pixel(&cv, 110, 5), [255, 255, 255]);
    }

    fn shape() -> UiItem {
        UiItem::Leaf(Node { kind: "Shape".into(), mods: vec!["radius:0".into()], ..Default::default() })
    }

    fn pixel(cv: &Canvas, x: usize, y: usize) -> [u8; 3] {
        let i = (y * cv.w + x) * 4;
        [cv.px[i], cv.px[i + 1], cv.px[i + 2]]
    }

    #[test]
    fn les_zones_d_onglets_se_partagent_la_barre_sans_se_chevaucher() {
        let zones = zones_onglets(5, 414, 896);
        assert_eq!(zones.len(), 5);
        assert_eq!(zones[0][0], 21.0);
        assert!((zones[4][0] + zones[4][2] - 393.0).abs() < 1e-9);
        assert!(zones.windows(2).all(|z| (z[0][0] + z[0][2] - z[1][0]).abs() < 1e-9));
    }

    #[test]
    fn une_grille_partage_la_largeur_et_empile_les_rangees() {
        assert_eq!(largeur_de_cellule(212.0, 2, 12.0), 100.0);
        assert_eq!(hauteurs_de_rangees([10.0, 30.0, 20.0].into_iter(), 2), vec![30.0, 20.0]);
        assert!(hauteurs_de_rangees(std::iter::empty(), 2).is_empty());
    }

    #[test]
    fn un_ratio_fixe_la_hauteur_d_apres_la_largeur() {
        let items = vec![(0, UiItem::Ratio(2.0)), (1, shape())];
        let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 100, 200, 1.0).expect("fonts");
        let filled = (0..cv.h).filter(|y| pixel(&cv, 50, *y) != [255, 255, 255]).count();
        assert_eq!(filled, 50);
    }

    #[test]
    fn un_style_hierarchique_voile_la_forme() {
        let forme = |style: &str| UiItem::Leaf(Node { kind: "Shape".into(), text: style.into(), mods: vec!["radius:0".into()], ..Default::default() });
        let gris = |style: &str| {
            let items = vec![(0, UiItem::Size(Some(40.0), Some(30.0))), (1, forme(style))];
            let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 100, 100, 1.0).expect("fonts");
            pixel(&cv, 50, 50)[0]
        };
        assert!(gris("quaternary") > gris("tertiary"));
        assert!(gris("tertiary") > gris("secondary"));
        assert!(gris("secondary") > gris("primary"));
    }

    #[test]
    fn un_divider_trace_une_ligne_horizontale_fine() {
        let items = vec![(0, UiItem::Leaf(Node { kind: "Divider".into(), ..Default::default() }))];
        let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 100, 40, 1.0).expect("fonts");
        let lignes: usize = (0..cv.h).filter(|y| pixel(&cv, 50, *y) != [255, 255, 255]).count();
        assert!((1..=2).contains(&lignes));
    }

    #[test]
    fn une_forme_coloree_respecte_rvb_et_opacite() {
        let forme = |c: &str| vec![
            (0, UiItem::Size(Some(40.0), Some(40.0))),
            (1, UiItem::Leaf(Node { kind: "Shape".into(), text: c.into(), mods: vec!["radius:0".into()], ..Default::default() })),
        ];
        let (cv_rgb, _) = render_hits(&forme("rgb:255,0,0,1.000"), &HashMap::new(), &HashMap::new(), 80, 80, 1.0).expect("fonts");
        assert_eq!(pixel(&cv_rgb, 40, 40), [255, 0, 0]);
        let (cv_a, _) = render_hits(&forme("@0.120"), &HashMap::new(), &HashMap::new(), 80, 80, 1.0).expect("fonts");
        let p = pixel(&cv_a, 40, 40);
        assert!(p[0] > 200 && p[0] < 255 && p[0] == p[1] && p[2] >= p[0]);
    }

    #[test]
    fn un_bouton_a_titre_dessine_son_titre() {
        let bouton = Node { kind: "Button".into(), text: "Valider".into(), ..Default::default() };
        let arbre = build(&[(0, UiItem::Leaf(bouton))]);
        assert!(matches!(&arbre, N::Mod(nom, c) if nom == "button" && matches!(&**c, N::Leaf(l) if l.kind == "Text" && l.text == "Valider")));
    }

    #[test]
    fn un_texte_trop_long_passe_a_la_ligne() {
        let mesure = |s: &str| s.chars().count() as f64;
        assert_eq!(couper_en_lignes("un deux trois", 7.0, mesure), ["un deux", "trois"]);
        assert_eq!(couper_en_lignes("abcdef", 4.0, mesure), ["abcd", "ef"]);
        assert_eq!(limiter_les_lignes(vec!["abcd".into(), "ef".into()], 1, 4.0, mesure), ["abc…"]);
    }

    #[test]
    fn une_rangee_trop_large_laisse_les_petits_entiers() {
        assert_eq!(partager_la_largeur(&[400.0, 20.0], 100.0), [80.0, 20.0]);
    }

    #[test]
    fn a_spacer_pushes_the_trailing_view_to_the_far_edge() {
        let items = vec![
            (0, UiItem::Stack("HStack".into(), 0.0)),
            (1, UiItem::Size(Some(20.0), Some(20.0))),
            (2, shape()),
            (1, UiItem::Leaf(Node { kind: "Spacer".into(), ..Default::default() })),
            (1, UiItem::Size(Some(20.0), Some(20.0))),
            (2, shape()),
        ];
        let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 200, 100, 1.0).expect("fonts");
        let y = 50;
        assert_ne!(pixel(&cv, 5, y), [255, 255, 255]);
        assert_eq!(pixel(&cv, 100, y), [255, 255, 255]);
        assert_ne!(pixel(&cv, 195, y), [255, 255, 255]);
    }

    #[test]
    fn a_fixed_frame_gives_a_shape_its_size() {
        let items = vec![(0, UiItem::Size(Some(40.0), Some(30.0))), (1, shape())];
        let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 200, 100, 1.0).expect("fonts");
        let filled = (0..cv.h).filter(|y| pixel(&cv, 100, *y) != [255, 255, 255]).count();
        assert_eq!(filled, 30);
    }

    #[test]
    fn a_zstack_overlays_its_children_in_the_same_box() {
        let items = vec![
            (0, UiItem::Size(Some(40.0), Some(30.0))),
            (1, UiItem::Stack("ZStack".into(), 0.0)),
            (2, shape()),
            (2, shape()),
        ];
        let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 200, 100, 1.0).expect("fonts");
        let filled = (0..cv.h).filter(|y| pixel(&cv, 100, *y) != [255, 255, 255]).count();
        assert_eq!(filled, 30);
    }

    #[test]
    fn fontconfig_resolves_a_class_name_when_the_family_is_absent() {
        if std::process::Command::new("fc-match").arg("--version").output().is_err() { return; }
        let file = fontconfig_match("Family That Does Not Exist,sans-serif", &[]).expect("fontconfig fallback");
        assert!(file.is_file());
    }

    #[test]
    fn le_flou_arriere_plan_floute_et_teinte_sans_debordre() {
        let mut cv = Canvas::new(80, 80, 1.0);
        for y in 0..80 { for x in 0..40 { let i = (y * 80 + x) * 4; cv.px[i..i + 3].copy_from_slice(&[0, 0, 0]); } }
        cv.flou_arriere_plan(20.0, 20.0, 40.0, 40.0, 8.0, 10.0, Some(1.0), Some(([255, 255, 255], 0.2)), None);
        let dedans = pixel(&cv, 39, 40);
        assert!(dedans[0] > 40 && dedans[0] < 230, "{dedans:?}");
        assert_eq!(pixel(&cv, 5, 5), [0, 0, 0]);
        assert_eq!(pixel(&cv, 75, 5), [255, 255, 255]);
    }

    #[test]
    fn le_verre_avec_matrice_applique_la_transformation_couleur() {
        let mut cv = Canvas::new(80, 80, 1.0);
        for y in 0..80 { for x in 0..80 { let i = (y * 80 + x) * 4; cv.px[i..i + 3].copy_from_slice(&[100, 100, 100]); } }
        let mut rouge = [0f32; 20];
        rouge[4] = 1.0;
        rouge[18] = 1.0;
        cv.glass_avec_matrice(10.0, 10.0, 60.0, 60.0, 10.0, Some(([0, 0, 0], 0.0)), Some(&rouge));
        let centre = pixel(&cv, 40, 40);
        assert!(centre[0] > 200 && centre[1] < 30 && centre[2] < 30, "{centre:?}");
    }

    #[test]
    fn le_flou_en_place_et_la_composition_adoucissent_un_calque() {
        let mut fond = Canvas::new(40, 40, 1.0);
        let mut calque = Canvas { w: 40, h: 40, px: vec![0; 40 * 40 * 4], scale: 1.0, clip: None };
        for y in 15..25 { for x in 15..25 { let i = (y * 40 + x) * 4; calque.px[i..i + 4].copy_from_slice(&[0, 0, 0, 255]); } }
        calque.flouter_en_place(4.0);
        fond.composer_sur(&calque);
        let bord = pixel(&fond, 13, 20);
        assert!(bord[0] < 250 && bord[0] > 50, "{bord:?}");
        assert_eq!(pixel(&fond, 0, 0), [255, 255, 255]);
    }

    #[test]
    fn un_bouton_prominent_mesure_son_libelle_en_gras() {
        let fonts = Fonts::load().expect("fonts");
        let nodes = HashMap::new();
        let values = HashMap::new();
        let lay = Layout { fonts: &fonts, nodes: &nodes, values: &values, hits: Default::default(), picker_hits: Default::default() };
        let items = vec![
            (0, UiItem::Mod("buttonStyle=prominent".into())),
            (1, UiItem::Leaf(Node { kind: "Button".into(), text: "Sign In".into(), ..Default::default() })),
        ];
        let tree = build(&items);
        let st = Style { size: 17.0, alignement: 1, ..Default::default() };
        let m = lay.measure(&tree, 300.0, &st);
        let bold_w = text_width(&fonts.bold, "Sign In", 17.0);
        assert!(m.0 >= bold_w + 24.0 - 0.1, "largeur={} attendu>={}", m.0, bold_w + 24.0);
    }

    #[test]
    fn un_picker_segmente_dispose_ses_segments_en_rangee() {
        let items = vec![
            (0, UiItem::Mod("pickerStyle=segmented".into())),
            (1, UiItem::Stack("Picker".into(), 0.0)),
            (2, UiItem::Leaf(Node { kind: "Text".into(), text: "Un".into(), ..Default::default() })),
            (2, UiItem::Leaf(Node { kind: "Text".into(), text: "Deux".into(), ..Default::default() })),
        ];
        let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 240, 80, 1.0).expect("fonts");
        let y = 40;
        let fond_inactif = pixel(&cv, 220, y);
        assert!(fond_inactif[0] < 245 && fond_inactif[0] > 210, "{fond_inactif:?}");
        let fond_actif = pixel(&cv, 15, y);
        assert_eq!(fond_actif, [255, 255, 255]);
    }

    #[test]
    fn un_picker_segmente_surligne_sa_selection_et_repond_au_toucher() {
        let items = vec![
            (0, UiItem::Mod("pickerStyle=segmented".into())),
            (1, UiItem::Stack("Picker:2:01".into(), 0.0)),
            (2, UiItem::Mod("tag:00".into())),
            (3, UiItem::Leaf(Node { kind: "Text".into(), text: "A".into(), ..Default::default() })),
            (2, UiItem::Mod("tag:01".into())),
            (3, UiItem::Leaf(Node { kind: "Text".into(), text: "B".into(), ..Default::default() })),
        ];
        let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 240, 80, 1.0).expect("fonts");
        let y = 40;
        let gauche = pixel(&cv, 15, y);
        assert!(gauche[0] < 245 && gauche[0] > 210, "{gauche:?}");
        assert_eq!(pixel(&cv, 225, y), [255, 255, 255]);
        assert_eq!(zone_picker_touchee(&items, &HashMap::new(), &HashMap::new(), 240, 80, 40.0, 40.0), Some((2, "00".into())));
        assert_eq!(zone_picker_touchee(&items, &HashMap::new(), &HashMap::new(), 240, 80, 180.0, 40.0), Some((2, "01".into())));
    }

    #[test]
    fn un_titre_de_navigation_se_place_au_dessus_du_contenu() {
        let items = vec![
            (0, UiItem::Mod("navigationTitle=Library".into())),
            (1, UiItem::Leaf(Node { kind: "Shape".into(), text: "red".into(), mods: vec!["radius:0".into()], ..Default::default() })),
        ];
        let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 240, 140, 1.0).expect("fonts");
        let titre_present = (0..65).any(|y| (16..180).any(|x| pixel(&cv, x, y)[0] < 100));
        assert!(titre_present);
        let forme_dessous = (60..140).any(|y| pixel(&cv, 120, y) == [255, 59, 48]);
        assert!(forme_dessous);
    }

    #[test]
    fn une_couleur_explicite_colore_le_texte() {
        let items = vec![
            (0, UiItem::Mod("bgColor=black|0".into())),
            (1, UiItem::Leaf(Node { kind: "Text".into(), text: "HHH".into(), mods: vec!["couleur:white".into()], ..Default::default() })),
        ];
        let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 120, 60, 1.0).expect("fonts");
        let blanc = (0..60).any(|y| (0..120).any(|x| { let p = pixel(&cv, x, y); p[0] > 200 && p[1] > 200 && p[2] > 200 }));
        let noir = (0..60).any(|y| (0..120).any(|x| { let p = pixel(&cv, x, y); p[0] < 20 && p[1] < 20 && p[2] < 20 }));
        assert!(blanc && noir);
    }

    #[test]
    fn un_degrade_lineaire_interpole_ses_couleurs() {
        let items = vec![
            (0, UiItem::Size(Some(100.0), Some(40.0))),
            (1, UiItem::Leaf(Node { kind: "LinearGradient".into(), text: "red|blue".into(), mods: vec!["pts:0,0.5,1,0.5".into()], ..Default::default() })),
        ];
        let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 100, 40, 1.0).expect("fonts");
        let gauche = pixel(&cv, 5, 20);
        let droite = pixel(&cv, 95, 20);
        assert!(gauche[0] > 200 && gauche[2] < 80, "{gauche:?}");
        assert!(droite[2] > 200 && droite[0] < 80, "{droite:?}");
    }

    #[test]
    fn les_fonds_materiau_et_verre_teintent_leur_zone() {
        let items = vec![
            (0, UiItem::Mod("bgMat=thin|8".into())),
            (1, UiItem::Size(Some(80.0), Some(40.0))),
            (2, UiItem::Mod("glassEffect=8".into())),
            (3, UiItem::Leaf(Node { kind: "Text".into(), text: "Ok".into(), ..Default::default() })),
        ];
        let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 120, 80, 1.0).expect("fonts");
        let bord = pixel(&cv, 2, 2);
        let zone = pixel(&cv, 25, 40);
        assert_eq!(bord, [255, 255, 255]);
        assert!(zone != bord, "{zone:?}");
    }

    #[test]
    fn un_canvas_dessine_un_degrade_radial_dans_une_ellipse() {
        let dessin = crate::ui::CanvasDessin {
            largeur: 100.0,
            hauteur: 100.0,
            ops: vec![crate::ui::OpCanvas {
                forme: crate::ui::FormeCanvas::Ellipse(10.0, 10.0, 80.0, 80.0),
                remplissage: crate::ui::RemplissageCanvas::Radial {
                    arrets: vec![(0.0, "red@1.00".into()), (1.0, "red@0.00".into())],
                    cx: 50.0,
                    cy: 50.0,
                    r0: 0.0,
                    r1: 40.0,
                },
                opacite: 1.0,
                flou: 0.0,
                dx: 0.0,
                dy: 0.0,
            }],
        };
        let items = vec![
            (0, UiItem::Size(Some(100.0), Some(100.0))),
            (1, UiItem::Leaf(Node { kind: "Canvas".into(), canvas: Some(dessin), ..Default::default() })),
        ];
        let (cv, _) = render_hits(&items, &HashMap::new(), &HashMap::new(), 100, 100, 1.0).expect("fonts");
        let centre = pixel(&cv, 50, 50);
        let coin = pixel(&cv, 2, 2);
        assert!(centre[0] > 200 && centre[1] < 80, "{centre:?}");
        assert_eq!(coin, [255, 255, 255]);
    }

    #[test]
    fn un_titre_de_navigation_imbrique_nest_pas_duplique() {
        let simple = vec![
            (0, UiItem::Mod("navigationTitle=Podcasts".into())),
            (1, UiItem::Leaf(Node { kind: "Text".into(), text: "Contenu".into(), ..Default::default() })),
        ];
        let imbrique = vec![
            (0, UiItem::Mod("navigationTitle=Podcasts".into())),
            (1, UiItem::Mod("navigationTitle=Podcasts".into())),
            (2, UiItem::Leaf(Node { kind: "Text".into(), text: "Contenu".into(), ..Default::default() })),
        ];
        let c1 = render(&simple, &HashMap::new(), &HashMap::new(), 240, 200, 1.0).expect("fonts");
        let c2 = render(&imbrique, &HashMap::new(), &HashMap::new(), 240, 200, 1.0).expect("fonts");
        assert_eq!(c1.px, c2.px);
    }

    #[test]
    fn les_effets_offset_et_opacity_produisent_des_images_intermediaires_visibles() {
        let cadre = |dx: f64, alpha: f64| vec![
            (0, UiItem::Mod("clip=0".into())),
            (1, UiItem::Size(Some(100.0), Some(40.0))),
            (2, UiItem::Mod(format!("opacity={alpha:.3}"))),
            (3, UiItem::Mod(format!("offset={dx:.2},0.00"))),
            (4, UiItem::Size(Some(20.0), Some(40.0))),
            (5, UiItem::Leaf(Node { kind: "Shape".into(), text: "rgb:255,0,0,1.000".into(), mods: vec!["radius:0".into()], ..Default::default() })),
        ];
        let spec = crate::ui::AnimationSpec::nouvelle(crate::ui::Courbe::Lineaire, 1.0);
        let etat_x = crate::ui::EtatAnime { debut: [-40.0, 0.0], cible: [40.0, 0.0], t_debut: 0.0, spec: Some(spec) };
        let etat_a = crate::ui::EtatAnime { debut: [0.2, 0.0], cible: [1.0, 0.0], t_debut: 0.0, spec: Some(spec) };
        let img0 = render(&cadre(etat_x.valeur_a(0.0)[0], etat_a.valeur_a(0.0)[0]), &HashMap::new(), &HashMap::new(), 100, 40, 1.0).expect("fonts");
        let img_mid = render(&cadre(etat_x.valeur_a(0.5)[0], etat_a.valeur_a(0.5)[0]), &HashMap::new(), &HashMap::new(), 100, 40, 1.0).expect("fonts");
        let img1 = render(&cadre(etat_x.valeur_a(1.0)[0], etat_a.valeur_a(1.0)[0]), &HashMap::new(), &HashMap::new(), 100, 40, 1.0).expect("fonts");
        assert_ne!(img0.px, img_mid.px);
        assert_ne!(img_mid.px, img1.px);
        let p_mid = pixel(&img_mid, 50, 20);
        assert!(p_mid[0] > 200 && p_mid[1] > 40 && p_mid[1] < 200, "{p_mid:?}");
    }
}
