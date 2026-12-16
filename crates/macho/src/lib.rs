use std::fmt;

pub mod dyldcache;
pub mod objcopt;

pub const MH_MAGIC_64: u32 = 0xfeed_facf;
pub const FAT_MAGIC: u32 = 0xcafe_babe;
pub const CPU_TYPE_ARM64: u32 = 0x0100_000c;

const LC_REQ_DYLD: u32 = 0x8000_0000;
const LC_SEGMENT_64: u32 = 0x19;
const LC_LOAD_DYLIB: u32 = 0xc;
const LC_LOAD_WEAK_DYLIB: u32 = 0x18 | LC_REQ_DYLD;
const LC_REEXPORT_DYLIB: u32 = 0x1f | LC_REQ_DYLD;
const LC_ID_DYLIB: u32 = 0xd;
const LC_RPATH: u32 = 0x1c | LC_REQ_DYLD;
const LC_MAIN: u32 = 0x28 | LC_REQ_DYLD;
const LC_BUILD_VERSION: u32 = 0x32;
const LC_ENCRYPTION_INFO_64: u32 = 0x2c;
const LC_DYLD_INFO: u32 = 0x22;
const LC_DYLD_INFO_ONLY: u32 = 0x22 | LC_REQ_DYLD;
const LC_DYLD_CHAINED_FIXUPS: u32 = 0x34 | LC_REQ_DYLD;
const LC_UUID: u32 = 0x1b;

#[derive(Debug)]
pub enum Error {
    Truncated,
    BadMagic(u32),
    NoArm64Slice,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Truncated => write!(f, "fichier tronqué"),
            Error::BadMagic(m) => write!(f, "magic inconnu {m:#x}"),
            Error::NoArm64Slice => write!(f, "pas de slice arm64 dans le binaire fat"),
        }
    }
}
impl std::error::Error for Error {}

#[derive(Debug, Clone)]
pub struct Segment {
    pub name: String,
    pub vmaddr: u64,
    pub vmsize: u64,
    pub fileoff: u64,
    pub filesize: u64,
    pub maxprot: u32,
    pub initprot: u32,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone)]
pub struct Section {
    pub sectname: String,
    pub segname: String,
    pub addr: u64,
    pub size: u64,
    pub offset: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixupKind {
    None,
    DyldInfo,
    Chained,
}

#[derive(Debug, Clone)]
pub struct MachO<'a> {
    pub data: &'a [u8],
    pub cpusubtype: u32,
    pub filetype: u32,
    pub flags: u32,
    pub segments: Vec<Segment>,
    pub dylibs: Vec<String>,
    pub rpaths: Vec<String>,
    pub install_name: Option<String>,
    pub entryoff: Option<u64>,
    pub platform: Option<u32>,
    pub minos: Option<u32>,
    pub sdk: Option<u32>,
    pub cryptid: Option<u32>,
    pub fixups: FixupKind,
    pub uuid: Option<[u8; 16]>,
    pub chained_range: Option<(u32, u32)>,
    pub exports_trie: Option<(u32, u32)>,
}

fn u32le(d: &[u8], o: usize) -> Result<u32, Error> {
    d.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).ok_or(Error::Truncated)
}
fn u64le(d: &[u8], o: usize) -> Result<u64, Error> {
    d.get(o..o + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap())).ok_or(Error::Truncated)
}
fn cstr(d: &[u8]) -> String {
    let end = d.iter().position(|&b| b == 0).unwrap_or(d.len());
    String::from_utf8_lossy(&d[..end]).into_owned()
}

pub fn arm64_slice(data: &[u8]) -> Result<&[u8], Error> {
    let magic_be = u32::from_be_bytes(data.get(0..4).ok_or(Error::Truncated)?.try_into().unwrap());
    if magic_be == FAT_MAGIC {
        let n = u32::from_be_bytes(data.get(4..8).ok_or(Error::Truncated)?.try_into().unwrap()) as usize;
        for i in 0..n {
            let o = 8 + i * 20;
            let rd = |k: usize| -> Result<u32, Error> {
                Ok(u32::from_be_bytes(data.get(o + k..o + k + 4).ok_or(Error::Truncated)?.try_into().unwrap()))
            };
            if rd(0)? == CPU_TYPE_ARM64 {
                let (off, size) = (rd(8)? as usize, rd(12)? as usize);
                return data.get(off..off + size).ok_or(Error::Truncated);
            }
        }
        return Err(Error::NoArm64Slice);
    }
    Ok(data)
}

