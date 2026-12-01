use std::collections::HashMap;

pub enum Data {
    Svg(Vec<u8>),
    Bitmap { width: u32, height: u32, rgba: Vec<u8> },
    Absent(String),
}

pub struct Item {
    pub name: String,
    pub scale: u32,
    pub width: u32,
    pub height: u32,
    pub data: Data,
}

#[derive(Default)]
pub struct Catalog {
    pub items: Vec<Item>,
}

fn be32(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(o..o.checked_add(4)?)?.try_into().ok()?))
}

fn be16(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(o..o.checked_add(2)?)?.try_into().ok()?))
}

fn le32(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o.checked_add(4)?)?.try_into().ok()?))
}

fn le16(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o.checked_add(2)?)?.try_into().ok()?))
}

struct Bom<'a> {
    bytes: &'a [u8],
    blocks: Vec<(usize, usize)>,
    vars: HashMap<String, usize>,
}

impl<'a> Bom<'a> {
    fn parse(bytes: &'a [u8]) -> Option<Bom<'a>> {
        if bytes.get(..8)? != b"BOMStore" {
            return None;
        }
        let index = be32(bytes, 16)? as usize;
        let vars_at = be32(bytes, 24)? as usize;
        let n = be32(bytes, index)? as usize;
        let mut blocks = Vec::with_capacity(n.min(1 << 20));
        for i in 0..n {
            blocks.push((be32(bytes, index + 4 + 8 * i)? as usize, be32(bytes, index + 8 + 8 * i)? as usize));
        }
        let count = be32(bytes, vars_at)? as usize;
        let mut vars = HashMap::new();
        let mut o = vars_at + 4;
        for _ in 0..count {
            let idx = be32(bytes, o)? as usize;
            let len = *bytes.get(o + 4)? as usize;
            let name = String::from_utf8_lossy(bytes.get(o + 5..o + 5 + len)?).into_owned();
            vars.insert(name, idx);
            o += 5 + len;
        }
        Some(Bom { bytes, blocks, vars })
    }

    fn block(&self, i: usize) -> Option<&'a [u8]> {
        let (o, l) = *self.blocks.get(i)?;
        self.bytes.get(o..o.checked_add(l)?)
    }

    fn var(&self, name: &str) -> Option<&'a [u8]> {
        self.block(*self.vars.get(name)?)
    }

    fn tree(&self, name: &str) -> Vec<(&'a [u8], &'a [u8])> {
        let mut out = Vec::new();
        let Some(&idx) = self.vars.get(name) else { return out };
        let Some(head) = self.block(idx) else { return out };
        let Some(root) = be32(head, 8) else { return out };
        let mut stack = vec![root as usize];
        let mut visited = 0usize;
        while let Some(i) = stack.pop() {
            visited += 1;
            if visited > 1 << 20 {
                break;
            }
            let Some(node) = self.block(i) else { continue };
            let (Some(leaf), Some(count)) = (be16(node, 0), be16(node, 2)) else { continue };
            for k in (0..count as usize).rev() {
                let (Some(a), Some(b)) = (be32(node, 12 + 8 * k), be32(node, 16 + 8 * k)) else { continue };
                if leaf != 0 {
                    if let (Some(v), Some(key)) = (self.block(a as usize), self.block(b as usize)) {
                        out.push((key, v));
                    }
                } else {
                    stack.push(a as usize);
                }
            }
        }
        out.reverse();
        out
    }
}

pub fn decode_stream(stream: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    lzfse_rust::decode_bytes(stream, &mut out).ok()?;
    Some(out)
}

pub fn decode_vector(rend: &[u8]) -> Option<Vec<u8>> {
    if rend.get(..4)? != b"DWAR" {
        return None;
    }
    let len = le32(rend, 8)? as usize;
    decode_stream(rend.get(12..12usize.checked_add(len)?)?)
}

fn bytes_per_pixel(format: &[u8]) -> Option<usize> {
    match format {
        b"ARGB" => Some(4),
        b"GA8 " => Some(2),
        _ => None,
    }
}

pub fn decode_bitmap(rend: &[u8], width: usize, height: usize, format: &[u8]) -> Result<Vec<u8>, String> {
    if rend.get(..4) != Some(b"MLEC") {
        return Err("rendition raster sans en-tête MLEC".into());
    }
    let bpp = bytes_per_pixel(format).ok_or_else(|| format!("format de pixel {}", String::from_utf8_lossy(format)))?;
    let want = width * height * bpp;
    if rend.get(16..20) != Some(b"KCBC") {
        let tag = rend.get(32..36).map(|t| String::from_utf8_lossy(t).into_owned()).unwrap_or_default();
        return Err(format!("compression {tag:?} non gérée"));
    }
    let mut raw = Vec::with_capacity(want);
    let mut p = 32usize;
    while raw.len() < want {
        let size = le32(rend, p).ok_or("chunk tronqué")? as usize;
        let chunk = rend.get(p + 4..p + 4 + size).ok_or("chunk tronqué")?;
        raw.extend(decode_stream(chunk).ok_or("flux LZFSE invalide")?);
        p += 4 + size + 16;
    }
    if raw.len() != want {
        return Err(format!("taille décodée {} au lieu de {}", raw.len(), want));
    }
    let mut rgba = Vec::with_capacity(width * height * 4);
    for px in raw.chunks_exact(bpp) {
        match bpp {
            4 => rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]),
            _ => rgba.extend_from_slice(&[px[0], px[0], px[0], px[1]]),
        }
    }
    Ok(rgba)
}

