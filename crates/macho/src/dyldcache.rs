use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

pub const SLIDE_PAGE_NO_REBASE: u16 = 0xffff;

#[derive(Debug)]
pub enum CacheError {
    Io(std::io::Error),
    Format(&'static str),
}

impl From<std::io::Error> for CacheError {
    fn from(e: std::io::Error) -> Self { CacheError::Io(e) }
}

impl std::fmt::Display for CacheError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CacheError::Io(e) => write!(f, "{e}"),
            CacheError::Format(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for CacheError {}

fn uleb(b: &[u8], o: &mut usize) -> u64 {
    let (mut r, mut sh) = (0u64, 0);
    while let Some(&c) = b.get(*o) {
        *o += 1;
        r |= ((c & 0x7f) as u64) << sh;
        if c & 0x80 == 0 { break; }
        sh += 7;
    }
    r
}

fn walk_trie(b: &[u8], at: usize, prefix: String, base: u64, out: &mut Vec<(String, u64)>, depth: usize) {
    if depth > 64 || at >= b.len() { return; }
    let mut o = at;
    let term = uleb(b, &mut o) as usize;
    let after = o + term;
    if term > 0 {
        let flags = uleb(b, &mut o);
        if flags & 0x8 == 0 {
            let off = uleb(b, &mut o);
            out.push((prefix.clone(), base + off));
        }
    }
    let mut o = after;
    let Some(&n) = b.get(o) else { return };
    o += 1;
    for _ in 0..n {
        let end = b[o..].iter().position(|&c| c == 0).map(|p| o + p).unwrap_or(b.len());
        let edge = String::from_utf8_lossy(&b[o..end]).into_owned();
        o = end + 1;
        let next = uleb(b, &mut o) as usize;
        walk_trie(b, next, format!("{prefix}{edge}"), base, out, depth + 1);
    }
}

fn walk_trie_ex(b: &[u8], at: usize, prefix: String, base: u64, out: &mut Vec<(String, u64)>, re: &mut Vec<(String, u64, String)>, depth: usize) {
    if depth > 64 || at >= b.len() { return; }
    let mut o = at;
    let term = uleb(b, &mut o) as usize;
    let after = o + term;
    if term > 0 {
        let flags = uleb(b, &mut o);
        if flags & 0x8 == 0 {
            let off = uleb(b, &mut o);
            out.push((prefix.clone(), base + off));
        } else {
            let ordinal = uleb(b, &mut o);
            let end = b[o..].iter().position(|&c| c == 0).map(|p| o + p).unwrap_or(b.len());
            re.push((prefix.clone(), ordinal, String::from_utf8_lossy(&b[o..end]).into_owned()));
        }
    }
    let mut o = after;
    let Some(&n) = b.get(o) else { return };
    o += 1;
    for _ in 0..n {
        let end = b[o..].iter().position(|&c| c == 0).map(|p| o + p).unwrap_or(b.len());
        let edge = String::from_utf8_lossy(&b[o..end]).into_owned();
        o = end + 1;
        let next = uleb(b, &mut o) as usize;
        walk_trie_ex(b, next, format!("{prefix}{edge}"), base, out, re, depth + 1);
    }
}

fn u32at(b: &[u8], o: usize) -> Result<u32, CacheError> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).ok_or(CacheError::Format("en-tête tronqué"))
}

fn u64at(b: &[u8], o: usize) -> Result<u64, CacheError> {
    b.get(o..o + 8).map(|s| u64::from_le_bytes(s.try_into().unwrap())).ok_or(CacheError::Format("en-tête tronqué"))
}

#[derive(Clone, Debug)]
pub struct Mapping {
    pub addr: u64,
    pub size: u64,
    pub file: usize,
    pub file_off: u64,
    pub slide_off: u64,
    pub slide_size: u64,
    pub flags: u64,
    pub init_prot: u32,
}

#[derive(Clone, Debug)]
pub struct Image {
    pub addr: u64,
    pub path: String,
}

