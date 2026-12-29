//! M12 窗口最小化进系统托盘（v0.12.0）。
//! - 纯逻辑（状态机 `tray_step` / 菜单命令映射 `menu_action`）放在顶层，全平台可编译、可单测；
//! - 真实托盘仅在 `#[cfg(windows)]` 下编译：独立线程 + 隐藏顶层窗口（`CreateWindowExW` + 自定义 WNDPROC）
//!   + `Shell_NotifyIconW`（NIM_ADD / NIM_DELETE）+ `GetMessageW` 消息循环；
//!   Win32 调用全部手写 `extern "system"` FFI（不引入新依赖，风格同 `main.rs` 的 `AttachConsole` 先例）；
//! - 非 Windows 为空实现（只为能编译；`supported()` 恒 false，GUI 侧整体跳过托盘逻辑）。
//! 线程模型：托盘线程 → GUI 线程走 `std::sync::mpsc`（`TrayEvent::{IconResult, Show, Quit}`），
//! GUI 侧在 `App::logic` 每帧 `try_recv`；托盘线程另持 `egui::Context` 克隆，发事件后 `request_repaint()` 唤醒事件循环
//! （窗口隐藏时 eframe 只跑 `App::logic`、不跑 egui pass，靠这条唤醒驱动）。

/// 托盘线程 → GUI 线程的事件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    /// 托盘图标左键单击 / 双击，或右键菜单「打开主窗口」→ 恢复窗口并聚焦
    Show,
    /// 右键菜单「退出」→ 正常退出进程（托盘图标已先删除）
    Quit,
    /// 托盘线程对 `show_icon` 请求的结果：`Shell_NotifyIconW(NIM_ADD)` 成功与否
    ///（已含最多 3 次重试；全部失败才 `ok = false`）。GUI 只在 `ok = true` 时才隐藏窗口。
    IconResult { ok: bool },
}

use std::time::{Duration, Instant};

/// 恢复防抖宽限期：点托盘恢复后，在视口明确回报一次 `Some(false)` 之前，这段时间内忽略
/// `minimized == Some(true)`（事件驱动视口的残留信号），消除「点托盘图标后窗口闪一下又缩回托盘」。
/// 超时仍未确认恢复则放弃等待、回 `Visible`（下一帧若仍 `Some(true)` 才按正常规则隐藏）。
pub const RESTORE_GRACE: Duration = Duration::from_millis(1500);

/// 图标添加确认超时（兜底）：进入 `Hiding`（已请求显示托盘图标）后，超过这段时间仍没收到托盘线程的
/// `TrayEvent::IconResult`，就放弃等待、回退到 `Visible`（不隐藏窗口，窗口保持系统默认最小化在任务栏）。
pub const ICON_CONFIRM_TIMEOUT: Duration = Duration::from_millis(2000);

/// M12 托盘状态：窗口显示中 / 已请求加托盘图标等确认 / 已隐藏到托盘 / 已请求恢复、等视口确认（防抖）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayState {
    Visible,
    /// 已请求托盘线程添加图标（`show_icon`），等 `IconResult` 确认；**这一态绝不隐藏窗口**。
    /// `since` = 进入本态的时刻（只用于 `ICON_CONFIRM_TIMEOUT` 超时兜底；状态机只读不改写）。
    Hiding {
        since: Instant,
    },
    Hidden,
    /// 已向窗口发 `Visible(true)` + `Minimized(false)` + `Focus`，正等视口报一次 `Some(false)`。
    /// `since` = 进入恢复态的时刻（只用于 `RESTORE_GRACE` 超时兜底；状态机只读不改写）。
    Restoring {
        since: Instant,
    },
}

/// 状态机每帧的输入（二者其一：本帧收到了托盘图标结果，否则用视口最小化状态）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayInput {
    /// 视口最小化状态（`egui::ViewportInfo::minimized`）。
    Minimized(Option<bool>),
    /// 托盘线程回报的图标添加结果（`TrayEvent::IconResult { ok }`）。
    IconResult { ok: bool },
    /// M14：本帧窗口关闭按钮（×）被点击且已被 `CancelClose` 拦下——与「最小化」同样收进托盘。
    CloseRequested,
    /// M15：启动时即请求收进托盘（窗口以不可见方式创建，避免开机闪一下窗口）。
    StartHidden,
}

/// 状态机单帧输出：下一状态 + 是否执行「隐藏窗口到托盘」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayStep {
    pub next: TrayState,
    pub hide_window: bool,
}

/// 托盘最小化状态机（纯函数：不读时钟，`now` 由调用方传入，便于单测）。
///
/// 转移表（**唯一隐藏边 = `Hiding` + `IconResult { ok: true }`**：托盘图标确认添加成功后才隐藏窗口）：
/// - `Visible` + `Minimized(Some(true))` → `Hiding { since: now }`，`hide_window = false`（本帧绝不隐藏窗口，
///   只让调用方去请求显示图标）；
/// - `Visible` + `Minimized(Some(false) | None)` → 保持 `Visible`，不隐藏；
/// - `Visible` / `Hidden` + `IconResult`（非 Hiding 态的结果：晚到/重复）→ 状态不变、不隐藏；
/// - `Hiding` + `IconResult { ok: true }` → `Hidden` 且 `hide_window = true`（此刻才 `Visible(false)`）；
/// - `Hiding` + `IconResult { ok: false }` → `Visible`，不隐藏（回退普通最小化：窗口留在任务栏可点回）；
/// - `Hiding` + `Minimized(_)` 且 `now - since >= ICON_CONFIRM_TIMEOUT` → `Visible`，不隐藏（超时兜底）；
/// - `Hiding` + `Minimized(_)` 未超时 → 保持 `Hiding { since }`（`since` 原样透传，不重新取 now），不隐藏；
/// - `Hidden` + 任意 → 保持 `Hidden`、绝不重复隐藏（窗口用 `Visible(false)` 藏起来后 `IsIconic` 仍为真、
///   视口一直报 `Some(true)`，所以必须靠状态挡住重复隐藏）；
/// - `Restoring` + `Minimized(Some(false))` → 视口已确认恢复 → `Visible`，不隐藏；
/// - `Restoring` + `Minimized(Some(true) | None)` 且 `now - since >= RESTORE_GRACE` → 超时兜底 `Visible`，不隐藏
///   （下一帧若仍 `Some(true)` 才会重新走 `Visible → Hiding` 的正常流程）；
/// - `Restoring` 其余情况（未超时 / `IconResult`）→ 保持 `Restoring { since }`（`since` 原样透传），不隐藏。
pub fn tray_step(state: TrayState, input: TrayInput, now: Instant) -> TrayStep {
    let stay = |next: TrayState| TrayStep {
        next,
        hide_window: false,
    };
    match (state, input) {
        (TrayState::Visible, TrayInput::Minimized(Some(true))) => stay(TrayState::Hiding { since: now }),
        // M14：× 与最小化同一条路（先请求图标，确认成功才隐藏）
        (TrayState::Visible, TrayInput::CloseRequested) => stay(TrayState::Hiding { since: now }),
        // M15：带 `--tray` 启动：窗口本就不可见，直接走「图标确认成功才隐藏」的同一条路
        (TrayState::Visible, TrayInput::StartHidden) => stay(TrayState::Hiding { since: now }),
        (TrayState::Visible, _) => stay(TrayState::Visible),
        (TrayState::Hidden, _) => stay(TrayState::Hidden),
        (TrayState::Hiding { .. }, TrayInput::IconResult { ok: true }) => TrayStep {
            next: TrayState::Hidden,
            hide_window: true,
        },
        (TrayState::Hiding { .. }, TrayInput::IconResult { ok: false }) => stay(TrayState::Visible),
        (TrayState::Hiding { since }, TrayInput::Minimized(_)) => {
            if now.saturating_duration_since(since) >= ICON_CONFIRM_TIMEOUT {
                stay(TrayState::Visible)
            } else {
                stay(TrayState::Hiding { since })
            }
        }
        (TrayState::Restoring { .. }, TrayInput::Minimized(Some(false))) => stay(TrayState::Visible),
        (TrayState::Restoring { since }, TrayInput::Minimized(_)) => {
            if now.saturating_duration_since(since) >= RESTORE_GRACE {
                stay(TrayState::Visible)
            } else {
                stay(TrayState::Restoring { since })
            }
        }
        (TrayState::Restoring { since }, TrayInput::IconResult { .. }) => stay(TrayState::Restoring { since }),
        // M14/M15：已在尝试收进托盘 / 正在恢复时再收到 × 或启动隐藏请求，一律忽略（不改变状态、不隐藏）
        (TrayState::Hiding { since }, TrayInput::CloseRequested | TrayInput::StartHidden) => {
            stay(TrayState::Hiding { since })
        }
        (TrayState::Restoring { since }, TrayInput::CloseRequested | TrayInput::StartHidden) => {
            stay(TrayState::Restoring { since })
        }
    }
}

/// 托盘右键菜单命令 ID（`AppendMenuW` 的 uIDNewItem，`WM_COMMAND` 低字回传）。
pub const MENU_OPEN: u32 = 1;
pub const MENU_QUIT: u32 = 2;

/// 菜单命令 ID → 托盘事件（纯函数；未知 ID 忽略，返回 `None`）。
pub fn menu_action(cmd_id: u32) -> Option<TrayEvent> {
    match cmd_id {
        MENU_OPEN => Some(TrayEvent::Show),
        MENU_QUIT => Some(TrayEvent::Quit),
        _ => None,
    }
}

/// 当前平台是否支持托盘（非 Windows 为 false，GUI 侧直接跳过托盘逻辑）。
pub const fn supported() -> bool {
    cfg!(windows)
}

/// 诊断日志路径：`<数据目录>/tray-debug.log`（数据目录 = `model::data_dir()`：`COSTCRAFT_DATA_DIR` 覆盖 → `%APPDATA%\costCraft`）。
pub fn log_path() -> std::path::PathBuf {
    crate::model::data_dir().join("tray-debug.log")
}