pub fn parse(bytes: &[u8]) -> Option<Catalog> {
    let bom = Bom::parse(bytes)?;
    let kf = bom.var("KEYFORMAT")?;
    let count = le32(kf, 8)? as usize;
    let fmt: Vec<u32> = (0..count).filter_map(|i| le32(kf, 12 + 4 * i)).collect();
    let ident_pos = fmt.iter().position(|&a| a == 17)?;
    let mut facets: HashMap<u16, String> = HashMap::new();
    for (key, val) in bom.tree("FACETKEYS") {
        let n = le16(val, 4).unwrap_or(0) as usize;
        for i in 0..n {
            if le16(val, 6 + 4 * i) == Some(17) {
                if let Some(id) = le16(val, 8 + 4 * i) {
                    facets.insert(id, String::from_utf8_lossy(key).into_owned());
                }
            }
        }
    }
    let mut items = Vec::new();
    for (key, csi) in bom.tree("RENDITIONS") {
        let Some(id) = le16(key, 2 * ident_pos) else { continue };
        let Some(name) = facets.get(&id) else { continue };
        if csi.get(..4) != Some(b"ISTC") {
            continue;
        }
        let (Some(w), Some(h), Some(sc)) = (le32(csi, 12), le32(csi, 16), le32(csi, 20)) else { continue };
        let mut format = [0u8; 4];
        if let Some(f) = csi.get(24..28) {
            format.copy_from_slice(f);
            format.reverse();
        }
        let (Some(tvl), Some(rl)) = (le32(csi, 168), le32(csi, 180)) else { continue };
        let start = 184 + tvl as usize;
        let Some(rend) = csi.get(start..start + rl as usize) else { continue };
        let data = if &format == b"SVG " {
            match decode_vector(rend) {
                Some(svg) => Data::Svg(svg),
                None => Data::Absent("vecteur illisible".into()),
            }
        } else if rend.is_empty() || (w == 0 && h == 0) {
            continue;
        } else {
            match decode_bitmap(rend, w as usize, h as usize, &format) {
                Ok(rgba) => Data::Bitmap { width: w, height: h, rgba },
                Err(e) => Data::Absent(e),
            }
        };
        items.push(Item { name: name.clone(), scale: sc / 100, width: w, height: h, data });
    }
    Some(Catalog { items })
}

impl Catalog {
    pub fn find(&self, name: &str) -> Option<&Item> {
        let usable = |i: &&Item| i.name == name && !matches!(i.data, Data::Absent(_));
        self.items.iter().filter(usable).find(|i| matches!(i.data, Data::Svg(_)))
            .or_else(|| self.items.iter().filter(usable).max_by_key(|i| i.scale))
    }
}

#[derive(Clone)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn find_group<'a>(g: &'a resvg::usvg::Group, id: &str) -> Option<&'a resvg::usvg::Node> {
    for n in g.children() {
        if let resvg::usvg::Node::Group(c) = n {
            if c.id() == id {
                return Some(n);
            }
            if let Some(f) = find_group(c, id) {
                return Some(f);
            }
        }
    }
    None
}

pub fn render_svg(svg: &[u8], group: Option<&str>, fit_w: f32, fit_h: f32) -> Option<Pixels> {
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
    let node = group.and_then(|id| find_group(tree.root(), id));
    let (bw, bh) = match node {
        Some(n) => {
            let b = n.abs_layer_bounding_box()?;
            (b.width(), b.height())
        }
        None => (tree.size().width(), tree.size().height()),
    };
    if bw <= 0.0 || bh <= 0.0 || fit_w <= 0.0 || fit_h <= 0.0 {
        return None;
    }
    let s = (fit_w / bw).min(fit_h / bh);
    let (pw, ph) = ((bw * s).ceil().max(1.0) as u32, (bh * s).ceil().max(1.0) as u32);
    let mut pm = resvg::tiny_skia::Pixmap::new(pw, ph)?;
    let t = resvg::tiny_skia::Transform::from_scale(s, s);
    match node {
        Some(n) => {
            resvg::render_node(n, t, &mut pm.as_mut())?;
        }
        None => resvg::render(&tree, t, &mut pm.as_mut()),
    }
    Some(Pixels { width: pw, height: ph, rgba: pm.take() })
}