pub struct Cache {
    files: Vec<File>,
    symbols: Option<File>,
    sym_cache: std::cell::RefCell<std::collections::HashMap<u64, std::rc::Rc<Vec<(u64, String)>>>>,
    sym_strings: std::cell::RefCell<Option<std::rc::Rc<Vec<u8>>>>,
    exp_cache: std::cell::RefCell<std::collections::HashMap<u64, std::rc::Rc<Vec<(u64, String)>>>>,
    slide_cache: std::cell::RefCell<std::collections::HashMap<(usize, u64), std::rc::Rc<SlideV5>>>,
    pub names: Vec<PathBuf>,
    pub mappings: Vec<Mapping>,
    pub images: Vec<Image>,
}

pub fn pac_strip(raw: u64) -> u64 { raw & 0x0000_007f_ffff_ffff }

pub fn plages_sans_instructions(adresse: u64, entete: &[u8]) -> Result<Vec<(u64, u64)>, CacheError> {
    let (ncmds, sizeofcmds) = (u32at(entete, 16)?, u32at(entete, 20)? as u64);
    let mut plages = vec![(adresse, adresse + 32 + sizeofcmds)];
    let mut o = 32usize;
    for _ in 0..ncmds {
        let (cmd, taille) = (u32at(entete, o)?, u32at(entete, o + 4)? as usize);
        if cmd == 0x19 && u32at(entete, o + 60)? & 4 != 0 {
            for i in 0..u32at(entete, o + 64)? as usize {
                let s = o + 72 + i * 80;
                if u32at(entete, s + 64)? & 0x8000_0400 == 0 {
                    let debut = u64at(entete, s + 32)?;
                    plages.push((debut, debut + u64at(entete, s + 40)?));
                }
            }
        }
        if taille == 0 { break; }
        o += taille;
    }
    Ok(plages)
}

pub struct SlideV5 {
    pub page_size: u64,
    pub auth_value_add: u64,
    pub page_starts: Vec<u16>,
}

impl SlideV5 {
    pub fn parse(b: &[u8]) -> Result<SlideV5, CacheError> {
        if u32at(b, 0)? != 5 { return Err(CacheError::Format("version de slide info non prise en charge")); }
        let page_size = u32at(b, 4)? as u64;
        let n = u32at(b, 8)? as usize;
        let auth_value_add = u64at(b, 16)?;
        let raw = b.get(24..24 + n * 2).ok_or(CacheError::Format("page_starts tronqué"))?;
        let page_starts = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Ok(SlideV5 { page_size, auth_value_add, page_starts })
    }

    pub fn rebase_page(&self, page: &mut [u8], index: usize, cache_base: u64) {
        let Some(&start) = self.page_starts.get(index) else { return };
        if start == SLIDE_PAGE_NO_REBASE { return; }
        let mut off = start as usize;
        loop {
            let Some(chunk) = page.get(off..off + 8) else { return };
            let raw = u64::from_le_bytes(chunk.try_into().unwrap());
            let auth = raw >> 63 != 0;
            let next = ((raw >> 52) & 0x7ff) as usize;
            let runtime = raw & 0x3_ffff_ffff;
            let value = if auth {
                self.auth_value_add.wrapping_add(runtime)
            } else {
                let high8 = (raw >> 34) & 0xff;
                cache_base.wrapping_add(runtime) | (high8 << 56)
            };
            page[off..off + 8].copy_from_slice(&value.to_le_bytes());
            if next == 0 { return; }
            off += next * 8;
        }
    }
}

