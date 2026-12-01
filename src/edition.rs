//! 编译版本能力。精简版仅保留通知、邮件、剪贴板和无线设备。
use crate::{app::{SHELF_PAGE, MAIL_PAGE, BLUETOOTH_PAGE}, model::{Settings, Skin, ResidentDate}};

pub const fn is_lite() -> bool { cfg!(feature="lite") }

pub const fn page_available(page:usize) -> bool {
    !is_lite() || matches!(page,SHELF_PAGE|MAIL_PAGE|BLUETOOTH_PAGE)
}

pub const fn settings_tab_available(tab:usize) -> bool {
    !is_lite() || matches!(tab,0|5|6|7|9|14|16)
}

pub fn apply_settings(settings:&mut Settings) {
    if !is_lite() { return; }
    for (page,on) in settings.visible_pages.iter_mut().enumerate() {
        if !page_available(page) {
            *on=false;
            settings.hidden_settings_pages[page]=true;
        }
    }
    if !settings.visible_pages.contains(&true) {
        settings.visible_pages[SHELF_PAGE]=true;
        settings.hidden_settings_pages[SHELF_PAGE]=false;
    }
    settings.plugin_page_order.clear();
    settings.resident_order.clear();
    settings.pet=false;
    settings.skin=Skin::Classic;
    settings.glass_blur=false;
    settings.lyrics_enabled=false;
    settings.island_lyrics=false;
    settings.show_weather=false;
    settings.show_performance=false;
    settings.show_battery=false;
    settings.resident_date=ResidentDate::Off;
    settings.performance_temperature=false;
    settings.system_hud=false;
    settings.input_language_hud=false;
    settings.sit_remind=false;
    settings.calendar_auto_sync=false;
    settings.mail_ics=0;
}
