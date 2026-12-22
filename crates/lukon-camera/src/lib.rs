//! Session-scoped, write-only camera inbox. Bind an explicit private IPv4
//! address only. The UI/CLI, not the library, decides when to start listening.
mod ftp;
mod photo;

use std::io;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Status {
    pub received: usize,
    pub repeats: usize,
    pub rejected: usize,
    pub connected: bool,
    pub stopped: bool,
    pub last: String,
    pub protocol: String,
}

struct Session {
    hotspot: Option<Ipv4Addr>,
    last_confirmation: Mutex<Instant>,
    stop: AtomicBool,
    state: Mutex<Status>,
    address: SocketAddrV4,
    password: String,
}

impl Session {
    // Fixed tokens only. Never include remote arguments, addresses or credentials.
    fn mark(&self, event: &'static str) {
        self.update(|s| {
            if s.protocol.len() > 384 {
                if let Some(i) = s.protocol[128..].find(' ') {
                    s.protocol.drain(..129 + i);
                }
            }
            s.protocol.push_str(event);
            s.protocol.push(' ');
        });
    }
    fn update(&self, action: impl FnOnce(&mut Status)) {
        action(&mut self.state.lock().unwrap_or_else(|e| e.into_inner()));
    }

    fn active(&self) -> io::Result<()> {
        if self.hotspot.is_some()
            && self
                .last_confirmation
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .elapsed()
                >= Duration::from_secs(90)
        {
            self.stop.store(true, Ordering::Release);
        }
        if self.stop.load(Ordering::Acquire) {
            return Err(io::Error::other("Stopped"));
        }
        Ok(())
    }
}

pub struct Receiver(Arc<Session>);

impl Receiver {
    /// A password is generated once per start. There is no persistent account.
    pub fn start(ip: Ipv4Addr, port: u16, folder: &Path) -> io::Result<Self> {
        Self::listen(ip, port, folder, None)
    }

    /// Only for a user-confirmed camera AP. No other peer may log in.
    pub fn camera_hotspot(ip: Ipv4Addr, gateway: Ipv4Addr, folder: &Path) -> io::Result<Self> {
        if !ip.is_private()
            || ip == gateway
            || !gateway.is_private()
            || ip.octets()[..3] != gateway.octets()[..3]
        {
            return Err(io::Error::other("No camera gateway on this subnet"));
        }
        Self::listen(ip, 2121, folder, Some(gateway))
    }

    fn listen(
        ip: Ipv4Addr,
        port: u16,
        folder: &Path,
        hotspot: Option<Ipv4Addr>,
    ) -> io::Result<Self> {
        if !(ip.is_private() || ip.is_link_local() || ip.is_loopback()) || port < 1024 {
            return Err(io::Error::other(
                "Use a private IPv4 address and port 1024–65535",
            ));
        }
        let folder = folder.canonicalize()?;
        if !folder.is_dir() {
            return Err(io::Error::other("Choose a photo directory"));
        }
        let address = SocketAddrV4::new(ip, port);
        let socket = TcpListener::bind(address)?;
        socket.set_nonblocking(true)?;
        let mut secret = [0u8; 12];
        getrandom::fill(&mut secret)
            .map_err(|_| io::Error::other("Random generator unavailable"))?;
        let password = secret
            .iter()
            .map(|&b| char::from(b"abcdefghijkmnpqrstuvwxyz23456789"[usize::from(b & 31)]))
            .collect();
        let inner = Arc::new(Session {
            hotspot,
            last_confirmation: Mutex::new(Instant::now()),
            address,
            password,
            stop: AtomicBool::new(false),
            state: Mutex::default(),
        });
        let session = Arc::clone(&inner);
        std::thread::Builder::new()
            .name("lukon-camera".into())
            .spawn(move || {
                let mut quota = 0;
                let mut owner: Option<std::thread::JoinHandle<u64>> = None;
                while session.active().is_ok() {
                    match socket.accept() {
                        Ok((client, peer))
                            if allowed(peer.ip())
                                && session.hotspot.is_none_or(|gateway| peer.ip() == gateway) =>
                        {
                            if let Some(worker) = owner.take() {
                                if !worker.is_finished() {
                                    session.mark("421-busy");
                                    owner = Some(worker);
                                    use std::io::Write;
                                    let mut client = client;
                                    let _ =
                                        client.set_write_timeout(Some(Duration::from_millis(300)));
                                    let _ = client.write_all(b"421 Camera busy, retry later\r\n");
                                    continue;
                                }
                                let Ok(used) = worker.join() else {
                                    session.update(|s| s.last = "Transfer worker stopped".into());
                                    break;
                                };
                                quota = used;
                            }
                            let worker = Arc::clone(&session);
                            let dir = folder.clone();
                            match std::thread::Builder::new()
                                .name("lukon-upload".into())
                                .spawn(move || {
                                    let result =
                                        ftp::serve(&worker, &dir, client, peer.ip(), &mut quota);
                                    worker.mark(if result.is_ok() { "end" } else { "io-error" });
                                    worker.update(|s| {
                                        s.connected = false;
                                        if let Err(e) = result {
                                            s.last = e.to_string();
                                        }
                                    });
                                    quota
                                }) {
                                Ok(thread) => owner = Some(thread),
                                Err(e) => {
                                    session.update(|s| s.last = e.to_string());
                                    break;
                                }
                            }
                        }
                        Ok(_) => session.mark("peer-filter"),
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(80))
                        }
                        Err(e) => {
                            session.update(|s| s.last = e.to_string());
                            break;
                        }
                    }
                }
                session.stop.store(true, Ordering::Release);
                if let Some(worker) = owner {
                    let _ = worker.join();
                }
                session.update(|s| s.stopped = true);
            })?;
        Ok(Self(inner))
    }

    /// A suspended UI cannot supervise route changes. Expire anonymous access
    /// on the receiver thread even when the app receives no more frames.
    pub fn confirm_hotspot(&self) {
        let mut last = self
            .0
            .last_confirmation
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if last.elapsed() < Duration::from_secs(90) {
            *last = Instant::now();
        }
    }

    pub fn password(&self) -> &str {
        &self.0.password
    }

    pub fn address(&self) -> SocketAddrV4 {
        self.0.address
    }

    pub fn status(&self) -> Status {
        self.0
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

fn allowed(ip: std::net::IpAddr) -> bool {
    matches!(ip,std::net::IpAddr::V4(addr) if addr.is_private() || addr.is_link_local() || addr.is_loopback())
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::Release);
    }
}

// A short socket timeout keeps shutdown responsive, including halfway through
// a command. A peer stalling between packets still has an overall idle limit.
fn read_some(
    session: &Session,
    socket: &mut TcpStream,
    buf: &mut [u8],
    timeout: Duration,
) -> io::Result<usize> {
    use std::io::Read;
    let start = std::time::Instant::now();
    loop {
        session.active()?;
        match socket.read(buf) {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) && start.elapsed() < timeout => {}
            result => return result,
        }
    }
}
