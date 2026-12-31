use crate::dyldcache::{Cache, CacheError};

pub struct SelectorTable {
    addr: u64,
    cap: u32,
    occupied: u32,
    shift: u32,
    mask: u32,
    salt: u64,
    scramble: [u32; 256],
    tab: Vec<u8>,
}

fn mix(a: &mut u64, b: &mut u64, c: &mut u64) {
    *a = a.wrapping_sub(*b).wrapping_sub(*c) ^ (*c >> 43);
    *b = b.wrapping_sub(*c).wrapping_sub(*a) ^ (*a << 9);
    *c = c.wrapping_sub(*a).wrapping_sub(*b) ^ (*b >> 8);
    *a = a.wrapping_sub(*b).wrapping_sub(*c) ^ (*c >> 38);
    *b = b.wrapping_sub(*c).wrapping_sub(*a) ^ (*a << 23);
    *c = c.wrapping_sub(*a).wrapping_sub(*b) ^ (*b >> 5);
    *a = a.wrapping_sub(*b).wrapping_sub(*c) ^ (*c >> 35);
    *b = b.wrapping_sub(*c).wrapping_sub(*a) ^ (*a << 49);
    *c = c.wrapping_sub(*a).wrapping_sub(*b) ^ (*b >> 11);
    *a = a.wrapping_sub(*b).wrapping_sub(*c) ^ (*c >> 12);
    *b = b.wrapping_sub(*c).wrapping_sub(*a) ^ (*a << 18);
    *c = c.wrapping_sub(*a).wrapping_sub(*b) ^ (*b >> 22);
}

pub fn lookup8(key: &[u8], level: u64) -> u64 {
    let (mut a, mut b, mut c) = (level, level, 0x9e37_79b9_7f4a_7c13u64);
    let n = key.len() as u64;
    let mut k = key;
    let word = |s: &[u8]| u64::from_le_bytes(s[..8].try_into().unwrap());
    while k.len() >= 24 {
        a = a.wrapping_add(word(&k[0..8]));
        b = b.wrapping_add(word(&k[8..16]));
        c = c.wrapping_add(word(&k[16..24]));
        mix(&mut a, &mut b, &mut c);
        k = &k[24..];
    }
    c = c.wrapping_add(n);
    for (j, &x) in k.iter().enumerate() {
        let x = x as u64;
        match j {
            0..=7 => a = a.wrapping_add(x << (8 * j)),
            8..=15 => b = b.wrapping_add(x << (8 * (j - 8))),
            _ => c = c.wrapping_add(x << (8 * (j - 15))),
        }
    }
    mix(&mut a, &mut b, &mut c);
    c
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

impl SelectorTable {
    pub fn open(cache: &Cache, addr: u64) -> Result<Self, CacheError> {
        let h = cache.read_range(addr, 32 + 1024)?;
        let cap = u32_at(&h, 4);
        let occupied = u32_at(&h, 8);
        let shift = u32_at(&h, 12);
        let mask = u32_at(&h, 16);
        let salt = u64::from_le_bytes(h[24..32].try_into().unwrap());
        let mut scramble = [0u32; 256];
        for (i, s) in scramble.iter_mut().enumerate() {
            *s = u32_at(&h, 32 + 4 * i);
        }
        let tab = cache.read_range(addr + 32 + 1024, mask as usize + 1)?;
        Ok(SelectorTable { addr, cap, occupied, shift, mask, salt, scramble, tab })
    }

    pub fn lookup(&self, cache: &Cache, name: &[u8]) -> Option<u64> {
        self.lookup_index(cache, name).map(|(_, s)| s)
    }

    pub fn payload_start(&self) -> u64 {
        let end = self.addr + 32 + 1024 + self.mask as u64 + 1 + self.cap as u64 * 5;
        (end + 7) & !7
    }

    pub fn occupied(&self) -> u32 {
        self.occupied
    }

    pub fn capacity(&self) -> u32 {
        self.cap
    }

    pub fn lookup_index(&self, cache: &Cache, name: &[u8]) -> Option<(u32, u64)> {
        if name.is_empty() {
            return None;
        }
        let v = lookup8(name, self.salt);
        let idx = ((v >> self.shift) as u32) ^ self.scramble[self.tab[(v & self.mask as u64) as usize] as usize];
        if idx >= self.cap {
            return None;
        }
        let checks = self.addr + 32 + 1024 + self.mask as u64 + 1;
        let want = ((name[0] & 7) << 5) | (name.len() as u8 & 0x1f);
        if cache.read_range(checks + idx as u64, 1).ok()?[0] != want {
            return None;
        }
        let offs = checks + self.cap as u64;
        let o = u32_at(&cache.read_range(offs + 4 * idx as u64, 4).ok()?, 0) as i32;
        let s = self.addr.wrapping_add(o as i64 as u64);
        let got = cache.read_range(s, name.len() + 1).ok()?;
        (&got[..name.len()] == name && got[name.len()] == 0).then_some((idx, s))
    }
}

#[cfg(test)]
mod tests {
    use super::lookup8;

    #[test]
    fn lookup8_est_deterministe_et_sensible_au_sel() {
        let a = lookup8(b"alloc", 0xbe1e08c472873569);
        assert_eq!(a, lookup8(b"alloc", 0xbe1e08c472873569));
        assert_ne!(a, lookup8(b"alloc", 1));
        assert_ne!(a, lookup8(b"allod", 0xbe1e08c472873569));
    }

    #[test]
    fn lookup8_traite_les_cles_longues() {
        let long: Vec<u8> = (0..60u8).collect();
        assert_ne!(lookup8(&long, 7), lookup8(&long[..59], 7));
    }

    #[test]
    #[ignore]
    fn selecteurs_du_vrai_cache() {
        let p = std::env::var("IPART_DYLD_CACHE").unwrap();
        let c = crate::dyldcache::Cache::open(std::path::Path::new(&p)).unwrap();
        let hdr = c.read_range(c.base() + 0x1d0, 8).unwrap();
        let opt = c.base() + u64::from_le_bytes(hdr[..8].try_into().unwrap());
        let f = c.read_range(opt + 24, 8).unwrap();
        let t = super::SelectorTable::open(&c, c.base() + u64::from_le_bytes(f[..8].try_into().unwrap())).unwrap();
        for n in ["alloc", "dealloc", "init", "release", "URLForResource:withExtension:subdirectory:inBundle:"] {
            let a = t.lookup(&c, n.as_bytes()).unwrap_or_else(|| panic!("{n}"));
            assert_eq!(&c.read_range(a, n.len()).unwrap(), n.as_bytes());
        }
        assert!(t.lookup(&c, b"selecteurInexistantXYZ").is_none());
    }
}
