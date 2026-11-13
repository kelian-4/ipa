use crate::ws::{Link, Ws};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::mpsc;
use std::time::Duration;

pub struct Conn {
    pub udp: bool,
    pub ws: bool,
    pub host: String,
    pub port: u16,
    pub path: String,
    pub state: (u64, u64),
    pub recv: Vec<(u64, u64)>,
    pub inbox: VecDeque<Vec<u8>>,
    pub link: Option<Link>,
    pub pending: Option<mpsc::Receiver<Result<Link, String>>>,
}

impl Conn {
    pub fn new(host: String, port: u16, path: String, udp: bool, ws: bool) -> Conn {
        Conn { udp, ws, host, port, path, state: (0, 0), recv: Vec::new(), inbox: VecDeque::new(), link: None, pending: None }
    }

    pub fn start(&mut self) {
        let (host, port, path, udp, ws) = (self.host.clone(), self.port, self.path.clone(), self.udp, self.ws);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || { tx.send(open(&host, port, &path, udp, ws)).ok(); });
        self.pending = Some(rx);
    }
}

fn open(host: &str, port: u16, path: &str, udp: bool, ws: bool) -> Result<Link, String> {
    if udp { return open_udp(host, port); }
    if ws { return Ws::connect(host, port, path).map(Ws::into_link); }
    open_tcp(host, port)
}

fn open_udp(host: &str, port: u16) -> Result<Link, String> {
    let addr = (host, port).to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("adresse introuvable")?;
    let bind = if addr.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
    let sock = UdpSocket::bind(bind).map_err(|e| e.to_string())?;
    sock.connect(addr).map_err(|e| e.to_string())?;
    let rd = sock.try_clone().map_err(|e| e.to_string())?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut b = vec![0u8; 65536];
        while let Ok(n) = rd.recv(&mut b) { if tx.send(b[..n].to_vec()).is_err() { break } }
    });
    Ok(Link { rx, send: Box::new(move |d| { sock.send(d).ok(); }) })
}

fn open_tcp(host: &str, port: u16) -> Result<Link, String> {
    let addr = (host, port).to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("adresse introuvable")?;
    let s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|e| e.to_string())?;
    s.set_nodelay(true).ok();
    let mut rd = s.try_clone().map_err(|e| e.to_string())?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut b = vec![0u8; 65536];
        while let Ok(n) = rd.read(&mut b) { if n == 0 || tx.send(b[..n].to_vec()).is_err() { break } }
    });
    let mut w = s;
    Ok(Link { rx, send: Box::new(move |d| { w.write_all(d).ok(); }) })
}