impl Cache {
    pub fn open(main: &Path) -> Result<Cache, CacheError> {
        let head = std::fs::read(main).map(|mut v| { v.truncate(0x4000); v })?;
        if !head.starts_with(b"dyld_v1") { return Err(CacheError::Format("ce n'est pas un cache partagé dyld")); }
        let sub_off = u32at(&head, 0x188)? as usize;
        let sub_cnt = u32at(&head, 0x18c)? as usize;
        let img_off = u32at(&head, 0x1c0)? as usize;
        let img_cnt = u32at(&head, 0x1c4)? as usize;
        let whole = std::fs::read(main)?;
        let mut names = vec![main.to_path_buf()];
        for i in 0..sub_cnt {
            let e = sub_off + i * 56;
            let raw = whole.get(e + 24..e + 56).ok_or(CacheError::Format("liste de sous-caches tronquée"))?;
            let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
            let suffix = std::str::from_utf8(&raw[..end]).map_err(|_| CacheError::Format("suffixe de sous-cache invalide"))?;
            let mut p = main.as_os_str().to_owned();
            p.push(suffix);
            names.push(PathBuf::from(p));
        }
        let mut files = Vec::new();
        let mut mappings = Vec::new();
        for (idx, n) in names.iter().enumerate() {
            let f = File::open(n)?;
            let mut h = vec![0u8; 0x4000];
            let got = f.read_at(&mut h, 0)?;
            h.truncate(got);
            let mo = u32at(&h, 0x138)? as usize;
            let mc = u32at(&h, 0x13c)? as usize;
            for i in 0..mc {
                let o = mo + i * 56;
                mappings.push(Mapping {
                    addr: u64at(&h, o)?,
                    size: u64at(&h, o + 8)?,
                    file: idx,
                    file_off: u64at(&h, o + 16)?,
                    slide_off: u64at(&h, o + 24)?,
                    slide_size: u64at(&h, o + 32)?,
                    flags: u32at(&h, o + 40)? as u64,
                    init_prot: u32at(&h, o + 48)?,
                });
            }
            files.push(f);
        }
        let mut images = Vec::with_capacity(img_cnt);
        for i in 0..img_cnt {
            let e = img_off + i * 32;
            let addr = u64at(&whole, e)?;
            let po = u32at(&whole, e + 24)? as usize;
            let raw = whole.get(po..po + 256.min(whole.len() - po)).ok_or(CacheError::Format("chemin d'image hors du fichier"))?;
            let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
            images.push(Image { addr, path: String::from_utf8_lossy(&raw[..end]).into_owned() });
        }
        let mut sp = main.as_os_str().to_owned();
        sp.push(".symbols");
        let symbols = File::open(PathBuf::from(sp)).ok();
        Ok(Cache { files, symbols, sym_cache: Default::default(), sym_strings: Default::default(), exp_cache: Default::default(), slide_cache: Default::default(), names, mappings, images })
    }

    pub fn local_symbols(&self, image_addr: u64) -> Result<std::rc::Rc<Vec<(u64, String)>>, CacheError> {
        if let Some(v) = self.sym_cache.borrow().get(&image_addr) { return Ok(v.clone()); }
        let f = self.symbols.as_ref().ok_or(CacheError::Format("fichier .symbols absent"))?;
        let mut head = vec![0u8; 0x100];
        f.read_exact_at(&mut head, 0)?;
        let (off, _size) = (u64at(&head, 0x48)?, u64at(&head, 0x50)?);
        let mut info = [0u8; 24];
        f.read_exact_at(&mut info, off)?;
        let (nlist_off, _nlist_cnt, str_off, str_size, ent_off, ent_cnt) = (u32at(&info, 0)? as u64, u32at(&info, 4)?, u32at(&info, 8)? as u64, u32at(&info, 12)? as usize, u32at(&info, 16)? as u64, u32at(&info, 20)? as u64);
        let rel = image_addr.wrapping_sub(self.base());
        let mut ents = vec![0u8; (ent_cnt * 16) as usize];
        f.read_exact_at(&mut ents, off + ent_off)?;
        let mut out = Vec::new();
        for e in ents.chunks_exact(16) {
            if u64at(e, 0)? != rel { continue; }
            let (start, count) = (u32at(e, 8)? as u64, u32at(e, 12)? as u64);
            let mut nl = vec![0u8; (count * 16) as usize];
            f.read_exact_at(&mut nl, off + nlist_off + start * 16)?;
            let strs = {
                let mut slot = self.sym_strings.borrow_mut();
                if slot.is_none() {
                    let mut b = vec![0u8; str_size];
                    f.read_exact_at(&mut b, off + str_off)?;
                    *slot = Some(std::rc::Rc::new(b));
                }
                slot.clone().unwrap()
            };
            for n in nl.chunks_exact(16) {
                let strx = u32at(n, 0)? as usize;
                let value = u64at(n, 8)?;
                if n[4] & 0xe0 != 0 || value == 0 { continue; }
                let end = strs[strx..].iter().position(|&c| c == 0).map(|p| strx + p).unwrap_or(strs.len());
                out.push((value, String::from_utf8_lossy(&strs[strx..end]).into_owned()));
            }
            break;
        }
        out.sort();
        let rc = std::rc::Rc::new(out);
        self.sym_cache.borrow_mut().insert(image_addr, rc.clone());
        Ok(rc)
    }

