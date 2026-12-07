#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Sym(u64),
    Std(u8),
    Named(u8),
    Bound(Box<Ty>, Vec<Vec<Ty>>),
    Optional(Box<Ty>),
    Tuple(Vec<Ty>),
    Func,
    Opaque { desc: u64, args: Vec<Ty> },
    Param(usize, usize),
    AnyObject,
    Any,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
enum Nd {
    T(Ty),
    Empty,
    First,
    Ident,
    Module,
    OpaqueRef(u64),
    Marker,
    Variadic,
}

pub struct Ref {
    pub desc: u64,
    pub opaque: bool,
}

struct Parser<'a> {
    text: &'a [u8],
    pos: usize,
    stack: Vec<Nd>,
    subs: Vec<Nd>,
    resolve: &'a mut dyn FnMut(usize, u8) -> Option<Ref>,
}

fn is_digit(c: u8) -> bool {
    c.is_ascii_digit()
}

impl<'a> Parser<'a> {
    fn peek(&self) -> u8 {
        self.text.get(self.pos).copied().unwrap_or(0)
    }

    fn next(&mut self) -> u8 {
        let c = self.peek();
        if self.pos < self.text.len() {
            self.pos += 1;
        }
        c
    }

    fn next_if(&mut self, c: u8) -> bool {
        if self.peek() == c {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn natural(&mut self) -> Option<usize> {
        if !is_digit(self.peek()) {
            return None;
        }
        let mut n = 0usize;
        while is_digit(self.peek()) {
            n = n.checked_mul(10)?.checked_add((self.next() - b'0') as usize)?;
            if n > 1 << 24 {
                return None;
            }
        }
        Some(n)
    }

    fn index(&mut self) -> Option<usize> {
        if self.next_if(b'_') {
            return Some(0);
        }
        let n = self.natural()?;
        if self.next_if(b'_') {
            Some(n + 1)
        } else {
            None
        }
    }

    fn sub(&mut self, n: Nd) {
        self.subs.push(n);
    }

    fn pop_type(&mut self) -> Option<Ty> {
        match self.stack.last() {
            Some(Nd::T(_)) => match self.stack.pop() {
                Some(Nd::T(t)) => Some(t),
                _ => None,
            },
            _ => None,
        }
    }

    fn pop_kind(&mut self, k: &Nd) -> bool {
        if self.stack.last() == Some(k) {
            self.stack.pop();
            true
        } else {
            false
        }
    }

    fn lists(&mut self) -> Option<Vec<Vec<Ty>>> {
        let mut all = vec![];
        loop {
            let mut l = vec![];
            while let Some(t) = self.pop_type() {
                l.push(t);
            }
            l.reverse();
            all.push(l);
            if self.pop_kind(&Nd::Empty) {
                break;
            }
            if !self.pop_kind(&Nd::First) {
                return None;
            }
        }
        Some(all)
    }

    fn any_generic(&mut self, kind: u8) -> Option<Nd> {
        if !self.pop_kind(&Nd::Ident) {
            return None;
        }
        if !self.pop_kind(&Nd::Ident) && !self.pop_kind(&Nd::Module) {
            self.pop_type();
        }
        let n = Nd::T(Ty::Named(kind));
        self.sub(n.clone());
        Some(n)
    }

    fn multi_substitutions(&mut self) -> Option<Nd> {
        let mut repeat: i64 = -1;
        loop {
            let c = self.next();
            if c == 0 {
                return None;
            }
            if c.is_ascii_lowercase() {
                let n = self.push_multi(repeat, (c - b'a') as usize)?;
                self.stack.push(n);
                repeat = -1;
                continue;
            }
            if c.is_ascii_uppercase() {
                return self.push_multi(repeat, (c - b'A') as usize);
            }
            if c == b'_' {
                let idx = (repeat + 27) as usize;
                return self.subs.get(idx).cloned();
            }
            self.pos -= 1;
            repeat = self.natural()? as i64;
        }
    }

    fn push_multi(&mut self, repeat: i64, idx: usize) -> Option<Nd> {
        if repeat > 1024 {
            return None;
        }
        let n = self.subs.get(idx)?.clone();
        let mut r = repeat;
        while r > 1 {
            self.stack.push(n.clone());
            r -= 1;
        }
        Some(n)
    }

    fn standard(&mut self) -> Option<Nd> {
        match self.next() {
            b'o' | b'C' => Some(Nd::Module),
            b'g' => {
                let t = self.pop_type()?;
                let n = Nd::T(Ty::Optional(Box::new(t)));
                self.sub(n.clone());
                Some(n)
            }
            _ => {
                self.pos -= 1;
                let repeat = self.natural().unwrap_or(1);
                self.next_if(b'c');
                let letter = self.next();
                if letter == 0 {
                    return None;
                }
                let n = Nd::T(Ty::Std(letter));
                for _ in 1..repeat.min(1024) {
                    self.stack.push(n.clone());
                }
                Some(n)
            }
        }
    }

    fn tuple(&mut self) -> Option<Nd> {
        let mut elems = vec![];
        if !self.pop_kind(&Nd::Empty) {
            loop {
                let first = self.pop_kind(&Nd::First);
                self.pop_kind(&Nd::Variadic);
                self.pop_kind(&Nd::Ident);
                elems.push(self.pop_type()?);
                if first {
                    break;
                }
            }
            elems.reverse();
        }
        Some(Nd::T(Ty::Tuple(elems)))
    }

    fn function(&mut self) -> Option<Nd> {
        while self.pop_kind(&Nd::Marker) {}
        if !self.pop_kind(&Nd::Empty) {
            self.pop_type()?;
        }
        if !self.pop_kind(&Nd::Empty) {
            self.pop_type()?;
        }
        Some(Nd::T(Ty::Func))
    }

    fn protocols(&mut self) -> Option<usize> {
        let mut n = 0;
        if !self.pop_kind(&Nd::Empty) {
            loop {
                let first = self.pop_kind(&Nd::First);
                self.pop_type()?;
                n += 1;
                if first {
                    break;
                }
            }
        }
        Some(n)
    }

    fn generic_param(&mut self) -> Option<Ty> {
        if self.next_if(b'd') {
            let depth = self.index()? + 1;
            let index = self.index()?;
            return Some(Ty::Param(depth, index));
        }
        if self.next_if(b'z') {
            return Some(Ty::Param(0, 0));
        }
        Some(Ty::Param(0, self.index()? + 1))
    }

    fn opaque(&mut self) -> Option<Nd> {
        let _index = self.index()?;
        let lists = self.lists()?;
        let desc = match self.stack.pop()? {
            Nd::OpaqueRef(d) => d,
            Nd::T(Ty::Sym(d)) => d,
            _ => return None,
        };
        let mut args = vec![];
        for l in lists.into_iter().rev() {
            args.extend(l);
        }
        let n = Nd::T(Ty::Opaque { desc, args });
        self.sub(n.clone());
        Some(n)
    }

    fn assoc_name(&mut self) {
        self.pop_type();
        self.pop_kind(&Nd::Ident);
    }

    fn assoc_type(&mut self, c: u8) -> Option<Nd> {
        let has_base = matches!(c, b'y' | b'Y' | b'z' | b'Z');
        if matches!(c, b'y' | b'Y') {
            self.generic_param()?;
        }
        if matches!(c, b'x' | b'y' | b'z') {
            self.assoc_name();
        } else {
            loop {
                let first = self.pop_kind(&Nd::First);
                self.assoc_name();
                if first {
                    break;
                }
            }
        }
        if !has_base {
            self.pop_type()?;
        }
        let n = Nd::T(Ty::Other);
        self.sub(n.clone());
        Some(n)
    }

    fn special(&mut self) -> Option<Nd> {
        match self.next() {
            b'l' => {
                self.protocols()?;
                Some(Nd::T(Ty::AnyObject))
            }
            b'E' | b'A' | b'K' | b'f' | b'L' | b'B' | b'C' => self.function(),
            b'o' | b'u' | b'w' => {
                self.pop_type()?;
                Some(Nd::T(Ty::Other))
            }
            _ => None,
        }
    }

    fn operator(&mut self) -> Option<Nd> {
        loop {
            let at = self.pos;
            let c = self.next();
            return match c {
                0xff => continue,
                1 | 2 => {
                    let r = (self.resolve)(at, c)?;
                    self.pos += 4;
                    if r.opaque {
                        Some(Nd::OpaqueRef(r.desc))
                    } else {
                        let n = Nd::T(Ty::Sym(r.desc));
                        self.sub(n.clone());
                        Some(n)
                    }
                }
                b'A' => self.multi_substitutions(),
                b'C' | b'V' | b'O' | b'P' | b'a' => self.any_generic(c),
                b'G' => {
                    let lists = self.lists()?;
                    let base = self.pop_type()?;
                    let n = Nd::T(Ty::Bound(Box::new(base), lists));
                    self.sub(n.clone());
                    Some(n)
                }
                b'S' => self.standard(),
                b'y' => Some(Nd::Empty),
                b'_' => Some(Nd::First),
                b't' => self.tuple(),
                b'c' => self.function(),
                b'K' => Some(Nd::Marker),
                b'd' => Some(Nd::Variadic),
                b'p' => {
                    let n = self.protocols()?;
                    Some(Nd::T(if n == 0 { Ty::Any } else { Ty::Other }))
                }
                b'm' | b'z' => {
                    self.pop_type()?;
                    Some(Nd::T(Ty::Other))
                }
                b'x' => Some(Nd::T(Ty::Param(0, 0))),
                b'q' => Some(Nd::T(self.generic_param()?)),
                b'Q' => match self.next() {
                    b'o' => self.opaque(),
                    q @ (b'x' | b'X' | b'y' | b'Y' | b'z' | b'Z') => self.assoc_type(q),
                    _ => None,
                },
                b'X' => self.special(),
                b's' => Some(Nd::Module),
                b'1'..=b'9' => {
                    self.pos -= 1;
                    let n = self.natural()?;
                    if self.pos + n > self.text.len() {
                        return None;
                    }
                    self.pos += n;
                    let id = Nd::Ident;
                    self.sub(id.clone());
                    Some(id)
                }
                _ => None,
            };
        }
    }
}

pub fn parse_at(text: &[u8], resolve: &mut dyn FnMut(usize, u8) -> Option<Ref>) -> Result<Ty, usize> {
    let mut p = Parser { text, pos: 0, stack: vec![], subs: vec![], resolve };
    while p.pos < text.len() && p.peek() != 0 {
        let at = p.pos;
        match p.operator() {
            Some(n) => p.stack.push(n),
            None => return Err(at),
        }
    }
    p.pop_type().ok_or(p.pos)
}


#[cfg(test)]
mod tests {
    use super::*;

fn parse(text: &[u8], resolve: &mut dyn FnMut(usize, u8) -> Option<Ref>) -> Option<Ty> {
    parse_at(text, resolve).ok()
}

    fn none(_: usize, _: u8) -> Option<Ref> {
        None
    }

    #[test]
    fn optional_of_standard_type() {
        assert_eq!(parse(b"SSSg", &mut none), Some(Ty::Optional(Box::new(Ty::Std(b'S')))));
    }

    #[test]
    fn bound_generic_with_inline_class() {
        let t = parse(b"SDySSSo7UIImageCG", &mut none).unwrap();
        assert_eq!(t, Ty::Bound(Box::new(Ty::Std(b'D')), vec![vec![Ty::Std(b'S'), Ty::Named(b'C')]]));
    }

    #[test]
    fn identifiers_are_substitution_entries() {
        assert!(parse(b"2Aa2BbVAC", &mut none).is_some());
        assert!(parse(b"2Aa2BbVAB", &mut none).is_none());
    }

    #[test]
    fn tuple_elements_in_order() {
        assert_eq!(parse(b"Si_SSt", &mut none), Some(Ty::Tuple(vec![Ty::Std(b'i'), Ty::Std(b'S')])));
    }

    #[test]
    fn opaque_reference_is_not_a_substitution_but_the_opaque_type_is() {
        let mut ok = |text: &[u8]| parse(&[&[2u8, 0, 0, 0, 0][..], text].concat(), &mut |_, _| Some(Ref { desc: 9, opaque: true }));
        assert_eq!(ok(b"ySiQo_AA"), Some(Ty::Opaque { desc: 9, args: vec![Ty::Std(b'i')] }));
        assert_eq!(ok(b"ySiQo_AB"), None);
    }
}