/// 追加一行诊断日志到 `tray-debug.log`（**默认开启**，不需要任何环境变量）。
/// - 追加前若文件已超过 512 KB 先截断为 0（避免无限增长）；
/// - 内容只含托盘事件 / Win32 返回码 / 窗口动作，不含订阅数据等隐私内容；
/// - 写失败静默忽略（诊断用途，绝不影响托盘功能）；时间戳 = 本地 `YYYY-MM-DD HH:MM` + 秒。
pub fn log_line(msg: &str) {
    use std::io::Write;
    const MAX_LOG_BYTES: u64 = 512 * 1024;
    let path = log_path();
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > MAX_LOG_BYTES {
            let _ = std::fs::File::create(&path); // 截断为 0
        }
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let stamp = format!(
            "{}:{:02}",
            crate::model::now_local_stamp(),
            crate::model::now_unix().rem_euclid(60)
        );
        let _ = writeln!(f, "[{}] {}", stamp, msg);
    }
}

/// `tray-probe` 隐藏诊断子命令（`costCraft tray-probe`）：不开 GUI，在主线程逐组试验
/// `Shell_NotifyIconW(NIM_ADD)` 的参数组合，用于排查本机 `NIM_ADD err=5`。
/// 单个变体描述（纯数据，全平台可编译、可单测；Win32 调用见 `imp::run_probe`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeVariant {
    /// 变体名（输出行第一列）
    pub name: &'static str,
    /// `NOTIFYICONDATAW.cbSize` 取值方式
    pub cb: ProbeCbSize,
    /// 窗口形态
    pub window: ProbeWindow,
    /// `uID`
    pub uid: u32,
    /// `uFlags` 组合
    pub flags: ProbeFlags,
    /// 图标来源
    pub icon: ProbeIcon,
    /// `uCallbackMessage`
    pub callback: ProbeCallback,
    /// `NIM_ADD` 之后立刻追加的动作
    pub after: ProbeAfter,
}

/// `cbSize` 取值：`976`（Vista+ 当前布局）/ `952`（旧布局）/ `size_of::<NotifyIconDataW>()`（实际结构大小）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeCbSize {
    Current,
    Legacy952,
    Actual,
}

/// 窗口形态：隐藏（当前）/ `WS_VISIBLE` 显示 / `WS_EX_TOOLWINDOW` / `HWND_MESSAGE` 消息专用窗口。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeWindow {
    Hidden,
    Visible,
    ToolWindow,
    MessageOnly,
}

/// `uFlags` 组合：当前 `NIF_MESSAGE|NIF_ICON|NIF_TIP` / 仅 `NIF_ICON` / `NIF_ICON|NIF_TIP` / 加 `NIF_INFO` / 加 `NIF_SHOWTIP`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeFlags {
    MessageIconTip,
    IconOnly,
    IconTip,
    MessageIconTipInfo,
    MessageIconTipShowTip,
}

/// 图标来源：`LoadImageW(模块, 资源 1, 16×16)`（当前）/ `LoadIconW(模块, 资源 1)` /
/// `LoadIconW(NULL, IDI_APPLICATION)` / `LoadImageW(..., LR_SHARED)`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeIcon {
    LoadImageRes,
    LoadIconRes,
    LoadIconSystem,
    LoadImageShared,
}

/// `uCallbackMessage`：`WM_APP+1`（当前）/ `WM_USER+1`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeCallback {
    WmApp1,
    WmUser1,
}

/// `NIM_ADD` 之后的动作：无 / `NIM_SETVERSION`（`NOTIFYICON_VERSION_4` / `NOTIFYICON_VERSION`）/ `Shell_NotifyIconGetRect`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeAfter {
    None,
    SetVersion4,
    SetVersion3,
    GetRect,
}

/// 生成 `tray-probe` 要试的全部变体：第一个是当前线上配置的基线，其余每个只改一个变量（单变量排查）。
/// 共 19 个：基线 + cbSize×2 + 窗口×3 + uID×2 + uFlags×4 + 图标×3 + 回调×1 + 添加后动作×3。
pub fn probe_variants() -> Vec<ProbeVariant> {
    let base = ProbeVariant {
        name: "baseline_current",
        cb: ProbeCbSize::Current,
        window: ProbeWindow::Hidden,
        uid: 1,
        flags: ProbeFlags::MessageIconTip,
        icon: ProbeIcon::LoadImageRes,
        callback: ProbeCallback::WmApp1,
        after: ProbeAfter::None,
    };
    vec![
        base,
        ProbeVariant { name: "cbsize_952_legacy", cb: ProbeCbSize::Legacy952, ..base },
        ProbeVariant { name: "cbsize_struct_size", cb: ProbeCbSize::Actual, ..base },
        ProbeVariant { name: "window_ws_visible", window: ProbeWindow::Visible, ..base },
        ProbeVariant { name: "window_ex_toolwindow", window: ProbeWindow::ToolWindow, ..base },
        ProbeVariant { name: "window_hwnd_message", window: ProbeWindow::MessageOnly, ..base },
        ProbeVariant { name: "uid_100", uid: 100, ..base },
        ProbeVariant { name: "uid_0", uid: 0, ..base },
        ProbeVariant { name: "flags_icon_only", flags: ProbeFlags::IconOnly, ..base },
        ProbeVariant { name: "flags_icon_tip", flags: ProbeFlags::IconTip, ..base },
        ProbeVariant { name: "flags_icon_tip_info", flags: ProbeFlags::MessageIconTipInfo, ..base },
        ProbeVariant { name: "flags_icon_tip_showtip", flags: ProbeFlags::MessageIconTipShowTip, ..base },
        ProbeVariant { name: "icon_loadicon_res", icon: ProbeIcon::LoadIconRes, ..base },
        ProbeVariant { name: "icon_loadicon_system", icon: ProbeIcon::LoadIconSystem, ..base },
        ProbeVariant { name: "icon_loadimage_shared", icon: ProbeIcon::LoadImageShared, ..base },
        ProbeVariant { name: "callback_wm_user1", callback: ProbeCallback::WmUser1, ..base },
        ProbeVariant { name: "setversion_4", after: ProbeAfter::SetVersion4, ..base },
        ProbeVariant { name: "setversion_3", after: ProbeAfter::SetVersion3, ..base },
        ProbeVariant { name: "getrect_after_add", after: ProbeAfter::GetRect, ..base },
    ]
}

/// `tray-probe` 输出行：`[时间戳] 变体名 | ok=<0/1> | err=<GetLastError 或 HRESULT> | 备注`。
pub fn probe_line(stamp: &str, name: &str, ok: bool, err: u32, note: &str) -> String {
    format!(
        "[{}] {} | ok={} | err={} | {}",
        stamp,
        name,
        if ok { 1 } else { 0 },
        err,
        note
    )
}

/// `tray-probe` 行时间戳：本地 `YYYY-MM-DD HH:MM` + 秒（同 `log_line`）。
pub fn probe_stamp() -> String {
    format!(
        "{}:{:02}",
        crate::model::now_local_stamp(),
        crate::model::now_unix().rem_euclid(60)
    )
}

/// `tray-probe` 日志路径：`<数据目录>/tray-probe.log`（数据目录同 `log_path()`）。
pub fn probe_log_path() -> std::path::PathBuf {
    crate::model::data_dir().join("tray-probe.log")
}

/// 追加一行到 `tray-probe.log`（失败静默；stdout 侧已单独打印）。
pub fn probe_log_line(line: &str) {
    use std::io::Write;
    let path = probe_log_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(f, "{}", line);
    }
}

/// `tray-probe` 隐藏诊断子命令入口：不开 GUI，在**主线程**（非托盘子线程）逐组试验
/// `Shell_NotifyIconW(NIM_ADD)` 参数组合；结果逐行写 stdout 并追加 `<数据目录>/tray-probe.log`。
/// 恒返回退出码 0：任何单个变体失败都不影响退出码。
pub fn run_probe() -> i32 {
    #[cfg(windows)]
    {
        imp::run_probe()
    }
    #[cfg(not(windows))]
    {
        let line = probe_line(
            &probe_stamp(),
            "platform",
            false,
            0,
            "非 Windows：不支持托盘，跳过全部变体",
        );
        println!("{}", line);
        probe_log_line(&line);
        0
    }
}

#[cfg(windows)]
mod imp {
    use super::{log_line, menu_action, TrayEvent, MENU_OPEN, MENU_QUIT};
    use eframe::egui;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::sync::Mutex;
    use std::time::Duration;

    type Hwnd = *mut c_void;
    type Hinstance = *mut c_void;
    type Hicon = *mut c_void;
    type Hmenu = *mut c_void;

    // ---- Win32 手写 FFI（只声明用到的函数） ----

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(wc: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: Hwnd,
            menu: Hmenu,
            instance: Hinstance,
            param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn DestroyWindow(hwnd: Hwnd) -> i32;
        fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostQuitMessage(exit_code: i32);
        fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn RegisterWindowMessageW(name: *const u16) -> u32;
        fn LoadImageW(
            instance: Hinstance,
            name: *const u16,
            image_type: u32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> Hicon;
        fn CreatePopupMenu() -> Hmenu;
        fn AppendMenuW(menu: Hmenu, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(
            menu: Hmenu,
            flags: u32,
            x: i32,
            y: i32,
            reserved: i32,
            hwnd: Hwnd,
            rect: *const c_void,
        ) -> i32;
        fn DestroyMenu(menu: Hmenu) -> i32;
        fn GetCursorPos(point: *mut Point) -> i32;
        fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        fn EnumWindows(cb: unsafe extern "system" fn(Hwnd, isize) -> i32, lparam: isize) -> i32;
        fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
        fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
        fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32)
            -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconW(message: u32, data: *mut NotifyIconDataW) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(module_name: *const u16) -> Hinstance;
        fn GetLastError() -> u32;
        fn SetLastError(err_code: u32);
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
        lprivate: u32,
    }

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        instance: Hinstance,
        icon: Hicon,
        cursor: *mut c_void,
        background: *mut c_void,
        menu_name: *const u16,
        class_name: *const u16,
        icon_sm: Hicon,
    }