    pub fn read_range(&self, addr: u64, len: usize) -> Result<Vec<u8>, CacheError> {
        let page = 16384u64;
        let start = addr & !(page - 1);
        let mut out = Vec::new();
        let mut a = start;
        while out.len() < len + (addr - start) as usize {
            out.extend(self.read_page(a, page)?);
            a += page;
        }
        let skip = (addr - start) as usize;
        Ok(out[skip..skip + len].to_vec())
    }

    pub fn exports(&self, image_addr: u64) -> Result<Vec<(String, u64)>, CacheError> {
        let head = self.read_range(image_addr, 0x10000)?;
        let m = crate::MachO::parse(&head).map_err(|_| CacheError::Format("en-tête Mach-O illisible"))?;
        let (off, size) = m.exports_trie.ok_or(CacheError::Format("pas de table d'exports"))?;
        let le = m.segments.iter().find(|s| s.name == "__LINKEDIT").ok_or(CacheError::Format("pas de __LINKEDIT"))?;
        let trie = self.read_range(le.vmaddr + (off as u64 - le.fileoff), size as usize)?;
        let mut out = Vec::new();
        walk_trie(&trie, 0, String::new(), image_addr, &mut out, 0);
        Ok(out)
    }

    pub fn export_near(&self, addr: u64) -> Option<String> {
        let img = self.images.iter().filter(|i| i.addr <= addr).max_by_key(|i| i.addr)?;
        let list = {
            let mut c = self.exp_cache.borrow_mut();
            if let Some(v) = c.get(&img.addr) { v.clone() } else {
                let mut e: Vec<(u64, String)> = self.exports(img.addr).ok()?.into_iter().map(|(n, a)| (a, n)).collect();
                e.sort();
                let rc = std::rc::Rc::new(e);
                c.insert(img.addr, rc.clone());
                rc
            }
        };
        let i = list.partition_point(|(a, _)| *a <= addr);
        let (a, n) = list.get(i.checked_sub(1)?)?;
        Some(format!("{n}+{:#x}", addr - a))
    }

    pub fn exports_ex(&self, image_addr: u64) -> Result<(Vec<(String, u64)>, Vec<(String, u64, String)>), CacheError> {
        let head = self.read_range(image_addr, 0x10000)?;
        let m = crate::MachO::parse(&head).map_err(|_| CacheError::Format("en-tête Mach-O illisible"))?;
        let (off, size) = m.exports_trie.ok_or(CacheError::Format("pas de table d'exports"))?;
        let le = m.segments.iter().find(|s| s.name == "__LINKEDIT").ok_or(CacheError::Format("pas de __LINKEDIT"))?;
        let trie = self.read_range(le.vmaddr + (off as u64 - le.fileoff), size as usize)?;
        let (mut out, mut re) = (Vec::new(), Vec::new());
        walk_trie_ex(&trie, 0, String::new(), image_addr, &mut out, &mut re, 0);
        Ok((out, re))
    }

    pub fn find_export(&self, image_path: &str, name: &str) -> Option<u64> {
        let img = self.image(image_path)?;
        self.exports(img.addr).ok()?.into_iter().find(|(n, _)| n == name).map(|(_, a)| a)
    }

    pub fn find_symbol(&self, image_path: &str, name: &str) -> Option<u64> {
        let img = self.image(image_path)?;
        let syms = self.local_symbols(img.addr).ok()?;
        syms.iter().find(|(_, n)| n == name).map(|(a, _)| *a)
    }

    pub fn symbolicate(&self, addr: u64) -> Option<String> {
        let img = self.images.iter().filter(|i| i.addr <= addr).max_by_key(|i| i.addr)?;
        let syms = self.local_symbols(img.addr).ok()?;
        let i = syms.partition_point(|(a, _)| *a <= addr);
        let (a, n) = syms.get(i.checked_sub(1)?)?;
        Some(format!("{}`{n}+{:#x}", img.path.rsplit('/').next().unwrap_or(&img.path), addr - a))
    }

