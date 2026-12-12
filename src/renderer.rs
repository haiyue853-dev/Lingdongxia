//! 渲染方式：Windows 精简版检测到 NVIDIA 时避开 OpenGL，其他设备默认使用 OpenGL。
//! 部分显卡的 OpenGL 驱动在长时间运行后会崩溃或画面错乱，
//! 这时改用 Direct3D 12（兼容渲染）。崩溃处理只留一个标记文件，下次启动时再写入设置，
//! 避免在崩溃现场改写设置文件。
use std::sync::atomic::{AtomicBool, Ordering};

static COMPAT_ACTIVE: AtomicBool = AtomicBool::new(false);
static COMPAT_DX12: AtomicBool = AtomicBool::new(false);

/// NVIDIA 驱动重置可能直接终止进程，来不及写崩溃标记。在创建 GL 上下文之前
/// 枚举显示适配器（包括混合显卡），本次进程内的启动决策与设置提示保持一致。
pub fn nvidia_compat_required() -> bool {
    #[cfg(all(windows, feature = "lite"))]
    {
        use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
        static REQUIRED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *REQUIRED.get_or_init(|| {
            for index in 0.. {
                let mut device = DISPLAY_DEVICEW {
                    cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
                    ..Default::default()
                };
                if !unsafe { EnumDisplayDevicesW(None, index, &mut device, 0) }.as_bool() {
                    break;
                }
                if is_nvidia_display(&String::from_utf16_lossy(&device.DeviceID),
                                     &String::from_utf16_lossy(&device.DeviceString)) {
                    return true;
                }
            }
            false
        })
    }
    #[cfg(not(all(windows, feature = "lite")))]
    false
}

#[cfg(any(test, all(windows, feature = "lite")))]
fn is_nvidia_display(id: &str, name: &str) -> bool {
    id.to_ascii_uppercase().starts_with(r"PCI\VEN_10DE&")
        || name.to_ascii_uppercase().starts_with("NVIDIA ")
}

fn marker() -> std::path::PathBuf { crate::model::config_dir().join("diagnostics").join("renderer-fallback.txt") }
fn backend_marker() -> std::path::PathBuf { crate::model::config_dir().join("diagnostics").join("renderer-backend-fallback.txt") }
/// 存在即表示兼容渲染先用 Vulkan。单独存放，不占设置字段。
fn vulkan_preference() -> std::path::PathBuf { crate::model::config_dir().join("renderer-vulkan.txt") }

/// 崩溃模块是不是显卡的 OpenGL 驱动（Intel igxelpicd64 / ig9icd64、NVIDIA nvoglv64、AMD atioglxx 等，
/// 以及系统的 opengl32）。只看文件名，不含路径。
pub fn is_gl_driver(module: &str) -> bool {
    let name = module.rsplit(['\\', '/']).next().unwrap_or(module).to_ascii_lowercase();
    let stem = name.strip_suffix(".dll").unwrap_or(&name);
    stem == "opengl32" || stem.contains("ogl") || (stem.contains("icd") && !stem.contains("vk"))
}

/// 本次运行实际使用的是不是兼容渲染（崩溃处理据此判断是否还需要切换）。
pub fn compat_active() -> bool { COMPAT_ACTIVE.load(Ordering::Relaxed) }
pub fn set_compat_active(active: bool) { COMPAT_ACTIVE.store(active, Ordering::Relaxed) }
/// 兼容渲染实际用的是不是 Direct3D 12（建好图形设备后记下）。
pub fn compat_dx12() -> bool { compat_active() && COMPAT_DX12.load(Ordering::Relaxed) }
pub fn set_compat_dx12(dx12: bool) { COMPAT_DX12.store(dx12, Ordering::Relaxed) }

/// Direct3D 12 下内存失控（#351：部分 AMD 驱动跨显卡呈现时逐帧泄漏）时调用，崩溃现场也可以调用：
/// 只写标记文件，下次启动改用 Vulkan。返回是否需要切换（已在用 Vulkan 时不再切换）。
pub fn request_backend_fallback(detail: &str) -> bool {
    if !compat_dx12() { return false; }
    let path = backend_marker();
    if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
    std::fs::write(path, detail.chars().filter(|c| !c.is_control()).take(120).collect::<String>()).is_ok()
}

/// 启动时调用：有后端切换标记就让兼容渲染先用 Vulkan，并记下原因。
fn apply_backend_fallback() -> Option<String> {
    let path = backend_marker();
    let detail = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let mut settings = crate::model::Settings::load();
    if !(settings.render_compat || nvidia_compat_required()) || compat_prefers_vulkan() { return None; }
    let when = chrono::Local::now().format("%m-%d %H:%M");
    let detail = detail.trim();
    std::fs::write(vulkan_preference(), "1").ok()?;
    settings.render_compat_reason = crate::tr!("{when} Direct3D 12 内存持续上涨（{detail}），已改用 Vulkan", "{when} Direct3D 12 memory kept growing ({detail}). Switched to Vulkan.";);
    settings.save();
    Some(settings.render_compat_reason)
}