    /// `NOTIFYICONDATAW`（Vista+ 完整布局，x64 下 976 字节；cbSize 按实际大小传）。
    #[repr(C)]
    struct NotifyIconDataW {
        cb_size: u32,
        hwnd: Hwnd,
        id: u32,
        flags: u32,
        callback_message: u32,
        icon: Hicon,
        tip: [u16; 128],
        state: u32,
        state_mask: u32,
        info: [u16; 256],
        version: u32,
        info_title: [u16; 64],
        info_flags: u32,
        guid_item: [u8; 16],
        balloon_icon: Hicon,
    }

    // ---- 常量 ----

    const WS_OVERLAPPED: u32 = 0x0000_0000;
    const WM_NULL: u32 = 0x0000;
    const WM_DESTROY: u32 = 0x0002;
    const WM_CLOSE: u32 = 0x0010;
    const WM_COMMAND: u32 = 0x0111;
    const WM_CONTEXTMENU: u32 = 0x007B;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_APP: u32 = 0x8000;
    /// 托盘图标回调消息（`Shell_NotifyIconW` 的 uCallbackMessage）：lParam 低字是鼠标消息。
    const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
    /// GUI → 托盘线程：显示托盘图标（NIM_ADD），结果经 `TrayEvent::IconResult` 回报。
    const WM_TRAY_SHOW_ICON: u32 = WM_APP + 2;
    /// GUI → 托盘线程：移除托盘图标（NIM_DELETE；清理晚到/重复 `IconResult` 造成的孤儿图标）。
    const WM_TRAY_HIDE_ICON: u32 = WM_APP + 3;

    const NIF_MESSAGE: u32 = 0x0000_0001;
    const NIF_ICON: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;
    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_DELETE: u32 = 0x0000_0002;
    const MF_STRING: u32 = 0x0000_0000;
    const TPM_RIGHTBUTTON: u32 = 0x0000_0002;
    const IMAGE_ICON: u32 = 1;
    const LR_DEFAULTCOLOR: u32 = 0;
    const SM_CXSMICON: i32 = 49;
    const SM_CYSMICON: i32 = 50;

    /// 托盘图标：`build.rs` 以 `1 ICON` 资源嵌入了 `assets/icon.ico`，直接按资源 ID 取，不读文件。
    const ICON_RESOURCE_ID: usize = 1;
    const TRAY_ICON_ID: u32 = 1;
    const CLASS_NAME: &str = "CostCraftTrayWindowClass";
    const TIP_TEXT: &str = "costCraft · 订阅到期监测";
    const MENU_OPEN_TEXT: &str = "打开主窗口";
    const MENU_QUIT_TEXT: &str = "退出";

    // ---- 进程级共享状态（托盘窗口全进程唯一） ----

    /// 当前是否已 `NIM_ADD`（决定 NIM_DELETE / TaskbarCreated 重加）。
    static ICON_ADDED: AtomicBool = AtomicBool::new(false);
    /// `RegisterWindowMessageW("TaskbarCreated")` 的返回值（资源管理器重启广播）。
    static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
    /// 右键菜单是否正在显示（`TrackPopupMenu` 自带模态消息循环，防重入再弹第二个菜单）。
    static MENU_VISIBLE: AtomicBool = AtomicBool::new(false);
    /// 托盘线程 → GUI 线程的事件发送端（线程退出时清空）。
    static EVENT_TX: Mutex<Option<Sender<TrayEvent>>> = Mutex::new(None);
    /// 托盘线程持有的 egui 上下文克隆：发事件后 `request_repaint()` 唤醒事件循环。
    static WAKE_CTX: Mutex<Option<egui::Context>> = Mutex::new(None);

    /// 托盘控制器（GUI 线程持有）：`start` 拉起托盘线程，`poll` 收事件，`show_icon` / `shutdown` 发消息给隐藏窗口。
    pub struct TrayController {
        hwnd: isize,
        rx: Receiver<TrayEvent>,
    }

    impl TrayController {
        /// 启动托盘后台线程（单例；GUI 首次「隐藏到托盘」时惰性调用）。
        /// 隐藏窗口创建好后把 HWND 回传（最多等 2 秒）；失败时 `ready()` 为 false，GUI 不隐藏窗口。
        pub fn start(ctx: egui::Context) -> Self {
            let (tx, rx) = channel::<TrayEvent>();
            let (hwnd_tx, hwnd_rx) = channel::<isize>();
            let spawned = std::thread::Builder::new()
                .name("costCraft-tray".to_string())
                .spawn(move || {
                    if let Ok(mut slot) = EVENT_TX.lock() {
                        *slot = Some(tx);
                    }
                    if let Ok(mut slot) = WAKE_CTX.lock() {
                        *slot = Some(ctx);
                    }
                    let hwnd = unsafe { create_tray_window() };
                    log_line(&format!(
                        "托盘线程启动：隐藏窗口 hwnd=0x{:x}（0 表示创建失败）",
                        hwnd as usize
                    ));
                    let _ = hwnd_tx.send(hwnd as isize);
                    if !hwnd.is_null() {
                        unsafe { message_loop() };
                    }
                    // 消息循环结束（WM_QUIT）：清掉共享引用，线程自然退出
                    if let Ok(mut slot) = EVENT_TX.lock() {
                        *slot = None;
                    }
                    if let Ok(mut slot) = WAKE_CTX.lock() {
                        *slot = None;
                    }
                    ICON_ADDED.store(false, Ordering::SeqCst);
                });
            let hwnd = match spawned {
                Ok(_) => hwnd_rx.recv_timeout(Duration::from_secs(2)).unwrap_or(0),
                Err(_) => 0,
            };
            TrayController { hwnd, rx }
        }

        /// 托盘线程与隐藏窗口是否就绪（否则 GUI 不能把窗口藏起来，否则无法恢复）。
        pub fn ready(&self) -> bool {
            self.hwnd != 0
        }

        /// 请求显示托盘图标（GUI 进入 `Hiding` 时调用；托盘线程收到 `WM_TRAY_SHOW_ICON` 后执行 NIM_ADD
        ///（最多 3 次重试）并回报 `TrayEvent::IconResult { ok }`）。
        pub fn show_icon(&self) {
            if self.hwnd != 0 {
                unsafe { PostMessageW(self.hwnd as Hwnd, WM_TRAY_SHOW_ICON, 0, 0) };
            }
        }

        /// 请求移除托盘图标（非 `Hiding` 态收到晚到/重复的 `IconResult { ok: true }` 时清理孤儿图标）。
        pub fn hide_icon(&self) {
            if self.hwnd != 0 {
                unsafe { PostMessageW(self.hwnd as Hwnd, WM_TRAY_HIDE_ICON, 0, 0) };
            }
        }

        /// 非阻塞收取托盘线程发来的事件（GUI 每帧调用）。
        pub fn poll(&self) -> Option<TrayEvent> {
            self.rx.try_recv().ok()
        }

        /// 让托盘线程删除图标、销毁隐藏窗口并退出（`WM_CLOSE` → `WM_DESTROY` → `PostQuitMessage`）。
        pub fn shutdown(&self) {
            if self.hwnd != 0 {
                unsafe { PostMessageW(self.hwnd as Hwnd, WM_CLOSE, 0, 0) };
            }
        }
    }

