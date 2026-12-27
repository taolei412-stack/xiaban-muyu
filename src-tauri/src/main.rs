#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{
    menu::{CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder, SubmenuBuilder},
    tray::TrayIconBuilder,
    Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, State, WebviewWindow,
};

const XHS_URL: &str = "https://www.xiaohongshu.com/user/profile/655e151e00000000020343b8";

#[derive(Default)]
struct Saved(Mutex<Option<(PhysicalPosition<i32>, PhysicalSize<u32>)>>);

struct AlwaysOnTop(AtomicBool);

impl Default for AlwaysOnTop {
    fn default() -> Self {
        Self(AtomicBool::new(false))
    }
}

fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", "", url]).creation_flags(0x08000000);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// on=true 铺满屏幕，返回小窗原中心点(逻辑像素)；on=false 还原
#[tauri::command]
fn party(
    on: bool,
    win: WebviewWindow,
    saved: State<Saved>,
    aot: State<AlwaysOnTop>,
) -> Result<(f64, f64), String> {
    let e = |x: tauri::Error| x.to_string();
    let mut slot = saved.0.lock().unwrap_or_else(|p| p.into_inner());
    if on {
        let pos = win.outer_position().map_err(e)?;
        let size = win.outer_size().map_err(e)?;
        let mon = win.current_monitor().map_err(e)?.ok_or("未找到显示器")?;
        slot.get_or_insert((pos, size));
        let (target_pos, target_size) = if cfg!(target_os = "macos") {
            let area = mon.work_area();
            (area.position, area.size)
        } else {
            (*mon.position(), *mon.size())
        };
        let _ = win.set_always_on_top(true);
        win.set_resizable(true).map_err(e)?;
        win.set_position(target_pos).map_err(e)?;
        win.set_size(target_size).map_err(e)?;
        win.set_focus().map_err(e)?;
        let s = mon.scale_factor();
        return Ok((
            (pos.x - target_pos.x) as f64 / s + size.width as f64 / s / 2.0,
            (pos.y - target_pos.y) as f64 / s + size.height as f64 / s / 2.0,
        ));
    }
    if let Some((pos, size)) = slot.take() {
        win.set_size(size).map_err(e)?;
        win.set_position(pos).map_err(e)?;
        win.set_resizable(false).map_err(e)?;
    }
    let _ = win.set_always_on_top(aot.0.load(Ordering::Relaxed));
    Ok((0.0, 0.0))
}

/// 正常关机（不强制结束程序，未保存的文件仍会提示）
#[tauri::command]
fn shutdown() -> Result<(), String> {
    let (cmd_name, args): (&str, &[&str]) = if cfg!(windows) {
        ("shutdown", &["/s", "/t", "0"])
    } else if cfg!(target_os = "macos") {
        ("osascript", &["-e", "tell application \"System Events\" to shut down"])
    } else {
        ("systemctl", &["poweroff"])
    };
    let mut cmd = std::process::Command::new(cmd_name);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let ok = cmd.status().map_err(|e| e.to_string())?.success();
    if ok {
        Ok(())
    } else if cfg!(target_os = "macos") {
        Err("关机失败：请在「系统设置 → 隐私与安全性 → 自动化」允许控制 System Events".into())
    } else {
        Err("关机命令执行失败".into())
    }
}

#[tauri::command]
fn set_scale(scale: f64, win: WebviewWindow) -> Result<f64, String> {
    let e = |x: tauri::Error| x.to_string();
    let s = scale.clamp(0.65, 1.45);
    let w = (300.0 * s).round();
    let h = (440.0 * s).round();
    win.set_resizable(true).map_err(e)?;
    win.set_size(LogicalSize::new(w, h)).map_err(e)?;
    win.set_resizable(false).map_err(e)?;
    Ok(s)
}

#[tauri::command]
fn open_xhs() -> Result<(), String> {
    open_url(XHS_URL)
}

#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0)
}

