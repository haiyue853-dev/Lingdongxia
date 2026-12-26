//! 单文件分发入口。直接内置已发布的文件，保留精简版原有的配置目录和单实例逻辑。
#![windows_subsystem = "windows"]

use std::{env, fs, io::{self, Write}, path::Path, process::{self, Command}};

static FILES: &[(&str, &[u8])] = include!(env!("LINGDONGXIA_MANIFEST"));

fn matches_file(path: &Path, data: &[u8]) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == data.len() as u64)
        && fs::read(path).is_ok_and(|bytes| bytes == data)
}

fn prepare(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    for &(name, data) in FILES {
        let path = dir.join(name);
        if matches_file(&path, data) {
            continue;
        }
        // 不直接改写目标。并发启动或写入中断时，其他实例只能看到完整文件。
        let temp = dir.join(format!(".{name}.{}.tmp", process::id()));
        let mut file = fs::File::create_new(&temp)?;
        let result = file.write_all(data);
        drop(file);
        if let Err(e) = result.and_then(|_| fs::rename(&temp, &path)) {
            let _ = fs::remove_file(&temp);
            if !matches_file(&path, data) {
                return Err(e);
            }
        }
        if !matches_file(&path, data) {
            return Err(io::Error::other(format!("校验失败：{name}")));
        }
    }
    Ok(())
}

fn launch() -> io::Result<()> {
    let base = env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute()).ok_or_else(|| io::Error::other("无法定位本地应用数据目录"))?;
    let dir = base.join("LingdongXia").join(env!("LINGDONGXIA_BUNDLE"));
    prepare(&dir)?;
    let mut app = Command::new(dir.join("daozai-lite.exe"));
    app.current_dir(&dir);
    if env::args_os().len() == 1 {
        app.arg("--settings");
    } else {
        app.args(env::args_os().skip(1));
    }
    app.spawn()?;
    Ok(())
}

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, flags: u32) -> i32;
}

fn main() {
    if let Err(e) = launch() {
        let text: Vec<_> = format!("灵动匣启动失败。\n{e}\0").encode_utf16().collect();
        let title: Vec<_> = "灵动匣\0".encode_utf16().collect();
        unsafe { MessageBoxW(0, text.as_ptr(), title.as_ptr(), 0x10); }
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpack_reuse_and_repair() {
        let dir = env::temp_dir().join(format!("灵动匣 package test {}",process::id()));
        fs::create_dir(&dir).unwrap();
        prepare(&dir).unwrap();
        let app = dir.join("daozai-lite.exe");
        let modified = fs::metadata(&app).unwrap().modified().unwrap();
        let hub = dir.join("BatteryHub.exe");
        let mut bad = fs::read(&hub).unwrap();
        bad[0] ^= 1;
        fs::write(hub, bad).unwrap();
        fs::remove_file(dir.join("LICENSE")).unwrap();
        prepare(&dir).unwrap();
        assert_eq!(modified,fs::metadata(&app).unwrap().modified().unwrap());
        for &(name,data) in FILES {
            let path = dir.join(name);
            assert!(matches_file(&path,data),"{name}");
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
}
