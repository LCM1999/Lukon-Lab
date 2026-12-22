//! Standalone receiver for desktop cameras and command-line diagnostics.
use lukon_camera::Receiver;
use std::io::{self, Write};
use std::net::Ipv4Addr;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(2..=3).contains(&args.len()) {
        eprintln!("lukon-receive LOCAL_IPV4 PHOTO_FOLDER [PORT]\nUse a trusted camera Wi-Fi network only. FTP is unencrypted.");
        return Ok(());
    }
    let ip: Ipv4Addr = args[0].to_string_lossy().parse()?;
    let port = args
        .get(2)
        .map_or(Ok(2121), |v| v.to_string_lossy().parse())?;
    let receiver = Receiver::start(ip, port, Path::new(&args[1]))?;
    println!(
        "FTP {} user lukon password {}",
        receiver.address(),
        receiver.password()
    );
    println!("Unencrypted, PASV, root / only. Press Enter to stop.");
    io::stdout().flush()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = io::stdin().read_line(&mut String::new());
        let _ = tx.send(());
    });
    let mut last = String::new();
    loop {
        let status = receiver.status();
        let msg = format!(
            "connected={} new={} duplicate={} rejected={} {}",
            status.connected, status.received, status.repeats, status.rejected, status.last
        );
        if msg != last {
            println!("{msg}");
            last = msg;
        }
        if status.stopped
            || rx
                .recv_timeout(std::time::Duration::from_millis(300))
                .is_ok()
        {
            break;
        }
    }
    drop(receiver);
    std::thread::sleep(std::time::Duration::from_millis(400));
    Ok(())
}
