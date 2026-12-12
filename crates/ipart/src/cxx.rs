use crate::hle::{alloc, rd_cstr, rd_u64, wr_u64, x, Action, Uc};

fn read_u8(uc: &Uc, a: u64) -> u8 {
    let mut b = [0u8; 1];
    uc.mem_read(a, &mut b).ok();
    b[0]
}

pub fn string_read(uc: &Uc, s: u64) -> Vec<u8> {
    let last = read_u8(uc, s + 23);
    let (ptr, len) = if last & 0x80 != 0 { (rd_u64(uc, s), rd_u64(uc, s + 8) as usize) } else { (s, last as usize) };
    let mut b = vec![0u8; len.min(1 << 26)];
    uc.mem_read(ptr, &mut b).ok();
    b
}

pub fn string_write(uc: &mut Uc, s: u64, bytes: &[u8]) {
    let last = read_u8(uc, s + 23);
    let long = last & 0x80 != 0;
    let cap = if long { rd_u64(uc, s + 16) & 0x7fff_ffff_ffff_ffff } else { 22 };
    let n = bytes.len() as u64;
    if n <= 22 && !long {
        let mut b = [0u8; 24];
        b[..bytes.len()].copy_from_slice(bytes);
        b[23] = n as u8;
        uc.mem_write(s, &b).ok();
        return;
    }
    let ptr = if long && n < cap {
        rd_u64(uc, s)
    } else {
        let newcap = (n + 1).max(cap * 2).next_multiple_of(16);
        let p = alloc(uc, newcap, 16);
        wr_u64(uc, s + 16, (newcap - 1) | (1 << 63));
        wr_u64(uc, s, p);
        p
    };
    let mut data = bytes.to_vec();
    data.push(0);
    uc.mem_write(ptr, &data).ok();
    wr_u64(uc, s + 8, n);
    if !long {
        let mut tail = [0u8; 1];
        tail[0] = 0x80;
        uc.mem_write(s + 23, &tail).ok();
    }
}

pub fn string_append_cstr(uc: &mut Uc) -> Action {
    let s = x(uc, 0);
    let mut cur = string_read(uc, s);
    cur.extend(rd_cstr(uc, x(uc, 1)).into_bytes());
    string_write(uc, s, &cur);
    Action::Ret(s)
}

pub fn string_append_n(uc: &mut Uc) -> Action {
    let s = x(uc, 0);
    let n = x(uc, 2) as usize;
    let mut add = vec![0u8; n.min(1 << 26)];
    uc.mem_read(x(uc, 1), &mut add).ok();
    let mut cur = string_read(uc, s);
    cur.extend(add);
    string_write(uc, s, &cur);
    Action::Ret(s)
}

fn to_string_with(uc: &mut Uc, text: String) -> Action {
    let out = uc.reg_read(unicorn_engine::RegisterARM64::X8).unwrap_or(0);
    uc.mem_write(out, &[0u8; 24]).ok();
    string_write(uc, out, text.as_bytes());
    Action::Void
}

pub fn to_string_i32(uc: &mut Uc) -> Action { let v = x(uc, 0) as u32 as i32; to_string_with(uc, v.to_string()) }
pub fn to_string_u32(uc: &mut Uc) -> Action { let v = x(uc, 0) as u32; to_string_with(uc, v.to_string()) }
pub fn to_string_i64(uc: &mut Uc) -> Action { let v = x(uc, 0) as i64; to_string_with(uc, v.to_string()) }
pub fn to_string_u64(uc: &mut Uc) -> Action { let v = x(uc, 0); to_string_with(uc, v.to_string()) }

fn va_u64(uc: &Uc, va: &mut u64) -> u64 {
    let v = rd_u64(uc, *va);
    *va += 8;
    v
}