impl<'a> MachO<'a> {
    pub fn parse(file: &'a [u8]) -> Result<Self, Error> {
        let data = arm64_slice(file)?;
        let magic = u32le(data, 0)?;
        if magic != MH_MAGIC_64 {
            return Err(Error::BadMagic(magic));
        }
        let cputype = u32le(data, 4)?;
        if cputype != CPU_TYPE_ARM64 {
            return Err(Error::NoArm64Slice);
        }
        let mut m = MachO {
            data,
            cpusubtype: u32le(data, 8)? & 0x00ff_ffff,
            filetype: u32le(data, 12)?,
            flags: u32le(data, 24)?,
            segments: vec![],
            dylibs: vec![],
            rpaths: vec![],
            install_name: None,
            entryoff: None,
            platform: None,
            minos: None,
            sdk: None,
            cryptid: None,
            fixups: FixupKind::None,
            uuid: None,
            chained_range: None,
            exports_trie: None,
        };
        let ncmds = u32le(data, 16)? as usize;
        let mut off = 32;
        for _ in 0..ncmds {
            let cmd = u32le(data, off)?;
            let size = u32le(data, off + 4)? as usize;
            let body = data.get(off..off + size).ok_or(Error::Truncated)?;
            match cmd {
                LC_SEGMENT_64 => {
                    let nsects = u32le(body, 64)? as usize;
                    let mut seg = Segment {
                        name: cstr(&body[8..24]),
                        vmaddr: u64le(body, 24)?,
                        vmsize: u64le(body, 32)?,
                        fileoff: u64le(body, 40)?,
                        filesize: u64le(body, 48)?,
                        maxprot: u32le(body, 56)?,
                        initprot: u32le(body, 60)?,
                        sections: vec![],
                    };
                    for s in 0..nsects {
                        let so = 72 + s * 80;
                        seg.sections.push(Section {
                            sectname: cstr(body.get(so..so + 16).ok_or(Error::Truncated)?),
                            segname: cstr(body.get(so + 16..so + 32).ok_or(Error::Truncated)?),
                            addr: u64le(body, so + 32)?,
                            size: u64le(body, so + 40)?,
                            offset: u32le(body, so + 48)?,
                        });
                    }
                    m.segments.push(seg);
                }
                LC_LOAD_DYLIB | LC_LOAD_WEAK_DYLIB | LC_REEXPORT_DYLIB => {
                    let no = u32le(body, 8)? as usize;
                    m.dylibs.push(cstr(&body[no..]));
                }
                LC_ID_DYLIB => {
                    let no = u32le(body, 8)? as usize;
                    m.install_name = Some(cstr(&body[no..]));
                }
                LC_RPATH => {
                    let no = u32le(body, 8)? as usize;
                    m.rpaths.push(cstr(&body[no..]));
                }
                LC_MAIN => m.entryoff = Some(u64le(body, 8)?),
                LC_BUILD_VERSION => {
                    m.platform = Some(u32le(body, 8)?);
                    m.minos = Some(u32le(body, 12)?);
                    m.sdk = Some(u32le(body, 16)?);
                }
                LC_ENCRYPTION_INFO_64 => m.cryptid = Some(u32le(body, 20)?),
                LC_DYLD_INFO | LC_DYLD_INFO_ONLY => {
                    m.fixups = FixupKind::DyldInfo;
                    m.exports_trie = Some((u32le(body, 40)?, u32le(body, 44)?));
                }
                0x8000_0033 => m.exports_trie = Some((u32le(body, 8)?, u32le(body, 12)?)),
                LC_DYLD_CHAINED_FIXUPS => {
                    m.fixups = FixupKind::Chained;
                    m.chained_range = Some((u32le(body, 8)?, u32le(body, 12)?));
                }
                LC_UUID => m.uuid = body.get(8..24).map(|b| b.try_into().unwrap()),
                _ => {}
            }
            off += size;
        }
        Ok(m)
    }

