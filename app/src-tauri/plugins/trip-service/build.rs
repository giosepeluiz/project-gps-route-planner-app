const COMMANDS: &[&str] = &[
    "start",
    "update",
    "alert",
    "leave_alert",
    "dismiss_leave_alert",
    "set_screen_mode",
    "take_shared_url",
    "take_leave_decision",
    "link_handling_enabled",
    "open_link_settings",
    "stop",
    "notification_permission",
    "install_apk",
];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
