//! Spike 1 : exécute un Mach-O arm64 (iOS) en intégralité dans un processus Linux,
//! en interceptant `svc #0x80` (numéro de syscall Darwin dans x16).
use macho::MachO;
use unicorn_engine::{Arch, Mode, Prot, RegisterARM64 as R, Unicorn};

const PAGE: u64 = 0x4000; // pages 16 KB côté invité
const STACK_TOP: u64 = 0x1_6f00_0000;
const STACK_SIZE: u64 = 0x80_0000;

#[derive(Default)]
pub struct Sys {
    pub exit: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub log: Vec<String>,
}

fn align_up(v: u64, a: u64) -> u64 {
    (v + a - 1) & !(a - 1)
}

pub fn run(m: &MachO, trace: bool) -> Result<Sys, Box<dyn std::error::Error>> {
    let mut uc = Unicorn::new_with_data(Arch::ARM64, Mode::LITTLE_ENDIAN, Sys::default())?;
    // 1. Segments : mappés en 4 KB alignés sur 16 KB, __PAGEZERO ignoré (non mappé = faute si déréférencé).
    for s in m.segments.iter().filter(|s| s.name != "__PAGEZERO" && s.vmsize > 0) {
        uc.mem_map(s.vmaddr, align_up(s.vmsize, PAGE), Prot::ALL)?;
        uc.mem_write(s.vmaddr, m.segment_bytes(s)?)?;
    }
    // 2. Pile.
    uc.mem_map(STACK_TOP - STACK_SIZE, STACK_SIZE, Prot::READ | Prot::WRITE)?;
    uc.reg_write(R::SP, STACK_TOP - 0x100)?;
    // 3. TLS minimal (tpidrro_el0 : pointeur de TSD), zone dédiée.
    uc.mem_map(0x1_7000_0000, PAGE, Prot::READ | Prot::WRITE)?;
    uc.reg_write(R::TPIDRRO_EL0, 0x1_7000_0000)?;

    // 4. Interception des appels système Darwin.
    uc.add_intr_hook(move |uc, _intno| {
        let num = uc.reg_read(R::X16).unwrap() as i64;
        let (x0, x1, x2) = (
            uc.reg_read(R::X0).unwrap(),
            uc.reg_read(R::X1).unwrap(),
            uc.reg_read(R::X2).unwrap(),
        );
        if trace {
            uc.get_data_mut().log.push(format!("svc x16={num} x0={x0:#x} x1={x1:#x} x2={x2:#x}"));
        }
        let ret: i64 = match num {
            1 => {
                // exit(status)
                uc.get_data_mut().exit = Some(x0 as i32);
                uc.emu_stop().ok();
                0
            }
            4 => {
                // write(fd, buf, len)
                let mut buf = vec![0u8; x2 as usize];
                if uc.mem_read(x1, &mut buf).is_err() {
                    14 // EFAULT
                } else {
                    let d = uc.get_data_mut();
                    match x0 {
                        1 => d.stdout.extend_from_slice(&buf),
                        2 => d.stderr.extend_from_slice(&buf),
                        _ => {}
                    }
                    x2 as i64
                }
            }
            20 => std::process::id() as i64, // getpid
            n => {
                uc.get_data_mut().log.push(format!("syscall non implémenté: {n}"));
                78 // ENOSYS
            }
        };
        uc.reg_write(R::X0, ret as u64).ok();
    })?;

    let entry = m.entry_vmaddr().ok_or("pas de LC_MAIN (binaire sans point d'entrée)")?;
    let res = uc.emu_start(entry, 0, 0, 0);
    let pc = uc.reg_read(R::PC).unwrap_or(0);
    let mut sys = std::mem::take(uc.get_data_mut());
    if let Err(e) = res {
        if sys.exit.is_none() {
            sys.log.push(format!("arrêt CPU: {e:?} à pc={pc:#x}"));
        }
    }
    Ok(sys)
}
