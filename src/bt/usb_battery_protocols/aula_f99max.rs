//! F99 MAX 的 GET_DEVICE_INFO 电量字段，已由本机 05AC:024F 接收器回包核对。
//! 帧格式资料：https://github.com/wushuai0802/myfinder-device-battery/blob/main/docs/compatibility.md
//! 仅使用查询命令，不修改键位、灯效或固件。充电字段尚未交叉验证，因此不报告充电状态。
use super::super::{receivers,usb_hid::{self,Handle}};
use std::time::{Duration,Instant};

pub(super) fn read(instance:&str)->Option<(u8,Option<bool>)> {
    let instance=instance.strip_prefix("usb:").unwrap_or(instance);
    if !instance.starts_with(r"USB\VID_05AC&PID_024F\")
        || !receivers::usb_product_name(instance)?.eq_ignore_ascii_case("F99 MAX Dongle") {return None;}
    let mut matches=usb_hid::collections(instance).into_iter().filter(|c|
        c.interface==Some(3) && (c.usage_page,c.usage)==(0xff60,0x61)
        && c.input_len==33 && c.output_len==33
        && c.supports_report(0,false) && c.supports_report(0,true));
    let collection=matches.next()?;
    if matches.next().is_some() {return None;}
    let mut handle=collection.open()?;
    let first=query(&mut handle,0)?;
    if !valid_identity(&first) {return None;}
    let second=query(&mut handle,0x18)?;
    parse_battery(&first,&second).map(|level|(level,None))
}

fn query(handle:&mut Handle,page:u8)->Option<Vec<u8>> {
    let mut request=[0;33];
    request[1..4].copy_from_slice(&[0xaa,0x10,0x18]);
    request[4]=page;
    request[7]=u8::from(page==0x18);
    let until=Instant::now()+Duration::from_millis(500);
    if !handle.write(&request,until) {return None;}
    handle.read(until)
}

fn valid_identity(frame:&[u8])->bool {
    frame.len()==33 && frame[..5]==[0,0x55,0x10,0x18,0]
        && frame[13..17]==[0x45,0x0c,0x0a,0x80]
}

fn parse_battery(first:&[u8],second:&[u8])->Option<u8> {
    if !valid_identity(first) || second.len()!=33
        || second[..8]!=[0,0x55,0x10,0x18,0x18,0,0,1]
        || !(1..=100).contains(&first[26]) || first[27]>1 {return None;}
    Some(first[26])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn f99_status_reads_the_observed_level_and_rejects_other_frames() {
        let first=[0x00,0x55,0x10,0x18,0x00,0x00,0x00,0x00,0x00,0x40,0x00,0x00,0x0c,0x45,0x0c,0x0a,0x80,0x18,0x01,0xff,0xff,0x11,0x00,0x06,0x00,0x02,0x3b,0x00,0x00,0x00,0x00,0x68,0x00];
        let mut second=[0;33];second[..8].copy_from_slice(&[0,0x55,0x10,0x18,0x18,0,0,1]);
        assert_eq!(parse_battery(&first,&second),Some(59));
        for level in [0,101,255] {let mut wrong=first;wrong[26]=level;assert_eq!(parse_battery(&wrong,&second),None);}
        let mut other=first;other[13]=0;assert_eq!(parse_battery(&other,&second),None);
        second[7]=0;assert_eq!(parse_battery(&first,&second),None);
        assert_eq!(parse_battery(&first[..32],&second),None);
    }
}