    pub fn donnees_executables(&self, lo: u64, hi: u64) -> Vec<(u64, u64)> {
        let avant = self.images.iter().map(|i| i.addr).filter(|a| *a <= lo).max().unwrap_or(lo);
        let mut plages = Vec::new();
        for image in self.images.iter().filter(|i| i.addr >= avant && i.addr < hi) {
            let Ok(debut) = self.read_range(image.addr, 32) else { continue };
            let Ok(taille) = u32at(&debut, 20) else { continue };
            let Ok(entete) = self.read_range(image.addr, 32 + taille as usize) else { continue };
            let Ok(toutes) = plages_sans_instructions(image.addr, &entete) else { continue };
            plages.extend(toutes.into_iter().filter(|(a, b)| *a < hi && *b > lo).map(|(a, b)| (a.max(lo), b.min(hi))));
        }
        plages
    }

    pub fn base(&self) -> u64 { self.mappings.iter().map(|m| m.addr).min().unwrap_or(0) }

    pub fn image(&self, path: &str) -> Option<&Image> { self.images.iter().find(|i| i.path == path) }

    pub fn mapping_at(&self, addr: u64) -> Option<&Mapping> {
        self.mappings.iter().find(|m| addr >= m.addr && addr < m.addr + m.size)
    }

    fn slide_for(&self, m: &Mapping) -> Result<Option<std::rc::Rc<SlideV5>>, CacheError> {
        if m.slide_size == 0 { return Ok(None); }
        let cle = (m.file, m.slide_off);
        if let Some(s) = self.slide_cache.borrow().get(&cle) {
            return Ok(Some(s.clone()));
        }
        let mut info = vec![0u8; m.slide_size as usize];
        self.files[m.file].read_exact_at(&mut info, m.slide_off)?;
        let slide = std::rc::Rc::new(SlideV5::parse(&info)?);
        self.slide_cache.borrow_mut().insert(cle, slide.clone());
        Ok(Some(slide))
    }

    pub fn read_page(&self, addr: u64, page_size: u64) -> Result<Vec<u8>, CacheError> {
        let page = addr & !(page_size - 1);
        self.read_chunk(page, page + page_size, page_size)
    }

