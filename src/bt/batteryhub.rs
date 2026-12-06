//! BatteryHub 独立程序的 JSON 接口，保持各项目独立许可和设备标识。
use super::{BatteryReading, BatterySource, Device, DeviceKind};
use serde::Deserialize;
use std::{os::windows::process::CommandExt, path::PathBuf, process::{Command, Stdio}, sync::mpsc::{self, Receiver}, time::{Duration, Instant}};

#[derive(Deserialize)]
struct Record {
    key: String,
    name: String,
    via: String,
    kind: String,
    percent: i32,
    charging: bool,
    asleep: bool,
    connected: bool,
}

fn parse(bytes: &[u8], now: Instant) -> Option<Vec<Device>> {
    let records: Vec<Record> = serde_json::from_slice(bytes).ok()?;
    Some(records.into_iter().filter_map(|r| {
        // 蓝牙由 Windows 服务负责；不把睡眠时的历史读数误当成实时电量。
        if !r.connected || r.asleep || r.via.to_ascii_lowercase().contains("bluetooth") || !(0..=100).contains(&r.percent) || r.key.is_empty() || r.name.is_empty() {return None;}
        let icon=match r.kind.as_str() {
            "mouse"=>DeviceKind::Mouse,"keyboard"=>DeviceKind::Keyboard,"headset"=>DeviceKind::Headphones,
            "gamepad"=>DeviceKind::Gamepad,"phone"=>DeviceKind::Phone,_=>DeviceKind::Other,
        };
        let level=r.percent as u8;
        Some(Device{id:format!("batteryhub:{}",r.key),name:r.name,kind:DeviceKind::Receiver24G,
            receiver_icon_kind:Some(icon),battery:Some(level),
            reading:Some(BatteryReading::new(level,BatterySource::UsbReceiver,now,r.charging.then_some(true))),..Default::default()})
    }).collect())
}

pub(super) struct Poller {
    path: Option<PathBuf>, next: Instant, pending: Option<Receiver<Option<Vec<u8>>>>,
    devices: Vec<Device>,
}
impl Poller {
    pub(super) fn new() -> Self {
        let path=std::env::current_exe().ok().and_then(|p|p.parent().map(|p|p.join("BatteryHub.exe"))).filter(|p|p.is_file());
        Self{path,next:Instant::now(),pending:None,devices:Vec::new()}
    }
    pub(super) fn busy(&self)->bool {self.pending.is_some()}
    pub(super) fn poll(&mut self,now:Instant,can_start:bool) {
        if let Some(rx)=&self.pending {
            match rx.try_recv() {
                Ok(result)=>{if let Some(devices)=result.and_then(|data|parse(&data,now)){self.devices=devices;} self.pending=None;}
                Err(mpsc::TryRecvError::Disconnected)=>self.pending=None,
                Err(mpsc::TryRecvError::Empty)=>{}
            }
        }
        if can_start && now>=self.next && self.pending.is_none() {
            self.next=now+Duration::from_secs(60);
            if let Some(path)=self.path.clone() {
                let (tx,rx)=mpsc::sync_channel(1);
                if std::thread::Builder::new().name("batteryhub-poll".into()).spawn(move||{
                    let result=(||{
                        let mut child=Command::new(path).arg("--json").creation_flags(0x08000000)
                            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
                        let deadline=Instant::now()+Duration::from_secs(30);
                        loop {
                            match child.try_wait() {
                                Ok(Some(_))=>break,
                                Ok(None) if Instant::now()<deadline=>std::thread::sleep(Duration::from_millis(100)),
                                _=>{let _=child.kill();let _=child.wait();return None;}
                            }
                        }
                        let out=child.wait_with_output().ok()?;
                        (out.status.success() && out.stdout.len()<=1024*1024).then_some(out.stdout)
                    })();
                    let _=tx.send(result);
                }).is_ok(){self.pending=Some(rx);}
            }
        }
    }
    pub(super) fn append(&self,devices:&mut Vec<Device>,now:Instant) {
        devices.extend(self.devices.iter().filter(|d|d.reading.as_ref().is_some_and(|r|now.saturating_duration_since(r.observed)<=super::FRESH_FOR)).cloned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_fresh_usb_devices_and_rejects_unknown_or_sleeping_levels() {
        let now=Instant::now();
        let data=br#"[{"key":"a","name":"Keyboard","via":"2.4 GHz receiver","kind":"keyboard","percent":59,"charging":false,"asleep":false,"connected":true},{"key":"b","name":"Mouse","via":"2.4 GHz receiver","kind":"mouse","percent":-1,"charging":false,"asleep":true,"connected":true},{"key":"c","name":"Headset","via":"Bluetooth","kind":"headset","percent":80,"charging":false,"asleep":false,"connected":true}]"#;
        let devices=parse(data,now).unwrap();
        assert_eq!(devices.len(),1);assert_eq!(devices[0].battery,Some(59));assert_eq!(devices[0].icon_kind(),DeviceKind::Keyboard);
    }
}