fn bring_to_front(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        .manage(Saved::default())
        .manage(AlwaysOnTop::default())
        .setup(|app| {
            let show = MenuItemBuilder::with_id("show", "✨ 呼出小插件").build(app)?;
            let aot_item = CheckMenuItemBuilder::with_id("toggle_aot", "📌 窗口置顶（默认不遮挡）")
                .checked(false)
                .build(app)?;

            let skin_menu = SubmenuBuilder::new(app, "🎭 打工形态")
                .text("skin_0", "🧘 小和尚（首推）")
                .text("skin_1", "🐱 招财猫")
                .text("skin_2", "🐹 仓鼠跑轮")
                .build()?;

            let mode_menu = SubmenuBuilder::new(app, "🔊 音效模式")
                .text("mode_0", "🔊 音效 + 配乐")
                .text("mode_1", "🔔 仅保留音效")
                .text("mode_2", "🔇 静音")
                .build()?;

            let dance_menu = SubmenuBuilder::new(app, "🕺 下班舞曲")
                .text("dn_0", "😎 墨镜酷炫舞")
                .text("dn_1", "🎩 礼帽滑步舞")
                .text("dn_2", "🪭 广场扇子舞")
                .build()?;

            let scale_menu = SubmenuBuilder::new(app, "📏 整体缩放 (65%~145%)")
                .text("scale_up", "🔍 放大 (+10%)")
                .text("scale_down", "🔎 缩小 (-10%)")
                .text("scale_reset", "↺ 恢复默认 (100%)")
                .build()?;

            let settings = MenuItemBuilder::with_id("open_settings", "⚙️ 工资与上下班设置...").build(app)?;
            let demo = MenuItemBuilder::with_id("trigger_demo", "🎯 试敲演示 (15秒)").build(app)?;
            let party_btn = MenuItemBuilder::with_id("trigger_party", "🎉 试一下下班舞").build(app)?;
            let xhs = MenuItemBuilder::with_id("open_xhs", "❤️ 小红书主页（感谢支持）").build(app)?;
            let quit_btn = MenuItemBuilder::with_id("quit", "退出下班木鱼").build(app)?;

            let menu = MenuBuilder::new(app)
                .item(&show)
                .item(&aot_item)
                .separator()
                .item(&skin_menu)
                .item(&mode_menu)
                .item(&dance_menu)
                .item(&scale_menu)
                .separator()
                .item(&settings)
                .item(&demo)
                .item(&party_btn)
                .separator()
                .item(&xhs)
                .item(&quit_btn)
                .build()?;

            let aot_clone = aot_item.clone();
            let mut tray = TrayIconBuilder::new()
                .tooltip("下班木鱼")
                .menu(&menu)
                .show_menu_on_left_click(true)
                .on_menu_event(move |app, event| {
                    let id = event.id().as_ref();
                    match id {
                        "show" => bring_to_front(app),
                        "toggle_aot" => {
                            let state = app.state::<AlwaysOnTop>();
                            let next = !state.0.load(Ordering::Relaxed);
                            state.0.store(next, Ordering::Relaxed);
                            let _ = aot_clone.set_checked(next);
                            if let Some(win) = app.get_webview_window("main") {
                                let _ = win.set_always_on_top(next);
                            }
                        }
                        "open_xhs" => {
                            let _ = open_url(XHS_URL);
                        }
                        "quit" => app.exit(0),
                        "open_settings" | "trigger_demo" | "trigger_party"
                        | "skin_0" | "skin_1" | "skin_2"
                        | "mode_0" | "mode_1" | "mode_2"
                        | "dn_0" | "dn_1" | "dn_2"
                        | "scale_up" | "scale_down" | "scale_reset" => {
                            bring_to_front(app);
                            let _ = app.emit("tray-action", id);
                        }
                        _ => {}
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![party, quit, shutdown, open_xhs, set_scale])
        .run(tauri::generate_context!())
        .expect("启动失败");
}