pub fn format_c(uc: &mut Uc, fmt: &str, mut va: u64) -> Vec<u8> {
    let b = fmt.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'%' { out.push(b[i]); i += 1; continue; }
        i += 1;
        let mut left = false;
        let mut zero = false;
        let mut plus = false;
        while i < b.len() && matches!(b[i], b'-' | b'0' | b'+' | b' ' | b'#') {
            match b[i] { b'-' => left = true, b'0' => zero = true, b'+' => plus = true, _ => {} }
            i += 1;
        }
        let mut width = 0usize;
        if i < b.len() && b[i] == b'*' { width = va_u64(uc, &mut va) as i32 as usize; i += 1; }
        while i < b.len() && b[i].is_ascii_digit() { width = width * 10 + (b[i] - b'0') as usize; i += 1; }
        let mut prec: Option<usize> = None;
        if i < b.len() && b[i] == b'.' {
            i += 1;
            let mut p = 0usize;
            if i < b.len() && b[i] == b'*' { p = va_u64(uc, &mut va) as i32 as usize; i += 1; }
            while i < b.len() && b[i].is_ascii_digit() { p = p * 10 + (b[i] - b'0') as usize; i += 1; }
            prec = Some(p);
        }
        let mut long = 0;
        while i < b.len() && matches!(b[i], b'l' | b'h' | b'z' | b'j' | b't' | b'q' | b'L') {
            if matches!(b[i], b'l' | b'z' | b'j' | b't' | b'q') { long += 1; }
            i += 1;
        }
        if i >= b.len() { break; }
        let c = b[i];
        i += 1;
        let body: String = match c {
            b'%' => "%".into(),
            b'd' | b'i' => {
                let v = va_u64(uc, &mut va);
                let n = if long > 0 { v as i64 } else { v as u32 as i32 as i64 };
                if plus && n >= 0 { format!("+{n}") } else { n.to_string() }
            }
            b'u' => { let v = va_u64(uc, &mut va); if long > 0 { v.to_string() } else { (v as u32).to_string() } }
            b'x' => { let v = va_u64(uc, &mut va); if long > 0 { format!("{v:x}") } else { format!("{:x}", v as u32) } }
            b'X' => { let v = va_u64(uc, &mut va); if long > 0 { format!("{v:X}") } else { format!("{:X}", v as u32) } }
            b'o' => { let v = va_u64(uc, &mut va); format!("{v:o}") }
            b'p' => { let v = va_u64(uc, &mut va); format!("0x{v:x}") }
            b'c' => { let v = va_u64(uc, &mut va); ((v as u8) as char).to_string() }
            b's' => {
                let p = va_u64(uc, &mut va);
                let s = if p == 0 { "(null)".to_string() } else { rd_cstr(uc, p) };
                match prec { Some(n) => s.chars().take(n).collect(), None => s }
            }
            b'f' | b'F' | b'e' | b'g' | b'G' => {
                let v = f64::from_bits(va_u64(uc, &mut va));
                match c {
                    b'f' | b'F' => format!("{:.*}", prec.unwrap_or(6), v),
                    b'e' => format!("{:.*e}", prec.unwrap_or(6), v),
                    _ => { let s = format!("{v}"); s }
                }
            }
            _ => String::new(),
        };
        let pad = width.saturating_sub(body.chars().count());
        if left { out.extend(body.bytes()); out.extend(std::iter::repeat(b' ').take(pad)); }
        else if zero && !matches!(c, b's' | b'c') { let (sign, digits) = if body.starts_with(['-', '+']) { body.split_at(1) } else { ("", body.as_str()) }; out.extend(sign.bytes()); out.extend(std::iter::repeat(b'0').take(pad)); out.extend(digits.bytes()); }
        else { out.extend(std::iter::repeat(b' ').take(pad)); out.extend(body.bytes()); }
    }
    out
}

fn store_formatted(uc: &mut Uc, buf: u64, cap: u64, bytes: &[u8]) -> Action {
    if cap > 0 && buf != 0 {
        let n = bytes.len().min(cap as usize - 1);
        let mut d = bytes[..n].to_vec();
        d.push(0);
        uc.mem_write(buf, &d).ok();
    }
    Action::Ret(bytes.len() as u64)
}

pub fn vsnprintf(uc: &mut Uc) -> Action {
    let fmt = rd_cstr(uc, x(uc, 2));
    let bytes = format_c(uc, &fmt, x(uc, 3));
    store_formatted(uc, x(uc, 0), x(uc, 1), &bytes)
}

pub fn snprintf(uc: &mut Uc) -> Action {
    let fmt = rd_cstr(uc, x(uc, 2));
    let sp = uc.reg_read(unicorn_engine::RegisterARM64::SP).unwrap_or(0);
    let bytes = format_c(uc, &fmt, sp);
    store_formatted(uc, x(uc, 0), x(uc, 1), &bytes)
}

pub fn sprintf(uc: &mut Uc) -> Action {
    let fmt = rd_cstr(uc, x(uc, 1));
    let sp = uc.reg_read(unicorn_engine::RegisterARM64::SP).unwrap_or(0);
    let bytes = format_c(uc, &fmt, sp);
    store_formatted(uc, x(uc, 0), u64::MAX / 2, &bytes)
}

