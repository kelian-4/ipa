//! Couche « libSystem + runtimes » fournie à l'invité. Chaque import non résolu du Mach-O
//! devient un trampoline ; ici se trouvent les implémentations côté hôte (HLE).
use crate::emu::Host;
use unicorn_engine::{RegisterARM64 as R, Unicorn};

pub type Uc<'a> = Unicorn<'a, Host>;

pub enum Action {
    Ret(u64),
    Void,
    /// Appelle une fonction invitée puis revient à l'appelant d'origine (x0 = résultat de la fonction).
    Call { target: u64, args: [u64; 4] },
}

pub type Handler = fn(&mut Uc) -> Action;

pub fn x(uc: &Uc, n: u32) -> u64 {
    uc.reg_read(R::X0 as i32 + n as i32).unwrap()
}
pub fn rd_u64(uc: &Uc, a: u64) -> u64 {
    let mut b = [0u8; 8];
    uc.mem_read(a, &mut b).unwrap_or(());
    u64::from_le_bytes(b)
}
pub fn wr_u64(uc: &mut Uc, a: u64, v: u64) {
    uc.mem_write(a, &v.to_le_bytes()).ok();
}
pub fn rd_cstr(uc: &Uc, mut a: u64) -> String {
    let mut s = Vec::new();
    while s.len() < 4096 {
        let mut b = [0u8; 1];
        if uc.mem_read(a, &mut b).is_err() || b[0] == 0 {
            break;
        }
        s.push(b[0]);
        a += 1;
    }
    String::from_utf8_lossy(&s).into_owned()
}

pub fn alloc(uc: &mut Uc, size: u64, align: u64) -> u64 {
    let h = uc.get_data_mut();
    let a = align.max(16);
    let p = (h.heap_next + a - 1) & !(a - 1);
    h.heap_next = p + size.max(1);
    h.sizes.insert(p, size);
    p
}

pub fn lookup(name: &str) -> Option<Handler> {
    Some(match name {
        // --- libSystem : mémoire ---
        "___chkstk_darwin" => |_| Action::Void,
        "_malloc" => |uc| { let n = x(uc, 0); Action::Ret(alloc(uc, n, 16)) },
        "_calloc" => |uc| { let n = x(uc, 0) * x(uc, 1); Action::Ret(alloc(uc, n, 16)) },
        "_free" => |_| Action::Void,
        "_realloc" => |uc| {
            let (old, n) = (x(uc, 0), x(uc, 1));
            let p = alloc(uc, n, 16);
            if old != 0 {
                let osz = uc.get_data_mut().sizes.get(&old).copied().unwrap_or(0).min(n);
                let mut buf = vec![0u8; osz as usize];
                uc.mem_read(old, &mut buf).ok();
                uc.mem_write(p, &buf).ok();
            }
            Action::Ret(p)
        },
        "_memcpy" | "_memmove" => |uc| {
            let (d, s, n) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let mut buf = vec![0u8; n as usize];
            uc.mem_read(s, &mut buf).ok();
            uc.mem_write(d, &buf).ok();
            Action::Ret(d)
        },
        "_memset" => |uc| {
            let (d, c, n) = (x(uc, 0), x(uc, 1) as u8, x(uc, 2));
            uc.mem_write(d, &vec![c; n as usize]).ok();
            Action::Ret(d)
        },
        "_strlen" => |uc| Action::Ret(rd_cstr(uc, x(uc, 0)).len() as u64),
        "_strcmp" => |uc| {
            let (a, b) = (rd_cstr(uc, x(uc, 0)), rd_cstr(uc, x(uc, 1)));
            Action::Ret(match a.cmp(&b) { std::cmp::Ordering::Less => -1i64 as u64, std::cmp::Ordering::Equal => 0, _ => 1 })
        },
        "_puts" => |uc| {
            let s = rd_cstr(uc, x(uc, 0));
            let h = uc.get_data_mut();
            h.stdout.extend_from_slice(s.as_bytes());
            h.stdout.push(b'\n');
            Action::Ret(1)
        },
        "_exit" => |uc| { let c = x(uc, 0) as i32; let h = uc.get_data_mut(); h.exit = Some(c); uc.emu_stop().ok(); Action::Void },
        // --- Swift runtime (premières briques) ---
        "_swift_allocObject" => |uc| {
            let (meta, size, mask) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let p = alloc(uc, size.max(16), mask + 1);
            wr_u64(uc, p, meta);
            wr_u64(uc, p + 8, 1); // refcount inline fictif
            Action::Ret(p)
        },
        "_swift_retain" | "_swift_release" | "_swift_bridgeObjectRetain" | "_swift_bridgeObjectRelease"
        | "_swift_unknownObjectRetain" | "_swift_unknownObjectRelease" | "_swift_beginAccess" | "_swift_endAccess" => |uc| Action::Ret(x(uc, 0)),
        "_swift_once" => |uc| {
            // swift_once(predicate*, fn, ctx) : appelle fn(ctx) une seule fois
            let (pred, f, ctx) = (x(uc, 0), x(uc, 1), x(uc, 2));
            if rd_u64(uc, pred) as u32 == 0xffff_ffff || rd_u64(uc, pred) & 0xffff_ffff == 1 {
                return Action::Void;
            }
            wr_u64(uc, pred, 1);
            Action::Call { target: f, args: [ctx, 0, 0, 0] }
        },
        _ => return None,
    })
}
