//! M13 单实例：GUI 已在运行时再次启动（双击 exe），不再开第二个实例，
//! 而是把已有主窗口唤到前台后立即退出。
//! 仅作用于「无参数 GUI 启动」；CLI 子命令不受影响（GUI 运行时仍可用 CLI 读写数据）。

/// 单实例判定后的动作（纯逻辑，便于单测）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceAction {
    /// 没有其它实例：继续正常启动 GUI
    Continue,
    /// 已有实例：尝试唤起它的主窗口后立即退出
    ActivateAndExit,
}

/// 依据「命名互斥量是否已被占用」与「是否找到已有主窗口」决定动作。
/// - 互斥量未被占用 → `Continue`（即使枚举到窗口也忽略，不该出现这种情况）
/// - 互斥量已被占用 → `ActivateAndExit`（找到窗口就唤起；没找到也退出，绝不开第二个实例）
pub fn decide(mutex_taken: bool, window_found: bool) -> InstanceAction {
    if mutex_taken {
        let _ = window_found;
        InstanceAction::ActivateAndExit
    } else {
        InstanceAction::Continue
    }
}

/// 主窗口标题（与 `gui::WINDOW_TITLE` 同源，避免两处漂移）。
pub const MAIN_WINDOW_TITLE: &str = crate::gui::WINDOW_TITLE;

/// GUI 启动前调用。返回 `true` 表示可以继续启动 GUI；
/// 返回 `false` 表示已有实例在运行（已尽力唤起它的窗口），调用方应立即以退出码 0 结束。
pub fn acquire_or_activate() -> bool {
    imp::acquire_or_activate()
}

#[cfg(windows)]
mod imp {
    use super::{decide, InstanceAction, MAIN_WINDOW_TITLE};
    use std::ffi::c_void;
    use std::ptr;

    type Hwnd = *mut c_void;

    /// 命名互斥量（会话内唯一）；句柄由首个实例持有到进程结束。
    const MUTEX_NAME: &str = "Local\\costCraftSingleInstance";
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    const HWND_TOPMOST: Hwnd = -1isize as Hwnd;
    const HWND_NOTOPMOST: Hwnd = -2isize as Hwnd;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attrs: *mut c_void, initial_owner: i32, name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: unsafe extern "system" fn(Hwnd, isize) -> i32, lparam: isize) -> i32;
        fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
        fn IsIconic(hwnd: Hwnd) -> i32;
        fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
        fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32)
            -> i32;
    }

    struct FindData {
        target: Vec<u16>,
        found: Hwnd,
    }

    unsafe extern "system" fn enum_proc(hwnd: Hwnd, lparam: isize) -> i32 {
        let data = &mut *(lparam as *mut FindData);
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n > 0 && &buf[..n as usize] == data.target.as_slice() {
            data.found = hwnd;
            return 0; // 找到即停止枚举
        }
        1
    }

    /// 精确匹配主窗口标题找窗口（winit 的窗口类名不唯一，不能用类名找）。
    fn find_main_window() -> Hwnd {
        let mut data = FindData {
            target: MAIN_WINDOW_TITLE.encode_utf16().collect(),
            found: ptr::null_mut(),
        };
        unsafe {
            EnumWindows(enum_proc, &mut data as *mut FindData as isize);
        }
        data.found
    }

    unsafe fn activate(hwnd: Hwnd) {
        let cmd = if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW };
        ShowWindow(hwnd, cmd);
        if SetForegroundWindow(hwnd) == 0 {
            // 前台锁兜底：先置顶再取消置顶，尽量把窗口带到前面
            SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            SetWindowPos(
                hwnd,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            SetForegroundWindow(hwnd);
        }
    }

    pub fn acquire_or_activate() -> bool {
        let name: Vec<u16> = MUTEX_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe { CreateMutexW(ptr::null_mut(), 0, name.as_ptr()) };
        if handle.is_null() {
            // 拿不到互斥量：按「没有其它实例」处理，绝不因此把程序锁死
            return true;
        }
        let taken = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let hwnd = if taken { find_main_window() } else { ptr::null_mut() };
        match decide(taken, !hwnd.is_null()) {
            InstanceAction::Continue => {
                // 故意不调用 CloseHandle：让互斥量存活到进程结束（裸指针无 Drop，不会被自动关闭）
                let _keep_mutex_alive = handle;
                true
            }
            InstanceAction::ActivateAndExit => {
                if !hwnd.is_null() {
                    unsafe { activate(hwnd) };
                }
                false
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    /// 非 Windows：不做单实例限制。
    pub fn acquire_or_activate() -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{decide, InstanceAction, MAIN_WINDOW_TITLE};

    #[test]
    fn no_other_instance_continues() {
        assert_eq!(decide(false, false), InstanceAction::Continue);
        assert_eq!(decide(false, true), InstanceAction::Continue);
    }

    #[test]
    fn existing_instance_with_window_activates_and_exits() {
        assert_eq!(decide(true, true), InstanceAction::ActivateAndExit);
    }

    #[test]
    fn existing_instance_without_window_still_exits() {
        assert_eq!(decide(true, false), InstanceAction::ActivateAndExit);
    }

    #[test]
    fn title_matches_gui_window_title() {
        assert_eq!(MAIN_WINDOW_TITLE, crate::gui::WINDOW_TITLE);
        assert!(MAIN_WINDOW_TITLE.contains("costCraft"));
    }
}