pub fn string_push_back(uc: &mut Uc) -> Action {
    let s = x(uc, 0);
    let mut cur = string_read(uc, s);
    cur.push(x(uc, 1) as u8);
    string_write(uc, s, &cur);
    Action::Void
}

pub fn string_reserve(uc: &mut Uc) -> Action {
    let s = x(uc, 0);
    let n = x(uc, 1);
    let cur = string_read(uc, s);
    let last = read_u8(uc, s + 23);
    let cap = if last & 0x80 != 0 { rd_u64(uc, s + 16) & 0x7fff_ffff_ffff_ffff } else { 22 };
    if n > cap && n > 22 {
        let newcap = (n + 1).next_multiple_of(16);
        let p = alloc(uc, newcap, 16);
        let mut d = cur.clone();
        d.push(0);
        uc.mem_write(p, &d).ok();
        wr_u64(uc, s, p);
        wr_u64(uc, s + 8, cur.len() as u64);
        wr_u64(uc, s + 16, (newcap - 1) | (1 << 63));
    }
    Action::Void
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicorn_engine::unicorn_const::{Arch, Mode, Prot};
    use unicorn_engine::{RegisterARM64 as R, Unicorn};

    const BASE: u64 = 0x1000_0000;

    fn emu() -> Uc<'static> {
        let mut uc = Unicorn::new_with_data(Arch::ARM64, Mode::LITTLE_ENDIAN, crate::emu::Host::default()).unwrap();
        uc.mem_map(BASE, 0x40_0000, Prot::ALL).unwrap();
        uc.get_data_mut().heap_next = BASE + 0x20_0000;
        uc
    }

    fn put_cstr(uc: &mut Uc, at: u64, s: &str) {
        let mut b = s.as_bytes().to_vec();
        b.push(0);
        uc.mem_write(at, &b).unwrap();
    }

    #[test]
    fn a_short_string_stays_inline_and_a_long_one_moves_to_the_heap() {
        let mut uc = emu();
        let s = BASE;
        uc.mem_write(s, &[0u8; 24]).unwrap();
        string_write(&mut uc, s, b"abc");
        assert_eq!(string_read(&uc, s), b"abc");
        assert_eq!(read_u8(&uc, s + 23), 3);
        let long = b"a string that is longer than twenty-two bytes";
        string_write(&mut uc, s, long);
        assert_eq!(string_read(&uc, s), long);
        assert!(read_u8(&uc, s + 23) & 0x80 != 0);
        string_write(&mut uc, s, b"x");
        assert_eq!(string_read(&uc, s), b"x");
    }

    #[test]
    fn append_and_push_back_extend_the_string() {
        let mut uc = emu();
        let s = BASE;
        uc.mem_write(s, &[0u8; 24]).unwrap();
        put_cstr(&mut uc, BASE + 0x100, "hello ");
        uc.reg_write(R::X0, s).unwrap();
        uc.reg_write(R::X1, BASE + 0x100).unwrap();
        string_append_cstr(&mut uc);
        uc.reg_write(R::X0, s).unwrap();
        uc.reg_write(R::X1, b'!' as u64).unwrap();
        string_push_back(&mut uc);
        assert_eq!(string_read(&uc, s), b"hello !");
    }

    #[test]
    fn to_string_writes_the_decimal_text_into_the_return_slot() {
        let mut uc = emu();
        uc.reg_write(R::X0, (-42i32) as u32 as u64).unwrap();
        uc.reg_write(R::X8, BASE + 0x200).unwrap();
        to_string_i32(&mut uc);
        assert_eq!(string_read(&uc, BASE + 0x200), b"-42");
    }

    #[test]
    fn snprintf_formats_integers_strings_and_truncates_to_the_capacity() {
        let mut uc = emu();
        put_cstr(&mut uc, BASE + 0x100, "%s:%05d:%x");
        put_cstr(&mut uc, BASE + 0x180, "ab");
        let sp = BASE + 0x1000;
        uc.reg_write(R::SP, sp).unwrap();
        uc.mem_write(sp, &[BASE + 0x180, 42, 255].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        uc.reg_write(R::X0, BASE + 0x300).unwrap();
        uc.reg_write(R::X1, 64).unwrap();
        uc.reg_write(R::X2, BASE + 0x100).unwrap();
        let ret = snprintf(&mut uc);
        assert!(matches!(ret, Action::Ret(11)));
        assert_eq!(rd_cstr(&uc, BASE + 0x300), "ab:00042:ff");
        uc.reg_write(R::X1, 4).unwrap();
        snprintf(&mut uc);
        assert_eq!(rd_cstr(&uc, BASE + 0x300), "ab:");
    }
}