    pub fn is_arm64e(&self) -> bool {
        self.cpusubtype & 0xff != 0
    }
    pub fn is_encrypted(&self) -> bool {
        self.cryptid.unwrap_or(0) != 0
    }
    pub fn platform_name(&self) -> &'static str {
        match self.platform {
            Some(1) => "macOS",
            Some(2) => "iOS",
            Some(3) => "tvOS",
            Some(4) => "watchOS",
            Some(6) => "Mac Catalyst",
            Some(7) => "iOS Simulator",
            Some(_) => "autre",
            None => "inconnue",
        }
    }
    pub fn text_base(&self) -> u64 {
        self.segments.iter().find(|s| s.name == "__TEXT").map(|s| s.vmaddr).unwrap_or(0)
    }
    pub fn entry_vmaddr(&self) -> Option<u64> {
        self.entryoff.map(|o| self.text_base() + o)
    }
    pub fn segment_bytes(&self, s: &Segment) -> Result<&'a [u8], Error> {
        self.data
            .get(s.fileoff as usize..(s.fileoff + s.filesize) as usize)
            .ok_or(Error::Truncated)
    }
}

#[derive(Debug, Clone)]
pub struct Import {
    pub lib_ordinal: i32,
    pub weak: bool,
    pub name: String,
    pub addend: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixup {
    Rebase { target: u64, high8: u8, is_offset: bool },
    Bind { import: u32, addend: i64 },
}

#[derive(Debug, Clone)]
pub struct ChainedFixups {
    pub imports: Vec<Import>,
    pub fixups: Vec<(u64, Fixup)>,
}

impl<'a> MachO<'a> {
    pub fn chained_fixups(&self) -> Result<Option<ChainedFixups>, Error> {
        let (off, size) = match self.chained_range {
            Some(r) => r,
            None => return Ok(None),
        };
        let d = self.data.get(off as usize..(off + size) as usize).ok_or(Error::Truncated)?;
        let starts_off = u32le(d, 4)? as usize;
        let imports_off = u32le(d, 8)? as usize;
        let symbols_off = u32le(d, 12)? as usize;
        let imports_count = u32le(d, 16)? as usize;
        let imports_format = u32le(d, 20)?;
        let mut imports = Vec::with_capacity(imports_count);
        for i in 0..imports_count {
            let (ordinal, weak, name_off, addend) = match imports_format {
                1 => {
                    let v = u32le(d, imports_off + i * 4)?;
                    ((v & 0xff) as u8 as i8 as i32, (v >> 8) & 1 == 1, (v >> 9) as usize, 0i64)
                }
                2 => {
                    let v = u32le(d, imports_off + i * 8)?;
                    let a = u32le(d, imports_off + i * 8 + 4)? as i32 as i64;
                    ((v & 0xff) as u8 as i8 as i32, (v >> 8) & 1 == 1, (v >> 9) as usize, a)
                }
                3 => {
                    let v = u64le(d, imports_off + i * 16)?;
                    let a = u64le(d, imports_off + i * 16 + 8)? as i64;
                    ((v & 0xffff) as u16 as i16 as i32, (v >> 16) & 1 == 1, (v >> 32) as usize, a)
                }
                _ => return Err(Error::Truncated),
            };
            let name = cstr(d.get(symbols_off + name_off..).ok_or(Error::Truncated)?);
            imports.push(Import { lib_ordinal: ordinal, weak, name, addend });
        }
        let base = self.text_base();
        let seg_count = u32le(d, starts_off)? as usize;
        let mut fixups = Vec::new();
        for si in 0..seg_count {
            let so = u32le(d, starts_off + 4 + si * 4)? as usize;
            if so == 0 {
                continue;
            }
            let b = starts_off + so;
            let page_size = u16::from_le_bytes([d[b + 4], d[b + 5]]) as u64;
            let ptr_format = u16::from_le_bytes([d[b + 6], d[b + 7]]);
            let seg_offset = u64le(d, b + 8)?;
            let page_count = u16::from_le_bytes([d[b + 20], d[b + 21]]) as usize;
            if !matches!(ptr_format, 1 | 2 | 6 | 9 | 12) {
                return Err(Error::Truncated);
            }
            let arm64e = matches!(ptr_format, 1 | 9 | 12);
            let seg = self.segments.get(si).ok_or(Error::Truncated)?;
            for pi in 0..page_count {
                let ps = u16::from_le_bytes([d[b + 22 + pi * 2], d[b + 23 + pi * 2]]);
                if ps == 0xffff {
                    continue;
                }
                let mut vm = base + seg_offset + pi as u64 * page_size + ps as u64;
                loop {
                    let fo = (seg.fileoff + (vm - seg.vmaddr)) as usize;
                    let raw = u64le(self.data, fo)?;
                    let next = if arm64e { ((raw >> 51) & 0x7ff) * 8 } else { ((raw >> 51) & 0xfff) * 4 };
                    if arm64e {
                        fixups.push((vm, decode_arm64e(raw, ptr_format)));
                    } else {
                        if (raw >> 63) & 1 == 1 {
                            fixups.push((vm, Fixup::Bind { import: (raw & 0xff_ffff) as u32, addend: ((raw >> 24) & 0xff) as i64 }));
                        } else {
                            let target = raw & 0xf_ffff_ffff;
                            let high8 = ((raw >> 36) & 0xff) as u8;
                            fixups.push((vm, Fixup::Rebase { target, high8, is_offset: ptr_format == 6 }));
                        }
                    }
                    if next == 0 {
                        break;
                    }
                    vm += next;
                }
            }
        }
        Ok(Some(ChainedFixups { imports, fixups }))
    }
}

pub fn decode_arm64e(raw: u64, ptr_format: u16) -> Fixup {
    let auth = (raw >> 63) & 1 == 1;
    let is_offset = ptr_format != 1;
    if (raw >> 62) & 1 == 1 {
        let ordinal = if ptr_format == 12 { raw & 0xff_ffff } else { raw & 0xffff } as u32;
        let addend = if auth { 0 } else { ((((raw >> 32) & 0x7_ffff) as i64) << 45) >> 45 };
        Fixup::Bind { import: ordinal, addend }
    } else if auth {
        Fixup::Rebase { target: raw & 0xffff_ffff, high8: 0, is_offset }
    } else {
        Fixup::Rebase { target: raw & 0x7ff_ffff_ffff, high8: ((raw >> 43) & 0xff) as u8, is_offset }
    }
}

pub fn fmt_version(v: u32) -> String {
    format!("{}.{}.{}", v >> 16, (v >> 8) & 0xff, v & 0xff)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decodes_arm64e_chained_pointers() {
        let auth_rebase = 1u64 << 63 | 5 << 51 | 1 << 49 | 0x1234;
        assert_eq!(decode_arm64e(auth_rebase, 12), Fixup::Rebase { target: 0x1234, high8: 0, is_offset: true });
        let plain_rebase = 0xab_u64 << 43 | 0x4000;
        assert_eq!(decode_arm64e(plain_rebase, 1), Fixup::Rebase { target: 0x4000, high8: 0xab, is_offset: false });
        let bind = 1u64 << 62 | 0x7_ffff << 32 | 0x12_3456;
        assert_eq!(decode_arm64e(bind, 12), Fixup::Bind { import: 0x12_3456, addend: -1 });
        let auth_bind = 1u64 << 63 | 1 << 62 | 7 << 32 | 0x1_0002;
        assert_eq!(decode_arm64e(auth_bind, 1), Fixup::Bind { import: 2, addend: 0 });
    }

    #[test]
    fn parses_hello() {
        let d = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/hello_arm64_ios")).unwrap();
        let m = MachO::parse(&d).unwrap();
        assert_eq!(m.platform_name(), "iOS");
        assert_eq!(m.entry_vmaddr(), Some(0x1_0000_4000));
        assert!(!m.is_arm64e() && !m.is_encrypted());
        assert_eq!(m.fixups, FixupKind::DyldInfo);
    }
}

