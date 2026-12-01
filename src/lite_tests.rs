use crate::{app::{App, Env, Options, SHELF_PAGE, MAIL_PAGE, BLUETOOTH_PAGE, WIN_W, WIN_H}, model::Settings};
use eframe::egui;

struct TestData(Option<std::ffi::OsString>);
impl TestData {
    fn new() -> Self {
        let previous=std::env::var_os("DAOZAI_DATA_DIR");
        let unique=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path=std::env::temp_dir().join(format!("daozai-lite-{}-{unique}",std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        std::env::set_var("DAOZAI_DATA_DIR",path);
        Self(previous)
    }
}
impl Drop for TestData {
    fn drop(&mut self) {
        if let Some(previous)=&self.0 {std::env::set_var("DAOZAI_DATA_DIR",previous);}else{std::env::remove_var("DAOZAI_DATA_DIR");}
    }
}

#[test]
fn defaults_only_enable_retained_pages_and_background_preferences() {
    let settings=Settings::default();
    let pages:Vec<_>=settings.visible_pages.iter().enumerate().filter_map(|(page,on)|on.then_some(page)).collect();
    assert_eq!(pages,vec![SHELF_PAGE,MAIL_PAGE,BLUETOOTH_PAGE]);
    assert!(!settings.pet && !settings.lyrics_enabled && !settings.show_weather && !settings.show_performance);
    assert!(!settings.sit_remind && !settings.calendar_auto_sync);
    assert!(settings.clipboard_history && settings.mail_enabled);
}

#[test]
fn old_configuration_cannot_reenable_removed_features_or_erase_notification_preferences() {
    let _guard=crate::ui_tests::ENV_LOCK.lock().unwrap_or_else(|error|error.into_inner());
    let _data=TestData::new();
    let text="visible_pages=11111111111\npet=1\nlyrics_enabled=1\nshow_weather=1\nshow_performance=1\nsit_remind=1\ncalendar_auto_sync=1\nwechat_notifications=1\nread_notifications=1\nbrowser_minimal=1\n";
    std::fs::write(crate::model::config_dir().join("settings.txt"),text).unwrap();
    let settings=Settings::load();
    assert_eq!(settings.visible_pages,[false,false,false,true,false,true,false,false,false,false,true]);
    assert!(!settings.pet && !settings.lyrics_enabled && !settings.show_weather && !settings.show_performance);
    assert!(settings.wechat_notifications && settings.read_notifications && settings.browser_minimal);
}

#[test]
fn removed_pages_cannot_be_opened_and_clipboard_rejects_file_drops() {
    let _guard=crate::ui_tests::ENV_LOCK.lock().unwrap_or_else(|error|error.into_inner());
    let _data=TestData::new();
    let ctx=egui::Context::default();
    let mut app=App::new(&ctx,Options{fetch_lyrics:false,..Default::default()});
    for page in 0..11 {
        assert_eq!(app.module_on(page),matches!(page,SHELF_PAGE|MAIL_PAGE|BLUETOOTH_PAGE));
    }
    app.show_page(SHELF_PAGE);
    app.show_page(0);
    assert_eq!(app.page(),SHELF_PAGE);
    assert_eq!(app.shelf_tab,1,"剪贴板不应再显示文件置物分栏");
    let canvas=egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(WIN_W,WIN_H));
    let input=egui::RawInput{screen_rect:Some(canvas),time:Some(1.0),dropped_files:vec![egui::DroppedFile{path:Some(crate::model::config_dir().join("not-a-shelf-item.txt")),..Default::default()}],..Default::default()};
    let _=ctx.run(input,|ctx|{
        egui::CentralPanel::default().show(ctx,|ui|{
            app.frame(ui,canvas,&Env{t:1.0,..Default::default()});
        });
    });
    assert!(app.shelf.items.is_empty(),"精简版不能悄悄保存已移除功能的文件记录");
}