pub fn scale_bitmap(src: &[u8], sw: u32, sh: u32, fit_w: f32, fit_h: f32) -> Option<Pixels> {
    if sw == 0 || sh == 0 || fit_w <= 0.0 || fit_h <= 0.0 {
        return None;
    }
    let s = (fit_w / sw as f32).min(fit_h / sh as f32);
    let (dw, dh) = (((sw as f32 * s).round() as u32).max(1), ((sh as f32 * s).round() as u32).max(1));
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    for y in 0..dh {
        let y0 = (y as f32 / s) as u32;
        let y1 = (((y + 1) as f32 / s).ceil() as u32).clamp(y0 + 1, sh);
        for x in 0..dw {
            let x0 = (x as f32 / s) as u32;
            let x1 = (((x + 1) as f32 / s).ceil() as u32).clamp(x0 + 1, sw);
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            for yy in y0..y1.min(sh) {
                for xx in x0..x1.min(sw) {
                    let i = ((yy * sw + xx) * 4) as usize;
                    for k in 0..4 {
                        acc[k] += src[i + k] as u32;
                    }
                    n += 1;
                }
            }
            if n > 0 {
                let o = ((y * dw + x) * 4) as usize;
                for k in 0..4 {
                    out[o + k] = (acc[k] / n) as u8;
                }
            }
        }
    }
    Some(Pixels { width: dw, height: dh, rgba: out })
}

pub fn intrinsic_size(item: &Item) -> Option<(f32, f32)> {
    match &item.data {
        Data::Svg(svg) => {
            let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
            Some((tree.size().width(), tree.size().height()))
        }
        Data::Bitmap { width, height, .. } => {
            let sc = item.scale.max(1) as f32;
            Some((*width as f32 / sc, *height as f32 / sc))
        }
        Data::Absent(_) => None,
    }
}

pub fn render_item(item: &Item, fit_w: f32, fit_h: f32) -> Option<Pixels> {
    match &item.data {
        Data::Svg(svg) => render_svg(svg, None, fit_w, fit_h),
        Data::Bitmap { width, height, rgba } => {
            let premul: Vec<u8> = rgba
                .chunks_exact(4)
                .flat_map(|p| {
                    let a = p[3] as u32;
                    [(p[0] as u32 * a / 255) as u8, (p[1] as u32 * a / 255) as u8, (p[2] as u32 * a / 255) as u8, p[3]]
                })
                .collect();
            scale_bitmap(&premul, *width, *height, fit_w, fit_h)
        }
        Data::Absent(_) => None,
    }
}

pub fn save_png(px: &Pixels, path: &str) -> std::io::Result<()> {
    let f = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), px.width, px.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(std::io::Error::other)?;
    let straight: Vec<u8> = px
        .rgba
        .chunks_exact(4)
        .flat_map(|p| {
            let a = p[3] as u32;
            if a == 0 { [0, 0, 0, 0] } else { [(p[0] as u32 * 255 / a).min(255) as u8, (p[1] as u32 * 255 / a).min(255) as u8, (p[2] as u32 * 255 / a).min(255) as u8, p[3]] }
        })
        .collect();
    w.write_image_data(&straight).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gamepad_catalog() -> Option<Catalog> {
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../samples/Gamepad-unsigned.ipa")).ok()?;
        let ipa = crate::ipa::open(&bytes).ok()?;
        parse(&ipa.assets)
    }

    #[test]
    fn vector_wrapper_round_trip() {
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"><rect width=\"4\" height=\"4\"/></svg>";
        let mut packed = Vec::new();
        lzfse_rust::encode_bytes(svg, &mut packed).unwrap();
        let mut rend = b"DWAR".to_vec();
        rend.extend_from_slice(&1u32.to_le_bytes());
        rend.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        rend.extend_from_slice(&packed);
        assert_eq!(decode_vector(&rend).as_deref(), Some(&svg[..]));
    }

    #[test]
    fn svg_is_rendered_inside_the_requested_box() {
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"20\"><rect width=\"10\" height=\"20\" fill=\"#000\"/></svg>";
        let px = render_svg(svg, None, 40.0, 40.0).unwrap();
        assert_eq!((px.width, px.height), (20, 40));
        assert_eq!(px.rgba[3], 255);
    }

    #[test]
    fn named_group_is_cropped_to_its_own_bounds() {
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\"><g id=\"Regular-M\"><rect x=\"40\" y=\"40\" width=\"20\" height=\"10\" fill=\"#000\"/></g><rect width=\"100\" height=\"100\" fill=\"#f00\" opacity=\"0\"/></svg>";
        let px = render_svg(svg, Some("Regular-M"), 40.0, 40.0).unwrap();
        assert_eq!((px.width, px.height), (40, 20));
    }

    #[test]
    fn real_catalog_yields_decodable_app_icon() {
        let Some(cat) = gamepad_catalog() else { return };
        let icon = cat.items.iter().find(|i| matches!(i.data, Data::Bitmap { .. })).expect("raster");
        let Data::Bitmap { width, height, rgba } = &icon.data else { unreachable!() };
        assert_eq!((*width, *height), (1024, 1024));
        let first = &rgba[..4];
        assert!(rgba.chunks_exact(4).any(|p| p != first));
    }
}
