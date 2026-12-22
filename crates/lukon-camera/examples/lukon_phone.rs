//! JNI bridge for the standalone Android camera test APK. The UI owns
//! start/stop and requests snapshots. The library owns both network workers.
#![cfg(target_os = "android")]

use jni::{
    errors::LogContextErrorAndDefault,
    objects::{JClass, JString},
    EnvUnowned,
};
use lukon_camera::Receiver;
use std::path::Path;
use std::sync::Mutex;

static ACTIVE: Mutex<Option<Receiver>> = Mutex::new(None);

fn action(
    cmd: i32,
    ip: &str,
    gateway: &str,
    folder: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    if cmd == 2 {
        *active = None;
        return Ok(String::new());
    }
    if cmd == 1 {
        if active.is_some() {
            return Err("Already active".into());
        }
        let path = Path::new(folder);
        let receiver = if gateway.is_empty() {
            Receiver::start(ip.parse()?, 2121, path)?
        } else {
            Receiver::camera_hotspot(ip.parse()?, gateway.parse()?, path)?
        };
        let login = if gateway.is_empty() {
            receiver.password().to_owned()
        } else {
            "AP".to_owned()
        };
        *active = Some(receiver);
        return Ok(login);
    }
    let receiver = active.as_ref().ok_or("Stopped")?;
    receiver.confirm_hotspot();
    let s = receiver.status();
    Ok(format!(
        "{}|{}|{}|{}|{}|{}|{}",
        s.connected, s.received, s.repeats, s.rejected, s.stopped, s.protocol, s.last
    ))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_lukon_lab_check_CameraActivity_camera<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    cmd: i32,
    ip: JString<'local>,
    gateway: JString<'local>,
    folder: JString<'local>,
) -> JString<'local> {
    env.with_env(|env| -> jni::errors::Result<_> {
        let result = action(
            cmd,
            &ip.try_to_string(env)?,
            &gateway.try_to_string(env)?,
            &folder.try_to_string(env)?,
        )
        .unwrap_or_else(|e| format!("!{e}"));
        env.new_string(result)
    })
    .resolve_with::<LogContextErrorAndDefault, _>(|| "Lukon camera".into())
}