    impl Drop for TrayController {
        fn drop(&mut self) {
            self.shutdown();
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 托盘线程 → GUI 线程：发事件 + 用 egui::Context 唤醒事件循环（窗口隐藏时驱动 `App::logic`）。
    fn notify(event: TrayEvent) {
        if let Ok(slot) = EVENT_TX.lock() {
            if let Some(tx) = slot.as_ref() {
                let _ = tx.send(event);
            }
        }
        if let Ok(slot) = WAKE_CTX.lock() {
            if let Some(ctx) = slot.as_ref() {
                ctx.request_repaint();
            }
        }
    }

    /// 在托盘线程创建隐藏顶层窗口（不显示；用于接收托盘回调与菜单命令）。
    unsafe fn create_tray_window() -> Hwnd {
        let instance = GetModuleHandleW(std::ptr::null());
        let class_name = wide(CLASS_NAME);
        let wc = WndClassExW {
            cb_size: size_of::<WndClassExW>() as u32,
            style: 0,
            wnd_proc: Some(tray_wndproc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            instance,
            icon: std::ptr::null_mut(),
            cursor: std::ptr::null_mut(),
            background: std::ptr::null_mut(),
            menu_name: std::ptr::null(),
            class_name: class_name.as_ptr(),
            icon_sm: std::ptr::null_mut(),
        };
        // 类已注册过时 RegisterClassExW 返回 0，不致命，继续建窗口
        RegisterClassExW(&wc);
        let title = wide("costCraft tray");
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null_mut(),
        );
        if !hwnd.is_null() {
            let taskbar_created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            TASKBAR_CREATED_MSG.store(taskbar_created, Ordering::SeqCst);
        }
        hwnd
    }

    /// 托盘线程消息循环：`GetMessageW` 无消息时阻塞（不忙等），`WM_QUIT` 返回 0 退出。
    unsafe fn message_loop() {
        let mut msg: Msg = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe extern "system" fn tray_wndproc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
        match msg {
            WM_TRAY_CALLBACK => {
                match (lparam & 0xFFFF) as u32 {
                    // 左键单击 / 双击 → 恢复窗口并聚焦（同时移除托盘图标）
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => show_window(hwnd),
                    // 右键 → 弹出菜单（选中后系统向本窗口发 WM_COMMAND）
                    WM_RBUTTONUP | WM_CONTEXTMENU => popup_menu(hwnd),
                    _ => {}
                }
                0
            }
            WM_COMMAND => {
                match menu_action((wparam & 0xFFFF) as u32) {
                    Some(TrayEvent::Show) => show_window(hwnd),
                    Some(TrayEvent::Quit) => {
                        // 退出前先 NIM_DELETE 删除托盘图标，再通知 GUI 线程正常退出
                        log_line("托盘线程收到菜单「退出」：先 NIM_DELETE 删除托盘图标，再通知 GUI 正常退出");
                        remove_icon(hwnd);
                        notify(TrayEvent::Quit);
                    }
                    // 菜单命令不会产生 IconResult（那是托盘线程 → GUI 的事件）；未知 ID 忽略
                    Some(TrayEvent::IconResult { .. }) | None => {}
                }
                0
            }
            WM_TRAY_SHOW_ICON => {
                // 显示图标请求：NIM_ADD 最多重试 3 次（间隔 200ms），无论成败都把结果回报 GUI
                log_line(&format!(
                    "托盘线程收到显示图标请求 WM_TRAY_SHOW_ICON hwnd=0x{:x} 已添加={}",
                    hwnd as usize,
                    ICON_ADDED.load(Ordering::SeqCst)
                ));
                let ok = add_icon_with_retry(hwnd);
                log_line(&format!(
                    "NIM_ADD 最终结果 ok={}（已回报 GUI：ok 才隐藏窗口，失败保持普通最小化）",
                    ok
                ));
                notify(TrayEvent::IconResult { ok });
                0
            }
            WM_TRAY_HIDE_ICON => {
                log_line("托盘线程收到移除图标请求 WM_TRAY_HIDE_ICON（清理晚到/孤儿图标）");
                remove_icon(hwnd);
                0
            }
            WM_CLOSE => {
                log_line("托盘线程收到 WM_CLOSE：销毁隐藏窗口");
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                remove_icon(hwnd);
                log_line("托盘线程收到 WM_DESTROY：PostQuitMessage 退出消息循环");
                PostQuitMessage(0);
                0
            }
            _ => {
                let taskbar_created = TASKBAR_CREATED_MSG.load(Ordering::SeqCst);
                if taskbar_created != 0 && msg == taskbar_created {
                    // 资源管理器重启会清空托盘区：图标处于显示态则重新添加（不回报 GUI，不改变状态机）
                    if ICON_ADDED.swap(false, Ordering::SeqCst) {
                        log_line("托盘线程收到 TaskbarCreated（资源管理器重启）：重新添加托盘图标");
                        let ok = add_icon_with_retry(hwnd);
                        log_line(&format!("TaskbarCreated 重加图标结果 ok={}", ok));
                    }
                    return 0;
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
    }

    /// 左键单击/双击 或 菜单「打开主窗口」：移除托盘图标 + 用 Win32 直接恢复主窗口 + 通知 GUI 同步状态。
    unsafe fn show_window(hwnd: Hwnd) {
        log_line("托盘线程收到 左键单击/双击 或 菜单「打开主窗口」→ 移除托盘图标并通知 GUI 恢复窗口（Show）");
        remove_icon(hwnd);
        // 实测：窗口处于「已隐藏 + 已最小化」时，egui 的 Visible(true)+Minimized(false) 不生效
        // （视口持续报 minimized=Some(true)，防抖超时后会被误判成再次最小化而重新藏回托盘），
        // 所以这里用 Win32 直接 SW_RESTORE + 置前；GUI 侧视口命令只作兜底。
        restore_main_window();
        notify(TrayEvent::Show);
    }

    const RESTORE_SW_RESTORE: i32 = 9;
    const RESTORE_HWND_TOPMOST: Hwnd = -1isize as Hwnd;
    const RESTORE_HWND_NOTOPMOST: Hwnd = -2isize as Hwnd;
    const RESTORE_SWP_NOSIZE: u32 = 0x0001;
    const RESTORE_SWP_NOMOVE: u32 = 0x0002;
    const RESTORE_SWP_NOACTIVATE: u32 = 0x0010;

    struct MainWinFind {
        target: Vec<u16>,
        found: Hwnd,
    }

    unsafe extern "system" fn find_main_proc(hwnd: Hwnd, lparam: isize) -> i32 {
        let data = &mut *(lparam as *mut MainWinFind);
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n > 0 && &buf[..n as usize] == data.target.as_slice() {
            data.found = hwnd;
            return 0; // 找到即停止枚举
        }
        1
    }

    /// 用 Win32 直接把主窗口恢复（SW_RESTORE）并尽量置前；找不到窗口时只记日志。
    unsafe fn restore_main_window() {
        let mut data = MainWinFind {
            target: crate::gui::WINDOW_TITLE.encode_utf16().collect(),
            found: std::ptr::null_mut(),
        };
        EnumWindows(find_main_proc, &mut data as *mut MainWinFind as isize);
        if data.found.is_null() {
            log_line("Win32 恢复主窗口失败：未找到标题匹配的主窗口");
            return;
        }
        ShowWindow(data.found, RESTORE_SW_RESTORE);
        if SetForegroundWindow(data.found) == 0 {
            SetWindowPos(
                data.found,
                RESTORE_HWND_TOPMOST,
                0,
                0,
                0,
                0,
                RESTORE_SWP_NOMOVE | RESTORE_SWP_NOSIZE,
            );
            SetWindowPos(
                data.found,
                RESTORE_HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                RESTORE_SWP_NOMOVE | RESTORE_SWP_NOSIZE | RESTORE_SWP_NOACTIVATE,
            );
            SetForegroundWindow(data.found);
        }
        log_line("Win32 已恢复主窗口（SW_RESTORE）并尝试置前");
    }

    /// 右键弹出菜单：两项「打开主窗口」「退出」。
    unsafe fn popup_menu(hwnd: Hwnd) {
        // 防重入：TrackPopupMenu 自带模态消息循环，期间若又收到右键回调不能再弹第二个菜单
        if MENU_VISIBLE.swap(true, Ordering::SeqCst) {
            return;
        }
        let menu = CreatePopupMenu();
        if !menu.is_null() {
            let open = wide(MENU_OPEN_TEXT);
            let quit = wide(MENU_QUIT_TEXT);
            AppendMenuW(menu, MF_STRING, MENU_OPEN as usize, open.as_ptr());
            AppendMenuW(menu, MF_STRING, MENU_QUIT as usize, quit.as_ptr());
            let mut pt = Point { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            // 弹出前置前台，否则点菜单外部时菜单不自动消失
            SetForegroundWindow(hwnd);
            TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            // 关闭菜单后补一条消息（KB135788：避免下次右键菜单不弹出）
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
        }
        MENU_VISIBLE.store(false, Ordering::SeqCst);
    }

    /// 单次 `Shell_NotifyIconW(NIM_ADD)` 尝试：小图标从 exe 内嵌资源（ID 1，`SM_CXSMICON` 尺寸）加载，
    /// tooltip 为成本口径名。每次尝试都写日志（第几次 / ok / GetLastError() / hIcon 是否为空 / cbSize）。
    /// 只有真正成功才把 `ICON_ADDED` 置 true（失败不记账，允许下次重试）。
    unsafe fn add_icon_once(hwnd: Hwnd, attempt: u32, max_attempts: u32) -> bool {
        let mut nid: NotifyIconDataW = std::mem::zeroed();
        nid.cb_size = size_of::<NotifyIconDataW>() as u32;
        nid.hwnd = hwnd;
        nid.id = TRAY_ICON_ID;
        nid.flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.callback_message = WM_TRAY_CALLBACK;
        let cx = GetSystemMetrics(SM_CXSMICON).max(16);
        let cy = GetSystemMetrics(SM_CYSMICON).max(16);
        nid.icon = LoadImageW(
            GetModuleHandleW(std::ptr::null()),
            ICON_RESOURCE_ID as *const u16,
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR,
        );
        for (dst, src) in nid
            .tip
            .iter_mut()
            .zip(TIP_TEXT.encode_utf16().chain(std::iter::once(0)))
        {
            *dst = src;
        }
        SetLastError(0);
        let ok = Shell_NotifyIconW(NIM_ADD, &mut nid);
        let err = GetLastError();
        log_line(&format!(
            "NIM_ADD[{}/{}] ok={} err={} hicon_null={} cx={} cy={} cb_size={} hwnd=0x{:x} id={}",
            attempt,
            max_attempts,
            ok,
            err,
            nid.icon.is_null(),
            cx,
            cy,
            nid.cb_size,
            hwnd as usize,
            nid.id
        ));
        if ok != 0 {
            ICON_ADDED.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    /// `NIM_ADD` 最多尝试 3 次（每次间隔约 200ms），全部失败才返回 false（由调用方回报 `IconResult { ok: false }`）。
    /// 图标已处于添加态时直接返回 true（不重复添加）。
    unsafe fn add_icon_with_retry(hwnd: Hwnd) -> bool {
        const MAX_ATTEMPTS: u32 = 3;
        const RETRY_INTERVAL: Duration = Duration::from_millis(200);
        if ICON_ADDED.load(Ordering::SeqCst) {
            log_line("托盘图标已处于添加态（ICON_ADDED=true）：跳过 NIM_ADD，直接回报 ok=true");
            return true;
        }
        for attempt in 1..=MAX_ATTEMPTS {
            if add_icon_once(hwnd, attempt, MAX_ATTEMPTS) {
                return true;
            }
            if attempt < MAX_ATTEMPTS {
                std::thread::sleep(RETRY_INTERVAL);
            }
        }
        false
    }

    /// `Shell_NotifyIconW(NIM_DELETE)`：只有此前确实添加成功过才调用（幂等），结果记日志。
    unsafe fn remove_icon(hwnd: Hwnd) {
        if !ICON_ADDED.swap(false, Ordering::SeqCst) {
            return;
        }
        let mut nid: NotifyIconDataW = std::mem::zeroed();
        nid.cb_size = size_of::<NotifyIconDataW>() as u32;
        nid.hwnd = hwnd;
        nid.id = TRAY_ICON_ID;
        SetLastError(0);
        let ok = Shell_NotifyIconW(NIM_DELETE, &mut nid);
        log_line(&format!(
            "NIM_DELETE ok={} err={} hwnd=0x{:x}",
            ok,
            GetLastError(),
            hwnd as usize
        ));
    }

    // ---- tray-probe：隐藏诊断子命令（排查 Shell_NotifyIconW(NIM_ADD) err=5） ----
    // 独立于托盘子线程：在主线程逐组试验参数组合；不改动托盘状态机 / 托盘线程现有逻辑。

    #[link(name = "user32")]
    extern "system" {
        fn LoadIconW(instance: Hinstance, name: *const u16) -> Hicon;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconGetRect(identifier: *const NotifyIconIdentifier, icon_rect: *mut Rect) -> i32;
    }

    const NIM_SETVERSION: u32 = 0x0000_0004;
    const NIF_INFO: u32 = 0x0000_0010;
    const NIF_SHOWTIP: u32 = 0x0000_0080;
    const NIIF_INFO: u32 = 0x0000_0001;
    const NOTIFYICON_VERSION: u32 = 3;
    const NOTIFYICON_VERSION_4: u32 = 4;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const LR_SHARED: u32 = 0x0000_8000;
    const IDI_APPLICATION: usize = 32512;
    const WM_USER: u32 = 0x0400;
    const PROBE_CLASS_NAME: &str = "CostCraftTrayProbeWindowClass";
    const PROBE_INFO_TEXT: &str = "costCraft tray-probe";

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    /// `NOTIFYICONIDENTIFIER`（`Shell_NotifyIconGetRect` 入参；x64 下 40 字节，GUID 按 4 字节对齐占 16 字节）。
    #[repr(C)]
    struct NotifyIconIdentifier {
        cb_size: u32,
        hwnd: Hwnd,
        uid: u32,
        guid_item: [u32; 4],
    }

    /// probe 专用窗口过程：只转发 `DefWindowProcW`，不触发托盘线程的任何行为。
    unsafe extern "system" fn probe_wndproc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    /// 逐行输出到 stdout 并追加到 `<数据目录>/tray-probe.log`（stdout 写失败不 panic）。
    fn probe_emit(name: &str, ok: bool, err: u32, note: &str) {
        use std::io::Write;
        let line = super::probe_line(&super::probe_stamp(), name, ok, err, note);
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{}", line);
        let _ = out.flush();
        super::probe_log_line(&line);
    }

    /// `ProbeFlags` → 实际传给 `NOTIFYICONDATAW.uFlags` 的位组合。
    fn probe_variant_flags(flags: super::ProbeFlags) -> u32 {
        use super::ProbeFlags::*;
        match flags {
            MessageIconTip => NIF_MESSAGE | NIF_ICON | NIF_TIP,
            IconOnly => NIF_ICON,
            IconTip => NIF_ICON | NIF_TIP,
            MessageIconTipInfo => NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_INFO,
            MessageIconTipShowTip => NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
        }
    }

    /// 解析 cbSize 变体 → (实际传给 `NOTIFYICONDATAW.cbSize` 的值, 备注)。
    fn probe_cb_size(cb: super::ProbeCbSize) -> (u32, String) {
        use super::ProbeCbSize::*;
        match cb {
            Current => (976, String::new()),
            Legacy952 => (952, String::new()),
            Actual => {
                let actual = size_of::<NotifyIconDataW>() as u32;
                let note = if actual == 976 {
                    "cbSize=size_of::<NotifyIconDataW>()=976（与当前 976 相同）".to_string()
                } else {
                    format!("cbSize=size_of::<NotifyIconDataW>()={}（与当前 976 不同）", actual)
                };
                (actual, note)
            }
        }
    }

    /// 跑单个变体：新建窗口 → 加载图标 → `Shell_NotifyIconW(NIM_ADD)` → 可选 after 动作 →
    /// `NIM_DELETE` 清理 → 销毁窗口；每步错误码都记录，任何失败都不 panic、继续下一组。
    unsafe fn run_probe_variant(v: &super::ProbeVariant) {
        use super::ProbeWindow::*;
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide(PROBE_CLASS_NAME);
        let title = wide("costCraft tray-probe");
        let message_only = (-3isize) as Hwnd; // HWND_MESSAGE
        let (ex_style, style, parent, x, y, w, h) = match v.window {
            Hidden => (0u32, WS_OVERLAPPED, std::ptr::null_mut(), 0, 0, 0, 0),
            Visible => (0u32, WS_OVERLAPPED | WS_VISIBLE, std::ptr::null_mut(), -32000, -32000, 32, 32),
            ToolWindow => (WS_EX_TOOLWINDOW, WS_OVERLAPPED, std::ptr::null_mut(), 0, 0, 0, 0),
            MessageOnly => (0u32, WS_OVERLAPPED, message_only, 0, 0, 0, 0),
        };
        let (cb_size, cb_note) = probe_cb_size(v.cb);

        // 1) 新建窗口
        SetLastError(0);
        let hwnd = CreateWindowExW(
            ex_style,
            class.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
            w,
            h,
            parent,
            std::ptr::null_mut(),
            instance,
            std::ptr::null_mut(),
        );
        let win_err = GetLastError();
        if hwnd.is_null() {
            probe_emit(
                v.name,
                false,
                win_err,
                &format!("CreateWindowExW 失败 window={:?} cb={}", v.window, cb_size),
            );
            return;
        }

        // 2) 加载图标
        let cx = GetSystemMetrics(SM_CXSMICON).max(16);
        let cy = GetSystemMetrics(SM_CYSMICON).max(16);
        SetLastError(0);
        let (hicon, icon_label) = match v.icon {
            super::ProbeIcon::LoadImageRes => (
                LoadImageW(instance, ICON_RESOURCE_ID as *const u16, IMAGE_ICON, cx, cy, LR_DEFAULTCOLOR),
                "LoadImageW(res1,SM_CXSMICON)",
            ),
            super::ProbeIcon::LoadIconRes => (
                LoadIconW(instance, ICON_RESOURCE_ID as *const u16),
                "LoadIconW(res1)",
            ),
            super::ProbeIcon::LoadIconSystem => (
                LoadIconW(std::ptr::null_mut(), IDI_APPLICATION as *const u16),
                "LoadIconW(IDI_APPLICATION)",
            ),
            super::ProbeIcon::LoadImageShared => (
                LoadImageW(
                    instance,
                    ICON_RESOURCE_ID as *const u16,
                    IMAGE_ICON,
                    cx,
                    cy,
                    LR_DEFAULTCOLOR | LR_SHARED,
                ),
                "LoadImageW(res1,SM_CXSMICON,LR_SHARED)",
            ),
        };
        let icon_err = GetLastError();

        // 3) NIM_ADD
        let cbmsg = match v.callback {
            super::ProbeCallback::WmApp1 => WM_APP + 1,
            super::ProbeCallback::WmUser1 => WM_USER + 1,
        };
        let flags = probe_variant_flags(v.flags);
        let mut nid: NotifyIconDataW = std::mem::zeroed();
        nid.cb_size = cb_size;
        nid.hwnd = hwnd;
        nid.id = v.uid;
        nid.flags = flags;
        nid.callback_message = cbmsg;
        nid.icon = hicon;
        for (dst, src) in nid
            .tip
            .iter_mut()
            .zip(TIP_TEXT.encode_utf16().chain(std::iter::once(0)))
        {
            *dst = src;
        }
        if v.flags == super::ProbeFlags::MessageIconTipInfo {
            for (dst, src) in nid
                .info
                .iter_mut()
                .zip(PROBE_INFO_TEXT.encode_utf16().chain(std::iter::once(0)))
            {
                *dst = src;
            }
            for (dst, src) in nid
                .info_title
                .iter_mut()
                .zip("tray-probe".encode_utf16().chain(std::iter::once(0)))
            {
                *dst = src;
            }
            nid.info_flags = NIIF_INFO;
        }
        SetLastError(0);
        let ok = Shell_NotifyIconW(NIM_ADD, &mut nid);
        let err = GetLastError();

        // 4) 添加后动作（NIM_SETVERSION / Shell_NotifyIconGetRect）
        let mut after_note = String::new();
        match v.after {
            super::ProbeAfter::None => {}
            super::ProbeAfter::SetVersion4 | super::ProbeAfter::SetVersion3 => {
                let ver = if v.after == super::ProbeAfter::SetVersion4 {
                    NOTIFYICON_VERSION_4
                } else {
                    NOTIFYICON_VERSION
                };
                let mut vnid: NotifyIconDataW = std::mem::zeroed();
                vnid.cb_size = cb_size;
                vnid.hwnd = hwnd;
                vnid.id = v.uid;
                vnid.version = ver;
                SetLastError(0);
                let vok = Shell_NotifyIconW(NIM_SETVERSION, &mut vnid);
                let verr = GetLastError();
                after_note = format!(" setversion(v{}) ok={} err={}", ver, vok, verr);
            }
            super::ProbeAfter::GetRect => {
                let ident = NotifyIconIdentifier {
                    cb_size: size_of::<NotifyIconIdentifier>() as u32,
                    hwnd,
                    uid: v.uid,
                    guid_item: [0u32; 4],
                };
                let mut rect = Rect {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                SetLastError(0);
                let hr = Shell_NotifyIconGetRect(&ident, &mut rect);
                let rerr = GetLastError();
                after_note = format!(
                    " getrect hr=0x{:08x} ok={} err={} rect=({},{},{},{}) ident_cb={}",
                    hr as u32,
                    (hr == 0) as u32,
                    rerr,
                    rect.left,
                    rect.top,
                    rect.right,
                    rect.bottom,
                    ident.cb_size
                );
            }
        }

        // 5) NIM_DELETE 清理（与添加同 cbSize / hwnd / uid）
        let mut dnid: NotifyIconDataW = std::mem::zeroed();
        dnid.cb_size = cb_size;
        dnid.hwnd = hwnd;
        dnid.id = v.uid;
        SetLastError(0);
        let del_ok = Shell_NotifyIconW(NIM_DELETE, &mut dnid);
        let del_err = GetLastError();

        // 6) 销毁窗口
        SetLastError(0);
        let destroy_ok = DestroyWindow(hwnd);
        let destroy_err = GetLastError();

        let note = format!(
            "cb={} window={:?} uid={} flags=0x{:x} icon={} hicon_null={} icon_err={} cbmsg=0x{:x} hwnd=0x{:x} del_ok={} del_err={} destroy_ok={} destroy_err={}{}{}",
            cb_size,
            v.window,
            v.uid,
            flags,
            icon_label,
            hicon.is_null(),
            icon_err,
            cbmsg,
            hwnd as usize,
            del_ok,
            del_err,
            destroy_ok,
            destroy_err,
            if cb_note.is_empty() {
                String::new()
            } else {
                format!(" {}", cb_note)
            },
            after_note
        );
        probe_emit(v.name, ok != 0, err, &note);
    }

    /// `tray-probe` 实现：在当前线程（main 主线程，非后台线程）逐组跑 `probe_variants()`，恒返回 0。
    pub fn run_probe() -> i32 {
        let class = wide(PROBE_CLASS_NAME);
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        unsafe {
            let wc = WndClassExW {
                cb_size: size_of::<WndClassExW>() as u32,
                style: 0,
                wnd_proc: Some(probe_wndproc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                instance,
                icon: std::ptr::null_mut(),
                cursor: std::ptr::null_mut(),
                background: std::ptr::null_mut(),
                menu_name: std::ptr::null(),
                class_name: class.as_ptr(),
                icon_sm: std::ptr::null_mut(),
            };
            SetLastError(0);
            let atom = RegisterClassExW(&wc);
            let reg_err = GetLastError();
            probe_emit(
                "setup_register_class",
                atom != 0,
                reg_err,
                &format!("atom={} class={}", atom, PROBE_CLASS_NAME),
            );
        }
        let variants = super::probe_variants();
        probe_emit(
            "setup_env",
            true,
            0,
            &format!(
                "variants={} thread={:?} data_dir={} log={}",
                variants.len(),
                std::thread::current().id(),
                crate::model::data_dir().display(),
                super::probe_log_path().display()
            ),
        );
        for v in &variants {
            unsafe { run_probe_variant(v) };
        }
        probe_emit(
            "done",
            true,
            0,
            &format!("全部 {} 个变体试验结束（退出码恒 0）", variants.len()),
        );
        0
    }
}

#[cfg(not(windows))]
mod imp {
    use super::TrayEvent;

    /// 非 Windows 空实现（只为保证可编译；`supported()` 为 false，GUI 不会走到这些方法）。
    #[allow(dead_code)]
    pub struct TrayController;

    #[allow(dead_code)]
    impl TrayController {
        pub fn start(_ctx: eframe::egui::Context) -> Self {
            TrayController
        }
        pub fn ready(&self) -> bool {
            false
        }
        pub fn show_icon(&self) {}
        pub fn hide_icon(&self) {}
        pub fn poll(&self) -> Option<TrayEvent> {
            None
        }
        pub fn shutdown(&self) {}
    }
}

pub use imp::TrayController;

#[cfg(test)]
mod tests {
    use super::*;

    /// `Visible` + `Some(true)` 只进入 `Hiding`（请求加图标、**本帧绝不隐藏窗口**）；其余可见态输入不动作；
    /// 非 Hiding 态收到 `IconResult` 不改变状态；已隐藏态无论视口报什么 / 过多久 / 收到任何 `IconResult`
    /// 都不重复隐藏、也不自行切回可见态。
    #[test]
    fn tray_step_visible_minimized_only_enters_hiding() {
        let now = Instant::now();
        // 进入隐藏流程的边：可见态 + 被最小化 → Hiding（hide_window = false，只等图标确认）
        assert_eq!(
            tray_step(TrayState::Visible, TrayInput::Minimized(Some(true)), now),
            TrayStep {
                next: TrayState::Hiding { since: now },
                hide_window: false,
            }
        );
        // None：视口还没报告最小化状态 → 不动作
        assert_eq!(
            tray_step(TrayState::Visible, TrayInput::Minimized(None), now),
            TrayStep {
                next: TrayState::Visible,
                hide_window: false,
            }
        );
        // Some(false)：正常显示 → 不动作
        assert_eq!(
            tray_step(TrayState::Visible, TrayInput::Minimized(Some(false)), now),
            TrayStep {
                next: TrayState::Visible,
                hide_window: false,
            }
        );
        // 非 Hiding 态收到 IconResult（晚到 / 重复）：状态不变、不隐藏（Visible 保持 Visible，Hidden 保持 Hidden）
        for ok in [true, false] {
            assert_eq!(
                tray_step(TrayState::Visible, TrayInput::IconResult { ok }, now),
                TrayStep {
                    next: TrayState::Visible,
                    hide_window: false,
                }
            );
            for later in [Duration::ZERO, Duration::from_millis(100), RESTORE_GRACE * 10] {
                assert_eq!(
                    tray_step(TrayState::Hidden, TrayInput::IconResult { ok }, now + later),
                    TrayStep {
                        next: TrayState::Hidden,
                        hide_window: false,
                    },
                    "已隐藏态 IconResult ok={ok} +{later:?} 不应再动作"
                );
            }
        }
        // 已隐藏：无论视口报什么、过多久，都不重复隐藏，也不自行切回可见态
        for m in [None, Some(false), Some(true)] {
            for later in [Duration::ZERO, Duration::from_millis(100), RESTORE_GRACE * 10] {
                assert_eq!(
                    tray_step(TrayState::Hidden, TrayInput::Minimized(m), now + later),
                    TrayStep {
                        next: TrayState::Hidden,
                        hide_window: false,
                    },
                    "已隐藏态 minimized={m:?} +{later:?} 不应再动作"
                );
            }
        }
    }

    /// `Hiding` 期间（已请求加图标、等确认结果）**不隐藏窗口**：视口各种取值、未超时的多帧都保持 Hiding，
    /// `since` 原样透传，临界前一刻（`ICON_CONFIRM_TIMEOUT - 1ms`）仍不隐藏。
    #[test]
    fn hiding_does_not_hide_while_waiting_for_icon_result() {
        let now = Instant::now();
        let hiding = TrayState::Hiding { since: now };
        for m in [Some(true), Some(false), None] {
            let s = tray_step(hiding, TrayInput::Minimized(m), now);
            assert!(!s.hide_window, "Hiding 期间不得隐藏窗口 minimized={m:?}");
            assert_eq!(s.next, hiding, "未超时保持 Hiding 且 since 不被改写");
        }
        // 倒计时期间连续多帧：始终不隐藏、since 一直是同一个
        let mut t = now;
        for _ in 0..8 {
            t += Duration::from_millis(100);
            let s = tray_step(hiding, TrayInput::Minimized(Some(true)), t);
            assert!(!s.hide_window);
            assert_eq!(s.next, hiding);
        }
        // 临界前一刻：仍不隐藏
        let s = tray_step(
            hiding,
            TrayInput::Minimized(Some(true)),
            now + ICON_CONFIRM_TIMEOUT - Duration::from_millis(1),
        );
        assert!(!s.hide_window);
        assert_eq!(s.next, hiding);
    }

    /// 确认成功才隐藏：`Hiding` + `IconResult { ok: true }` → `Hidden` 且 `hide_window = true`；
    /// 进入 `Hidden` 后不重复隐藏。
    #[test]
    fn hiding_confirmed_ok_hides_window() {
        let now = Instant::now();
        let hiding = TrayState::Hiding { since: now };
        for dt in [Duration::ZERO, Duration::from_millis(16), Duration::from_millis(400)] {
            let s = tray_step(hiding, TrayInput::IconResult { ok: true }, now + dt);
            assert!(s.hide_window, "只有 IconResult ok=true 才允许隐藏窗口");
            assert_eq!(s.next, TrayState::Hidden);
        }
        let s = tray_step(
            TrayState::Hidden,
            TrayInput::Minimized(Some(true)),
            now + Duration::from_millis(500),
        );
        assert!(!s.hide_window);
        assert_eq!(s.next, TrayState::Hidden);
    }

    /// 确认失败回退：`Hiding` + `IconResult { ok: false }` → `Visible`，**不隐藏**
    ///（窗口保持系统默认最小化在任务栏，用户随时能点回来）。
    #[test]
    fn hiding_confirmed_fail_falls_back_to_visible() {
        let now = Instant::now();
        let hiding = TrayState::Hiding { since: now };
        for dt in [Duration::ZERO, Duration::from_millis(16), Duration::from_millis(600)] {
            let s = tray_step(hiding, TrayInput::IconResult { ok: false }, now + dt);
            assert!(!s.hide_window, "图标添加失败绝不能隐藏窗口");
            assert_eq!(s.next, TrayState::Visible);
        }
    }

    /// `Hiding` 超时兜底：超过 `ICON_CONFIRM_TIMEOUT` 仍无 `IconResult` → 回 `Visible`，不隐藏。
    #[test]
    fn hiding_timeout_falls_back_to_visible() {
        let now = Instant::now();
        let hiding = TrayState::Hiding { since: now };
        for m in [Some(true), None, Some(false)] {
            // 恰好到点：兜底帧本身不隐藏，回 Visible
            let s = tray_step(hiding, TrayInput::Minimized(m), now + ICON_CONFIRM_TIMEOUT);
            assert!(!s.hide_window, "Hiding 超时兜底帧不得隐藏窗口 minimized={m:?}");
            assert_eq!(s.next, TrayState::Visible);
            // 已超时：同样回 Visible、不隐藏
            let s = tray_step(
                hiding,
                TrayInput::Minimized(m),
                now + ICON_CONFIRM_TIMEOUT + Duration::from_millis(300),
            );
            assert!(!s.hide_window);
            assert_eq!(s.next, TrayState::Visible);
        }
        assert_eq!(
            ICON_CONFIRM_TIMEOUT,
            Duration::from_millis(2000),
            "图标确认超时固定 2000ms"
        );
    }

    /// 失败（或超时）回退 `Visible` 后再次最小化能重新发起请求（允许重试，不永久放弃）：
    /// 重新进入 `Hiding`（`since` 为新的 now、仍不隐藏），新一次确认 ok 才隐藏。
    #[test]
    fn failed_hide_can_be_requested_again_on_next_minimize() {
        let t0 = Instant::now();
        let hiding = TrayState::Hiding { since: t0 };
        // 1) 第一次：NIM_ADD 失败回退 Visible
        let s = tray_step(
            hiding,
            TrayInput::IconResult { ok: false },
            t0 + Duration::from_millis(600),
        );
        assert!(!s.hide_window);
        assert_eq!(s.next, TrayState::Visible);
        // 2) 恢复后再最小化 → 重新进入 Hiding（新 since），仍不隐藏，等新的确认结果
        let t1 = t0 + Duration::from_millis(5000);
        let s = tray_step(s.next, TrayInput::Minimized(Some(true)), t1);
        assert!(!s.hide_window, "重新进入 Hiding 的帧也不隐藏");
        assert_eq!(s.next, TrayState::Hiding { since: t1 });
        // 3) 这次确认成功 → 才隐藏
        let s = tray_step(
            s.next,
            TrayInput::IconResult { ok: true },
            t1 + Duration::from_millis(16),
        );
        assert!(s.hide_window);
        assert_eq!(s.next, TrayState::Hidden);
        // 4) 超时兜底回退 Visible 后同样可再次发起
        let t2 = t1 + Duration::from_millis(10_000);
        let hiding2 = TrayState::Hiding { since: t2 };
        let s = tray_step(
            hiding2,
            TrayInput::Minimized(Some(true)),
            t2 + ICON_CONFIRM_TIMEOUT,
        );
        assert!(!s.hide_window);
        assert_eq!(s.next, TrayState::Visible);
        let t3 = t2 + ICON_CONFIRM_TIMEOUT + Duration::from_millis(100);
        let s = tray_step(s.next, TrayInput::Minimized(Some(true)), t3);
        assert!(!s.hide_window);
        assert_eq!(s.next, TrayState::Hiding { since: t3 });
    }

    /// 完整一轮：最小化 → 进入 Hiding（不隐藏）→ 等待期间不隐藏 → 确认 ok → 才隐藏
    /// → 隐藏期间多帧不重复隐藏 → 托盘恢复进 Restoring（残留 Some(true) 不闪回）→ 视口确认 Some(false) 回 Visible
    /// → 再次最小化 → Hiding → 确认 ok → 再次隐藏。
    #[test]
    fn tray_step_hide_restore_hide_cycle() {
        let now = Instant::now();
        // 1) 用户点最小化：只进入 Hiding，本帧绝不隐藏窗口
        let s1 = tray_step(TrayState::Visible, TrayInput::Minimized(Some(true)), now);
        assert!(!s1.hide_window, "进入 Hiding 的帧绝不隐藏窗口");
        let hiding = TrayState::Hiding { since: now };
        assert_eq!(s1.next, hiding);
        // 2) 等待确认期间（视口仍报 Some(true)）不隐藏
        let s = tray_step(s1.next, TrayInput::Minimized(Some(true)), now + Duration::from_millis(100));
        assert!(!s.hide_window);
        assert_eq!(s.next, hiding);
        // 3) 图标确认添加成功：此刻才隐藏
        let t_ok = now + Duration::from_millis(200);
        let s = tray_step(s.next, TrayInput::IconResult { ok: true }, t_ok);
        assert!(s.hide_window, "IconResult ok=true 才触发隐藏");
        assert_eq!(s.next, TrayState::Hidden);
        // 4) 隐藏后窗口 IsIconic 仍为真：连续多帧读到 Some(true) 也不得重复隐藏
        let mut state = s.next;
        let mut t = t_ok;
        for _ in 0..5 {
            t += Duration::from_millis(100);
            let s = tray_step(state, TrayInput::Minimized(Some(true)), t);
            assert!(!s.hide_window);
            assert_eq!(s.next, TrayState::Hidden);
            state = s.next;
        }
        // 5) 托盘 Show → 状态置 Restoring；恢复命令已发出但视口还残留 Some(true)：不得隐藏、也不提前回 Visible
        let since = t + Duration::from_millis(500);
        let restoring = TrayState::Restoring { since };
        let s = tray_step(restoring, TrayInput::Minimized(Some(true)), since + Duration::from_millis(16));
        assert!(!s.hide_window, "Restoring + 残留 Some(true) 不得隐藏");
        assert_eq!(s.next, restoring, "未确认恢复前保持 Restoring 且 since 透传");
        // 6) 视口明确报 Some(false) → 回 Visible、不隐藏
        let s = tray_step(s.next, TrayInput::Minimized(Some(false)), since + Duration::from_millis(32));
        assert!(!s.hide_window);
        assert_eq!(s.next, TrayState::Visible);
        // 7) 再次最小化 → 再次进入 Hiding → 确认 ok → 再次隐藏（状态机没被卡死）
        let t2 = since + Duration::from_millis(3000);
        let s2 = tray_step(s.next, TrayInput::Minimized(Some(true)), t2);
        assert!(!s2.hide_window);
        assert_eq!(s2.next, TrayState::Hiding { since: t2 });
        let s3 = tray_step(s2.next, TrayInput::IconResult { ok: true }, t2 + Duration::from_millis(16));
        assert!(s3.hide_window);
        assert_eq!(s3.next, TrayState::Hidden);
    }

    /// 防抖：恢复中收到残留 `Some(true)` → 不隐藏、状态仍为 `Restoring`（since 原样透传）；
    /// 未超时前的 `None` 也一样；多帧残留连续喂进来也绝不隐藏；`Restoring` 期间收到 `IconResult` 同样保持 Restoring。
    #[test]
    fn restore_ignores_stale_minimized_true_within_grace() {
        let now = Instant::now();
        let restoring = TrayState::Restoring { since: now };
        // 恢复后第一帧 / 后续帧残留 Some(true)
        let s = tray_step(restoring, TrayInput::Minimized(Some(true)), now + Duration::from_millis(50));
        assert!(!s.hide_window, "残留 Some(true) 不得触发隐藏（否则窗口闪一下又缩回托盘）");
        assert_eq!(s.next, restoring, "保持 Restoring 且 since 不被改写");
        // None 同样保持 Restoring
        let s = tray_step(restoring, TrayInput::Minimized(None), now + Duration::from_millis(200));
        assert!(!s.hide_window);
        assert_eq!(s.next, restoring);
        // 宽限期临界前一刻仍不隐藏
        let s = tray_step(
            restoring,
            TrayInput::Minimized(Some(true)),
            now + RESTORE_GRACE - Duration::from_millis(1),
        );
        assert!(!s.hide_window);
        assert_eq!(s.next, restoring);
        // Restoring 期间收到 IconResult（晚到/重复）：同样保持 Restoring、不隐藏
        for ok in [true, false] {
            let s = tray_step(restoring, TrayInput::IconResult { ok }, now + Duration::from_millis(60));
            assert!(!s.hide_window, "Restoring 期间收到 IconResult ok={ok} 不得隐藏");
            assert_eq!(s.next, restoring);
        }
        // 连续多帧残留 Some(true)：始终不隐藏、since 一直是同一个
        let mut state = restoring;
        let mut t = now;
        for _ in 0..5 {
            t += Duration::from_millis(100);
            let s = tray_step(state, TrayInput::Minimized(Some(true)), t);
            assert!(!s.hide_window);
            assert_eq!(s.next, restoring);
            state = s.next;
        }
        assert_eq!(RESTORE_GRACE, Duration::from_millis(1500), "宽限期固定 1500ms");
    }

    /// 防抖：恢复中收到 `Some(false)` → 视口已确认恢复 → 回 `Visible`、不隐藏。
    #[test]
    fn restore_confirmed_by_visible_false_returns_to_visible() {
        let now = Instant::now();
        let restoring = TrayState::Restoring { since: now };
        let s = tray_step(restoring, TrayInput::Minimized(Some(false)), now + Duration::from_millis(16));
        assert!(!s.hide_window);
        assert_eq!(s.next, TrayState::Visible);
        // 确认恢复后可见态下继续 Some(false) → 保持可见
        let s = tray_step(s.next, TrayInput::Minimized(Some(false)), now + Duration::from_millis(32));
        assert!(!s.hide_window);
        assert_eq!(s.next, TrayState::Visible);
    }

    /// 防抖超时兜底：恢复中 `Some(true)` / `None` 且已过 `RESTORE_GRACE` → 回 `Visible`、不隐藏；
    /// 兜底后的下一帧若仍 `Some(true)`，走正常流程（先进 `Hiding`、确认 ok 才隐藏，不会永久卡在兜底）。
    #[test]
    fn restore_grace_timeout_falls_back_to_visible() {
        let now = Instant::now();
        let restoring = TrayState::Restoring { since: now };
        for m in [Some(true), None] {
            // 恰好到点：兜底帧本身不隐藏，回 Visible
            let s = tray_step(restoring, TrayInput::Minimized(m), now + RESTORE_GRACE);
            assert!(!s.hide_window, "超时兜底帧不得隐藏 minimized={m:?}");
            assert_eq!(s.next, TrayState::Visible);
            // 已超时：同样回 Visible、不隐藏
            let s = tray_step(
                restoring,
                TrayInput::Minimized(m),
                now + RESTORE_GRACE + Duration::from_millis(500),
            );
            assert!(!s.hide_window);
            assert_eq!(s.next, TrayState::Visible);
        }
        // 兜底之后视口仍报 Some(true) → 按正常规则重新走 Visible → Hiding →（确认 ok）→ Hidden
        let t = now + RESTORE_GRACE + Duration::from_millis(600);
        let s = tray_step(TrayState::Visible, TrayInput::Minimized(Some(true)), t);
        assert!(!s.hide_window, "重新进入 Hiding 的帧不隐藏");
        assert_eq!(s.next, TrayState::Hiding { since: t });
        let s = tray_step(s.next, TrayInput::IconResult { ok: true }, t + Duration::from_millis(16));
        assert!(s.hide_window);
        assert_eq!(s.next, TrayState::Hidden);
    }

    /// 防抖不吞真正的最小化：恢复中 → 确认恢复（`Some(false)`）→ 之后再次 `Some(true)` → 进 Hiding → 确认 ok → 正常隐藏。
    #[test]
    fn restore_confirm_then_real_minimize_hides_again() {
        let now = Instant::now();
        let restoring = TrayState::Restoring { since: now };
        let s = tray_step(restoring, TrayInput::Minimized(Some(false)), now + Duration::from_millis(48));
        assert!(!s.hide_window);
        assert_eq!(s.next, TrayState::Visible);
        let t = now + Duration::from_millis(4000);
        let s = tray_step(s.next, TrayInput::Minimized(Some(true)), t);
        assert!(!s.hide_window, "先进入 Hiding 请求图标，本帧不隐藏");
        assert_eq!(s.next, TrayState::Hiding { since: t });
        let s = tray_step(s.next, TrayInput::IconResult { ok: true }, t + Duration::from_millis(16));
        assert!(s.hide_window, "确认恢复之后再最小化必须仍能进托盘");
        assert_eq!(s.next, TrayState::Hidden);
    }

    /// 菜单命令映射：「打开主窗口」→ Show，「退出」→ Quit，未知 ID 忽略。
    /// M14：× 关闭按钮与「最小化」同样收进托盘（Visible → Hiding，本帧绝不隐藏）。
    #[test]
    fn close_requested_enters_hiding_from_visible() {
        let now = Instant::now();
        let s = tray_step(TrayState::Visible, TrayInput::CloseRequested, now);
        assert_eq!(s.next, TrayState::Hiding { since: now });
        assert!(!s.hide_window, "× 触发的那一帧绝不能隐藏窗口");
    }

    /// M14：× 触发后，图标确认添加成功才隐藏；失败则回 Visible（由 GUI 决定放行关闭）。
    #[test]
    fn close_requested_then_icon_result() {
        let now = Instant::now();
        let s1 = tray_step(TrayState::Visible, TrayInput::CloseRequested, now);
        let ok = tray_step(
            s1.next,
            TrayInput::IconResult { ok: true },
            now + Duration::from_millis(16),
        );
        assert_eq!(ok.next, TrayState::Hidden);
        assert!(ok.hide_window);
        let fail = tray_step(
            s1.next,
            TrayInput::IconResult { ok: false },
            now + Duration::from_millis(16),
        );
        assert_eq!(fail.next, TrayState::Visible);
        assert!(!fail.hide_window);
    }

    /// M14：非 Visible 态收到关闭请求一律忽略（不改变状态、不隐藏）。
    #[test]
    fn close_requested_ignored_in_other_states() {
        let now = Instant::now();
        let hiding = TrayState::Hiding { since: now };
        let s = tray_step(hiding, TrayInput::CloseRequested, now + Duration::from_millis(10));
        assert_eq!(s.next, hiding);
        assert!(!s.hide_window);
        let restoring = TrayState::Restoring { since: now };
        let s2 = tray_step(restoring, TrayInput::CloseRequested, now + Duration::from_millis(10));
        assert_eq!(s2.next, restoring);
        assert!(!s2.hide_window);
        let s3 = tray_step(TrayState::Hidden, TrayInput::CloseRequested, now);
        assert_eq!(s3.next, TrayState::Hidden);
        assert!(!s3.hide_window);
    }

    /// M15：带 `--tray` 启动时直接进入 Hiding（本帧不隐藏——窗口本来就不可见），图标确认成功才 Hidden。
    #[test]
    fn start_hidden_enters_hiding_from_visible() {
        let now = Instant::now();
        let s = tray_step(TrayState::Visible, TrayInput::StartHidden, now);
        assert_eq!(s.next, TrayState::Hiding { since: now });
        assert!(!s.hide_window);
        let ok = tray_step(
            s.next,
            TrayInput::IconResult { ok: true },
            now + Duration::from_millis(16),
        );
        assert_eq!(ok.next, TrayState::Hidden);
        assert!(ok.hide_window);
    }

    /// M15：非 Visible 态收到启动隐藏请求一律忽略。
    #[test]
    fn start_hidden_ignored_in_other_states() {
        let now = Instant::now();
        let hiding = TrayState::Hiding { since: now };
        let s = tray_step(hiding, TrayInput::StartHidden, now + Duration::from_millis(10));
        assert_eq!(s.next, hiding);
        assert!(!s.hide_window);
        let restoring = TrayState::Restoring { since: now };
        let s2 = tray_step(restoring, TrayInput::StartHidden, now + Duration::from_millis(10));
        assert_eq!(s2.next, restoring);
        assert!(!s2.hide_window);
    }

    #[test]
    fn menu_action_maps_menu_ids_to_events() {
        assert_eq!(menu_action(MENU_OPEN), Some(TrayEvent::Show));
        assert_eq!(menu_action(MENU_QUIT), Some(TrayEvent::Quit));
        assert_eq!(menu_action(0), None);
        assert_eq!(menu_action(3), None);
        assert_eq!(menu_action(u32::MAX), None);
    }

    /// 右键菜单两项必须各自映射到唯一且不同的事件（且两个 ID 不能相同）。
    #[test]
    fn menu_has_two_distinct_items() {
        assert_ne!(MENU_OPEN, MENU_QUIT);
        let events: Vec<TrayEvent> = [MENU_OPEN, MENU_QUIT]
            .iter()
            .filter_map(|&id| menu_action(id))
            .collect();
        assert_eq!(events, vec![TrayEvent::Show, TrayEvent::Quit]);
    }

    #[test]
    fn supported_matches_target_platform() {
        assert_eq!(supported(), cfg!(windows));
    }

    /// 需要真实 Windows 桌面会话的手动冒烟（默认 ignored，不参与 `cargo test` 计数）：
    /// 托盘线程能创建隐藏窗口（ready）→ 无事件 → `show_icon` 后**必回报 `IconResult`**（NIM_ADD 最多 3 次重试；
    /// 本机可能 `ok=false`，例如 err=5 ERROR_ACCESS_DENIED，属已知问题）→ `shutdown` 后线程收尾不崩溃不卡死。
    /// 会写 `<数据目录>/tray-debug.log`；手动运行：`cargo test tray_thread -- --ignored --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore = "需要 Windows 桌面会话（会临时在托盘区显示一次图标，并写 <数据目录>/tray-debug.log）"]
    fn tray_thread_start_show_shutdown_smoke() {
        let tray = TrayController::start(eframe::egui::Context::default());
        assert!(tray.ready(), "托盘隐藏窗口应创建成功");
        assert_eq!(tray.poll(), None, "刚启动不应有托盘事件");
        tray.show_icon();
        // NIM_ADD 最多 3 次尝试（间隔 200ms）→ 托盘线程回报 IconResult
        let mut got: Option<TrayEvent> = None;
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if let Some(ev) = tray.poll() {
                got = Some(ev);
                break;
            }
        }
        assert!(
            matches!(got, Some(TrayEvent::IconResult { .. })),
            "show_icon 后应收到 IconResult（无论 NIM_ADD 成败），实际 {got:?}"
        );
        tray.shutdown();
        std::thread::sleep(std::time::Duration::from_millis(400));
        assert_eq!(tray.poll(), None);
    }

    /// `tray-probe` 变体表：第一个是当前线上配置的基线，其余每个相对基线只改一个变量；
    /// 维度全覆盖且变体名唯一（纯函数，不碰 Win32）。
    #[test]
    fn probe_variants_cover_all_dimensions() {
        let vs = probe_variants();
        assert_eq!(vs.len(), 19);
        let mut names: Vec<&str> = vs.iter().map(|v| v.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), vs.len(), "变体名不能重复");

        let base = &vs[0];
        assert_eq!(base.name, "baseline_current");
        assert_eq!(base.cb, ProbeCbSize::Current);
        assert_eq!(base.window, ProbeWindow::Hidden);
        assert_eq!(base.uid, 1);
        assert_eq!(base.flags, ProbeFlags::MessageIconTip);
        assert_eq!(base.icon, ProbeIcon::LoadImageRes);
        assert_eq!(base.callback, ProbeCallback::WmApp1);
        assert_eq!(base.after, ProbeAfter::None);

        // 其余每个变体相对基线只改一个变量（单变量排查，便于归因）
        for v in &vs[1..] {
            let diffs = [
                v.cb != base.cb,
                v.window != base.window,
                v.uid != base.uid,
                v.flags != base.flags,
                v.icon != base.icon,
                v.callback != base.callback,
                v.after != base.after,
            ]
            .iter()
            .filter(|d| **d)
            .count();
            assert_eq!(diffs, 1, "变体 {} 应相对基线只改一个变量", v.name);
        }

        // 各维度覆盖
        assert!(vs.iter().any(|v| v.cb == ProbeCbSize::Legacy952));
        assert!(vs.iter().any(|v| v.cb == ProbeCbSize::Actual));
        for w in [
            ProbeWindow::Hidden,
            ProbeWindow::Visible,
            ProbeWindow::ToolWindow,
            ProbeWindow::MessageOnly,
        ] {
            assert!(vs.iter().any(|v| v.window == w), "缺少窗口变体 {:?}", w);
        }
        for u in [1u32, 100, 0] {
            assert!(vs.iter().any(|v| v.uid == u), "缺少 uid={} 变体", u);
        }
        for f in [
            ProbeFlags::MessageIconTip,
            ProbeFlags::IconOnly,
            ProbeFlags::IconTip,
            ProbeFlags::MessageIconTipInfo,
            ProbeFlags::MessageIconTipShowTip,
        ] {
            assert!(vs.iter().any(|v| v.flags == f), "缺少 flags 变体 {:?}", f);
        }
        for i in [
            ProbeIcon::LoadImageRes,
            ProbeIcon::LoadIconRes,
            ProbeIcon::LoadIconSystem,
            ProbeIcon::LoadImageShared,
        ] {
            assert!(vs.iter().any(|v| v.icon == i), "缺少图标变体 {:?}", i);
        }
        for c in [ProbeCallback::WmApp1, ProbeCallback::WmUser1] {
            assert!(vs.iter().any(|v| v.callback == c), "缺少回调变体 {:?}", c);
        }
        for a in [ProbeAfter::SetVersion4, ProbeAfter::SetVersion3, ProbeAfter::GetRect] {
            assert!(vs.iter().any(|v| v.after == a), "缺少添加后动作变体 {:?}", a);
        }
    }

    /// `tray-probe` 输出行格式：`[时间戳] 变体名 | ok=<0/1> | err=<n> | 备注`；日志文件名 tray-probe.log。
    #[test]
    fn probe_line_formats_fields() {
        assert_eq!(
            probe_line("2026-12-29 20:10:07", "baseline_current", false, 5, "cb=976"),
            "[2026-12-29 20:10:07] baseline_current | ok=0 | err=5 | cb=976"
        );
        assert_eq!(
            probe_line("t", "x", true, 0, ""),
            "[t] x | ok=1 | err=0 | "
        );
        assert!(probe_log_path().ends_with("tray-probe.log"));
    }
}
