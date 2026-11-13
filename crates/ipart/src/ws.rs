use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

pub struct Link {
    pub rx: mpsc::Receiver<Vec<u8>>,
    pub send: Box<dyn FnMut(&[u8]) + Send>,
}

pub struct Ws {
    stream: Arc<Mutex<TcpStream>>,
    pub rx: mpsc::Receiver<Vec<u8>>,
}

fn b64(d: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::new();
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() { o.push(T[(n >> (18 - 6 * i) & 63) as usize] as char) } else { o.push('=') }
        }
    }
    o
}

fn entropy() -> [u8; 16] {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1) as u64;
    let mut s = t ^ 0x9E37_79B9_7F4A_7C15;
    let mut o = [0u8; 16];
    for b in o.iter_mut() {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        *b = (s >> 24) as u8;
    }
    o
}

fn frame(op: u8, payload: &[u8]) -> Vec<u8> {
    let mask = &entropy()[..4];
    let mut f = vec![0x80 | op];
    let n = payload.len();
    if n < 126 { f.push(0x80 | n as u8) } else if n < 65536 { f.push(0x80 | 126); f.extend_from_slice(&(n as u16).to_be_bytes()) } else { f.push(0x80 | 127); f.extend_from_slice(&(n as u64).to_be_bytes()) }
    f.extend_from_slice(mask);
    f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    f
}

impl Ws {
    pub fn connect(host: &str, port: u16, path: &str) -> Result<Ws, String> {
        let addr = (host, port).to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("adresse introuvable")?;
        let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|e| e.to_string())?;
        s.set_nodelay(true).ok();
        s.set_read_timeout(Some(Duration::from_secs(3))).ok();
        let key = b64(&entropy());
        let req = format!("GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n");
        s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            s.read_exact(&mut b).map_err(|e| e.to_string())?;
            head.push(b[0]);
            if head.len() > 16384 { return Err("en-tête trop long".into()); }
        }
        if !String::from_utf8_lossy(&head).starts_with("HTTP/1.1 101") { return Err("handshake refusé".into()); }
        s.set_read_timeout(None).ok();
        let (tx, rx) = mpsc::channel();
        let stream = Arc::new(Mutex::new(s.try_clone().map_err(|e| e.to_string())?));
        let pong = stream.clone();
        std::thread::spawn(move || {
            let mut r = s;
            loop {
                let mut h = [0u8; 2];
                if r.read_exact(&mut h).is_err() { break }
                let op = h[0] & 15;
                let mut n = (h[1] & 127) as u64;
                if n == 126 { let mut e = [0u8; 2]; if r.read_exact(&mut e).is_err() { break } n = u16::from_be_bytes(e) as u64 } else if n == 127 { let mut e = [0u8; 8]; if r.read_exact(&mut e).is_err() { break } n = u64::from_be_bytes(e) }
                let mut mask = [0u8; 4];
                let masked = h[1] & 128 != 0;
                if masked && r.read_exact(&mut mask).is_err() { break }
                let mut p = vec![0u8; n as usize];
                if r.read_exact(&mut p).is_err() { break }
                if masked { for (i, b) in p.iter_mut().enumerate() { *b ^= mask[i % 4] } }
                match op {
                    1 | 2 => { if tx.send(p).is_err() { break } }
                    9 => { pong.lock().unwrap().write_all(&frame(10, &p)).ok(); }
                    8 => break,
                    _ => {}
                }
            }
        });
        Ok(Ws { stream, rx })
    }

    pub fn into_link(self) -> Link {
        let s = self.stream;
        Link { rx: self.rx, send: Box::new(move |d| { s.lock().unwrap().write_all(&frame(1, d)).ok(); }) }
    }
}