    pub fn read_chunk(&self, lo: u64, hi: u64, page_size: u64) -> Result<Vec<u8>, CacheError> {
        let m = self.mapping_at(lo).ok_or(CacheError::Format("adresse hors du cache"))?;
        let taille = hi.saturating_sub(lo) as usize;
        let mut buf = vec![0u8; taille];
        let dispo = (m.addr + m.size).saturating_sub(lo).min(taille as u64) as usize;
        if dispo > 0 {
            let off = m.file_off + (lo - m.addr);
            self.files[m.file].read_exact_at(&mut buf[..dispo], off)?;
        }
        if let Some(slide) = self.slide_for(m)? {
            if slide.page_size == page_size {
                let base = self.base();
                let mut offset = 0usize;
                let mut page = lo;
                while offset + page_size as usize <= taille {
                    let index = ((page - m.addr) / page_size) as usize;
                    slide.rebase_page(&mut buf[offset..offset + page_size as usize], index, base);
                    offset += page_size as usize;
                    page += page_size;
                }
            }
        }
        Ok(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_sections_sans_instructions_des_segments_executables_sont_listees() {
        let section = |adresse: u64, taille: u64, drapeaux: u32| {
            let mut s = [0u8; 80];
            s[32..40].copy_from_slice(&adresse.to_le_bytes());
            s[40..48].copy_from_slice(&taille.to_le_bytes());
            s[64..68].copy_from_slice(&drapeaux.to_le_bytes());
            s
        };
        let mut b = vec![0u8; 32 + 72];
        b[16..20].copy_from_slice(&1u32.to_le_bytes());
        b[20..24].copy_from_slice(&232u32.to_le_bytes());
        b[32..36].copy_from_slice(&0x19u32.to_le_bytes());
        b[36..40].copy_from_slice(&232u32.to_le_bytes());
        b[92..96].copy_from_slice(&5u32.to_le_bytes());
        b[96..100].copy_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&section(0x1000, 0x100, 0x8000_0400));
        b.extend_from_slice(&section(0x1100, 0x40, 0));
        assert_eq!(super::plages_sans_instructions(0x800, &b).unwrap(), vec![(0x800, 0x800 + 264), (0x1100, 0x1140)]);
    }

    fn slide(starts: &[u16], add: u64) -> SlideV5 {
        SlideV5 { page_size: 16384, auth_value_add: add, page_starts: starts.to_vec() }
    }

    #[test]
    #[ignore = "demande le cache extrait ; chemin dans IPART_DYLD_CACHE"]
    fn the_extracted_cache_exposes_images_and_rebased_pages() {
        let path = std::env::var("IPART_DYLD_CACHE").expect("IPART_DYLD_CACHE");
        let c = Cache::open(Path::new(&path)).unwrap();
        assert_eq!(c.images.len(), 4771);
        let notes = c.image("/System/Library/PrivateFrameworks/NotesUI.framework/NotesUI").unwrap();
        let page = c.read_page(notes.addr, 16384).unwrap();
        let at = (notes.addr & 0x3fff) as usize;
        assert_eq!(u32::from_le_bytes(page[at..at + 4].try_into().unwrap()), 0xfeed_facf);
        let data = c.mappings.iter().find(|m| m.slide_size > 0 && m.init_prot == 3).unwrap();
        let page = c.read_page(data.addr, 16384).unwrap();
        let any_in_cache = page.chunks_exact(8).map(|w| u64::from_le_bytes(w.try_into().unwrap())).any(|v| c.mapping_at(v).is_some());
        assert!(any_in_cache);
    }

    #[test]
    fn a_regular_chained_pointer_becomes_base_plus_offset_with_its_high_byte() {
        let mut page = vec![0u8; 64];
        let raw: u64 = 0x1234 | (0xaa << 34) | (1 << 52);
        page[8..16].copy_from_slice(&raw.to_le_bytes());
        let second: u64 = 0x5000;
        page[16..24].copy_from_slice(&second.to_le_bytes());
        slide(&[8], 0x180000000).rebase_page(&mut page, 0, 0x180000000);
        assert_eq!(u64::from_le_bytes(page[8..16].try_into().unwrap()), (0xaa << 56) | (0x180000000 + 0x1234));
        assert_eq!(u64::from_le_bytes(page[16..24].try_into().unwrap()), 0x180000000 + 0x5000);
    }

    #[test]
    fn an_authenticated_pointer_is_resolved_against_the_auth_value_add() {
        let mut page = vec![0u8; 32];
        let raw: u64 = 0x2000 | (0xbeef << 34) | (1 << 63);
        page[0..8].copy_from_slice(&raw.to_le_bytes());
        slide(&[0], 0x180000000).rebase_page(&mut page, 0, 0x180000000);
        assert_eq!(u64::from_le_bytes(page[0..8].try_into().unwrap()), 0x180000000 + 0x2000);
    }

    #[test]
    fn a_page_marked_no_rebase_is_left_untouched() {
        let mut page = vec![7u8; 32];
        slide(&[SLIDE_PAGE_NO_REBASE], 0).rebase_page(&mut page, 0, 0);
        assert!(page.iter().all(|&b| b == 7));
    }

    #[test]
    fn slide_info_of_another_version_is_rejected() {
        let mut b = vec![0u8; 64];
        b[0] = 3;
        assert!(SlideV5::parse(&b).is_err());
    }

    #[test]
    fn pac_bits_are_stripped_to_the_39_bit_address() {
        assert_eq!(pac_strip(0xdead_0001_8000_1234), 0x1_8000_1234);
    }

    #[test]
    fn slide_rebase_plusieurs_pages_independantes() {
        let mut bloc = vec![0u8; 64];
        bloc[0..8].copy_from_slice(&0x100u64.to_le_bytes());
        bloc[32..40].copy_from_slice(&0x200u64.to_le_bytes());
        let s = SlideV5 { page_size: 32, auth_value_add: 0x180000000, page_starts: vec![0, 0] };
        s.rebase_page(&mut bloc[0..32], 0, 0x180000000);
        s.rebase_page(&mut bloc[32..64], 1, 0x180000000);
        assert_eq!(u64::from_le_bytes(bloc[0..8].try_into().unwrap()), 0x180000100);
        assert_eq!(u64::from_le_bytes(bloc[32..40].try_into().unwrap()), 0x180000200);
    }
}