/// 兼容渲染是否先用 Vulkan。
pub fn compat_prefers_vulkan() -> bool { vulkan_preference().exists() }

/// 用户开关兼容渲染时恢复默认的后端顺序（先 Direct3D 12）。
pub fn clear_vulkan_preference() { let _ = std::fs::remove_file(vulkan_preference()); }

/// 崩溃现场调用：只写一个小标记文件，记下崩溃的驱动模块。
pub fn request_fallback(module: &str) {
    let path = marker();
    if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
    let _ = std::fs::write(path, module.chars().filter(|c| !c.is_control()).take(120).collect::<String>());
}

/// 启动时调用：有标记就打开兼容渲染并记下原因，返回原因（写入诊断用）。
pub fn apply_pending_fallback() -> Option<String> {
    let backend = apply_backend_fallback();
    apply_gl_fallback().or(backend)
}

fn apply_gl_fallback() -> Option<String> {
    let path = marker();
    let module = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let module = module.trim();
    let mut settings = crate::model::Settings::load();
    if settings.render_compat { return None; }
    let when = chrono::Local::now().format("%m-%d %H:%M");
    settings.render_compat = true;
    settings.render_compat_reason = crate::tr!("{when} 显卡的 OpenGL 驱动（{module}）崩溃，已自动切换", "{when} OpenGL driver ({module}) crashed. Compatibility rendering enabled.";);
    settings.save();
    Some(settings.render_compat_reason)
}

/// 本次启动是否使用兼容渲染。
pub fn compat_requested() -> bool { crate::model::Settings::load().render_compat }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nvidia_display_matches_vendor_or_driver_name() {
        assert!(is_nvidia_display(r"pci\ven_10de&dev_2d04", "Generic Display"));
        assert!(is_nvidia_display("", "NVIDIA GeForce RTX 5060 Ti\0"));
        assert!(!is_nvidia_display(r"PCI\VEN_8086&DEV_10DE", "Intel UHD Graphics"));
        assert!(!is_nvidia_display("", "GameViewer Virtual Display Adapter"));
    }
    #[test]
    fn opengl_drivers_are_recognized_and_others_are_not() {
        for module in ["igxelpicd64.dll", r"C:\Windows\System32\DriverStore\FileRepository\iigd.inf\ig9icd64.dll", "ig75icd64.dll", "nvoglv64.dll", "atioglxx.dll", "OPENGL32.dll"] {
            assert!(is_gl_driver(module), "{module}");
        }
        for module in ["daozai.exe", "ntdll.dll", "KERNELBASE.dll", "d3d12.dll", "igdumdim64.dll", "nvwgf2umx.dll", "amdxc64.dll", "igvk64.dll", "vulkan-1.dll", "ucrtbase.dll"] {
            assert!(!is_gl_driver(module), "{module}");
        }
    }
    #[test]
    fn fallback_marker_turns_on_compat_rendering_once() {
        let _g = crate::ui_tests::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("daozai-renderer-{}", std::process::id()));
        std::env::set_var("DAOZAI_DATA_DIR", &dir);
        assert!(apply_pending_fallback().is_none(), "没有标记时不改动设置");
        request_fallback("igxelpicd64.dll");
        let reason = apply_pending_fallback().expect("有标记时打开兼容渲染");
        assert!(reason.contains("igxelpicd64.dll"));
        let settings = crate::model::Settings::load();
        assert!(settings.render_compat && settings.render_compat_reason == reason);
        assert!(apply_pending_fallback().is_none() && !marker().exists(), "标记只生效一次");

        // DX12 内存失控：只有正在用 DX12 时才写标记，下次启动改用 Vulkan，标记也只生效一次。
        set_compat_active(true);
        set_compat_dx12(false);
        assert!(!request_backend_fallback("2.1GB"), "已在用 Vulkan 时不再切换");
        set_compat_dx12(true);
        assert!(request_backend_fallback("2.1GB"));
        let reason = apply_pending_fallback().expect("改用 Vulkan");
        assert!(reason.contains("2.1GB") && compat_prefers_vulkan() && !backend_marker().exists());
        assert!(apply_pending_fallback().is_none());
        clear_vulkan_preference();
        assert!(!compat_prefers_vulkan(), "开关兼容渲染后恢复先用 Direct3D 12");
        set_compat_active(false);
        set_compat_dx12(false);
        std::env::remove_var("DAOZAI_DATA_DIR");
        let _ = std::fs::remove_dir_all(dir);
    }
}
