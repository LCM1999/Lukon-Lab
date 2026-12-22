//! RFC 959 §4 and RFC 2428 §3. Only passive uploads into one flat folder.
//! Z50II: https://onlinemanual.nikonimglib.com/z50II/en/25-04.html
use super::{photo, read_some, Session};
use std::io::{self, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

#[cfg(windows)]
fn keepalive(socket: &TcpStream) {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{
        setsockopt, IPPROTO_TCP, SOL_SOCKET, SO_KEEPALIVE, TCP_KEEPCNT, TCP_KEEPIDLE, TCP_KEEPINTVL,
    };
    // https://learn.microsoft.com/windows/win32/winsock/ipproto-tcp-socket-options
    // Best effort on older systems. Idle and interval are in seconds.
    for (level, key, value) in [
        (SOL_SOCKET, SO_KEEPALIVE, 1u32),
        (IPPROTO_TCP, TCP_KEEPIDLE, 20),
        (IPPROTO_TCP, TCP_KEEPINTVL, 5),
        (IPPROTO_TCP, TCP_KEEPCNT, 3),
    ] {
        // SAFETY: live socket, synchronous copy of one DWORD.
        unsafe {
            setsockopt(
                socket.as_raw_socket() as usize,
                level,
                key,
                (&value as *const u32).cast(),
                4,
            );
        }
    }
}

fn data_connection(
    session: &Session,
    listener: TcpListener,
    peer: IpAddr,
) -> io::Result<TcpStream> {
    listener.set_nonblocking(true)?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15) {
        session.active()?;
        match listener.accept() {
            Ok((socket, addr)) if addr.ip() == peer => return Ok(socket),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("Data channel timed out"))
}

fn command(session: &Session, ctrl: &mut TcpStream, timeout: u64) -> io::Result<Option<String>> {
    let mut bytes = Vec::new();
    let mut ch = [0];
    let start = Instant::now();
    while bytes.len() < 512 && start.elapsed() < Duration::from_secs(timeout) {
        if read_some(session, ctrl, &mut ch, Duration::from_secs(timeout))? == 0 {
            return Ok(None);
        }
        if ch[0] == b'\n' {
            if bytes.last() == Some(&b'\r') {
                bytes.pop();
            }
            return String::from_utf8(bytes).map(Some).map_err(io::Error::other);
        }
        bytes.push(ch[0]);
    }
    Err(io::Error::other("Invalid FTP command"))
}

pub(super) fn serve(
    session: &Session,
    folder: &Path,
    mut ctrl: TcpStream,
    peer: IpAddr,
    quota: &mut u64,
) -> io::Result<()> {
    ctrl.set_read_timeout(Some(Duration::from_millis(300)))?;
    ctrl.set_write_timeout(Some(Duration::from_secs(3)))?;
    ctrl.set_nodelay(true)?;
    #[cfg(windows)]
    keepalive(&ctrl);
    session.update(|s| s.last = "FTP connected".into());
    let mut user = false;
    let mut signed_in = false;
    let mut passive: Option<TcpListener> = None;
    let mut size = None;
    let mut attempts = 0;
    session.mark("accept");
    ctrl.write_all(b"220 Lukon Lab ready\r\n")?;
    session.mark("220");
    while let Some(line) = command(
        session,
        &mut ctrl,
        if signed_in {
            600
        } else if user {
            120
        } else {
            20
        },
    )? {
        let (verb, arg) = line.split_once(' ').unwrap_or((&line, ""));
        let verb = verb.to_ascii_uppercase();
        session.mark(match verb.as_str() {
            "USER" => {
                if session.hotspot.is_some()
                    && !matches!(arg.to_ascii_lowercase().as_str(), "anonymous" | "ftp")
                {
                    "USER-other"
                } else {
                    "USER"
                }
            }
            "PASS" => "PASS",
            "QUIT" => "QUIT",
            "FEAT" => "FEAT",
            "SYST" => "SYST",
            "AUTH" => "AUTH",
            "PWD" | "XPWD" => "PWD",
            "CWD" | "XCWD" => "CWD",
            "TYPE" => "TYPE",
            "LIST" | "NLST" => "LIST",
            "PASV" => "PASV",
            "EPSV" => "EPSV",
            "PORT" | "EPRT" => "active",
            "STOR" => "STOR",
            "SIZE" => "SIZE",
            "NOOP" => "NOOP",
            "OPTS" => "OPTS",
            "MKD" => "MKD",
            _ => "other",
        });
        let reply = match verb.as_str() {
            "QUIT" => {
                write!(ctrl, "221 Closing\r\n")?;
                break;
            }
            "FEAT" => "211-Features\r\n EPSV\r\n UTF8\r\n211 End",
            "SYST" => "215 UNIX Type: L8",
            "AUTH" => "504 TLS not supported",
            "USER" => {
                size = None;
                user = if session.hotspot.is_some() {
                    arg.eq_ignore_ascii_case("anonymous") || arg.eq_ignore_ascii_case("ftp")
                } else {
                    arg == "lukon"
                };
                signed_in = false;
                passive = None;
                session.update(|s| {
                    s.connected = false;
                    s.last = "Login pending".into();
                });
                "331 Password required"
            }
            "PASS" if user && (session.hotspot.is_some() || arg == session.password) => {
                signed_in = true;
                session.update(|s| {
                    s.connected = true;
                    s.last = "Logged in".into();
                });
                "230 Logged in"
            }
            "PASS" => {
                session.update(|s| {
                    s.connected = false;
                    s.last = "Login failed".into();
                });
                passive = None;
                size = None;
                signed_in = false;
                user = false;
                attempts += 1;
                if attempts >= 3 {
                    write!(ctrl, "421 Closing\r\n")?;
                    break;
                }
                "530 Login failed"
            }
            _ if !signed_in => "530 Login required",
            "OPTS" | "NOOP" | "MODE" | "STRU" => "200 OK",
            "TYPE" if matches!(arg, "I" | "A" | "L 8") => "200 OK",
            "PWD" | "XPWD" => "257 \"/\"",
            "CWD" | "XCWD" if matches!(arg, "/" | "." | "./" | "") => "250 Root",
            "ALLO" => {
                size = arg.parse().ok();
                "200 OK"
            }
            "REST" if arg == "0" => "350 Ready",
            "ABOR" => {
                passive = None;
                size = None;
                "226 Aborted"
            }
            "PASV" | "EPSV" => {
                let ip = *session.address.ip();
                let listener = TcpListener::bind((ip, 0))?;
                let port = listener.local_addr()?.port();
                passive = Some(listener);
                if verb == "EPSV" {
                    ctrl.write_all(
                        format!("229 Entering Extended Passive Mode (|||{port}|)\r\n").as_bytes(),
                    )?;
                } else {
                    let [a, b, c, d] = ip.octets();
                    ctrl.write_all(
                        format!(
                            "227 Entering Passive Mode ({a},{b},{c},{d},{},{})\r\n",
                            port >> 8,
                            port & 255
                        )
                        .as_bytes(),
                    )?;
                }
                continue;
            }
            "LIST" | "NLST" | "STOR" => {
                let Some(listener) = passive.take() else {
                    write!(ctrl, "425 Use PASV first\r\n")?;
                    continue;
                };
                let advertised = size.take();
                let name = photo::filename(arg);
                if verb == "STOR" && name.is_none() {
                    session.update(|s| s.rejected += 1);
                    write!(ctrl, "550 Use a camera filename in root\r\n")?;
                    continue;
                }
                write!(ctrl, "150 Opening data channel\r\n")?;
                match data_connection(session, listener, peer) {
                    Err(_) => {
                        session.update(|s| s.last = "425 Passive data connection timed out".into());
                        "425 No data connection"
                    }
                    // Never enumerate the recipient's files.
                    Ok(_) if verb != "STOR" => "226 End of list",
                    Ok(data) => {
                        let name = name.unwrap_or_default();
                        match photo::store(session, folder, name, data, quota, advertised) {
                            Ok(fresh) => {
                                session.update(|s| {
                                    if fresh {
                                        s.received += 1;
                                    } else {
                                        s.repeats += 1;
                                    }
                                    s.last = name.to_owned();
                                });
                                "226 Photo received"
                            }
                            Err(e) => {
                                session.update(|s| {
                                    s.rejected += 1;
                                    s.last = format!("{name} · {e}");
                                });
                                "550 Photo not saved"
                            }
                        }
                    }
                }
            }
            "SIZE" | "MDTM" | "CWD" | "MKD" | "RETR" | "DELE" | "RNFR" | "RNTO" => {
                "550 Unavailable"
            }
            _ => "502 Not implemented",
        };
        // Keep a whole reply together even with TCP_NODELAY enabled.
        ctrl.write_all(format!("{reply}\r\n").as_bytes())?;
        session.mark(&reply[..3]);
    }
    Ok(())
}
