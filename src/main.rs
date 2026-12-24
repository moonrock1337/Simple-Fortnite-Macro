#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("This application is intended for Windows.");
}

#[cfg(windows)]
mod app {
    slint::include_modules!();
    use slint::ComponentHandle;
    use std::io;
    use std::mem::{size_of, zeroed};
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Mutex, OnceLock};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use serde::{Deserialize, Serialize};
    use winapi::shared::minwindef::{DWORD, LPARAM, LRESULT, UINT, WPARAM};

    use winapi::um::processthreadsapi::GetCurrentThreadId;
    use winapi::um::winuser::{
        CallNextHookEx, GetMessageW, INPUT, INPUT_KEYBOARD, INPUT_MOUSE, KBDLLHOOKSTRUCT,
        KEYBDINPUT, LLKHF_INJECTED, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
        MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, MSLLHOOKSTRUCT, PM_NOREMOVE, PeekMessageW,
        PostThreadMessageW, SendInput, SetWindowsHookExW, UnhookWindowsHookEx, VK_BACK, VK_CAPITAL,
        VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F2, VK_F3, VK_F4, VK_F5,
        VK_F6, VK_F7, VK_F8, VK_F9, VK_F10, VK_F11, VK_F12, VK_HOME, VK_INSERT, VK_LCONTROL,
        VK_LEFT, VK_LMENU, VK_LSHIFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RCONTROL, VK_RETURN, VK_RIGHT,
        VK_RMENU, VK_RSHIFT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, WH_KEYBOARD_LL, WH_MOUSE_LL,
        WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_QUIT,
        WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
        XBUTTON1, XBUTTON2,
    };
    use winapi::um::winuser::{
        GetForegroundWindow, GetMessageExtraInfo, GetWindowThreadProcessId, MSG, PM_REMOVE,
        WH_GETMESSAGE, WM_NULL,
    };

    const HC_ACTION: i32 = 0;
    const KEYEVENTF_KEYUP: DWORD = 0x0002;
    const LLMHF_INJECTED: DWORD = 0x00000001;

    const COMMON_KEY_VALUES: &[u16] = &[
        0x30,
        0x31,
        0x32,
        0x33,
        0x34,
        0x35,
        0x36,
        0x37,
        0x38,
        0x39, // 0-9
        0x41,
        0x42,
        0x43,
        0x44,
        0x45,
        0x46,
        0x47,
        0x48,
        0x49,
        0x4A,
        0x4B,
        0x4C,
        0x4D,
        0x4E,
        0x4F,
        0x50,
        0x51,
        0x52,
        0x53,
        0x54,
        0x55,
        0x56,
        0x57,
        0x58,
        0x59,
        0x5A, // A-Z
        VK_BACK as u16,
        VK_CAPITAL as u16,
        VK_CONTROL as u16,
        VK_DELETE as u16,
        VK_DOWN as u16,
        VK_END as u16,
        VK_ESCAPE as u16,
        VK_HOME as u16,
        VK_INSERT as u16,
        VK_LEFT as u16,
        VK_MENU as u16,
        VK_NEXT as u16,
        VK_PRIOR as u16,
        VK_RETURN as u16,
        VK_RIGHT as u16,
        VK_SHIFT as u16,
        VK_SPACE as u16,
        VK_TAB as u16,
        VK_UP as u16,
        VK_F1 as u16,
        VK_F2 as u16,
        VK_F3 as u16,
        VK_F4 as u16,
        VK_F5 as u16,
        VK_F6 as u16,
        VK_F7 as u16,
        VK_F8 as u16,
        VK_F9 as u16,
        VK_F10 as u16,
        VK_F11 as u16,
        VK_F12 as u16,
    ];

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    enum MouseButton {
        Left,
        Right,
        Middle,
        X1,
        X2,
    }

    impl MouseButton {
        fn label(self) -> &'static str {
            match self {
                Self::Left => "LMB",
                Self::Right => "RMB",
                Self::Middle => "MMB",
                Self::X1 => "X1",
                Self::X2 => "X2",
            }
        }

        fn mouse_data(self) -> DWORD {
            match self {
                Self::X1 => XBUTTON1 as DWORD,
                Self::X2 => XBUTTON2 as DWORD,
                _ => 0,
            }
        }

        fn event_flags(self, down: bool) -> DWORD {
            match (self, down) {
                (Self::Left, true) => MOUSEEVENTF_LEFTDOWN,
                (Self::Left, false) => MOUSEEVENTF_LEFTUP,
                (Self::Right, true) => MOUSEEVENTF_RIGHTDOWN,
                (Self::Right, false) => MOUSEEVENTF_RIGHTUP,
                (Self::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
                (Self::Middle, false) => MOUSEEVENTF_MIDDLEUP,
                (Self::X1, true) | (Self::X2, true) => MOUSEEVENTF_XDOWN,
                (Self::X1, false) | (Self::X2, false) => MOUSEEVENTF_XUP,
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    enum Control {
        Key(u16),
        Mouse(MouseButton),
    }

    #[derive(Clone, Copy, Debug)]
    struct Config {
        trigger: Control,
        output: Control,
        press_delay_ms: u64,
        release_delay_ms: u64,
    }

    #[derive(Clone, Copy, Debug)]
    struct SpamConfig {
        trigger: Control,
        output: Control,
        cps: u32,
    }

    #[derive(Clone, Copy)]
    enum RuntimeConfig {
        Hold(Config),
        Spam(SpamConfig),
    }

    #[derive(Debug)]
    struct RuntimeState {
        trigger_down: bool,
        output_down: bool,
        generation: u64,
    }

    struct Runtime {
        config: RuntimeConfig,
        state: Mutex<RuntimeState>,
        stop: AtomicBool,
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    enum ControlKind {
        Keyboard,
        Mouse,
    }

    #[derive(Clone, PartialEq, Serialize, Deserialize)]
    struct ControlEditor {
        kind: ControlKind,
        key: u16,
        key_input: String,
        mouse: MouseButton,
    }

    impl ControlEditor {
        fn keyboard(key: u16) -> Self {
            Self {
                kind: ControlKind::Keyboard,
                key,
                key_input: format!("0x{key:02X}"),
                mouse: MouseButton::Left,
            }
        }

        fn control(&self, title: &str) -> Result<Control, String> {
            match self.kind {
                ControlKind::Keyboard => parse_key(&self.key_input)
                    .map(Control::Key)
                    .ok_or_else(|| format!("Could not recognize the key: {title}.")),
                ControlKind::Mouse => Ok(Control::Mouse(self.mouse)),
            }
        }
    }
    #[derive(Clone, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    struct SavedSettings {
        trigger: ControlEditor,
        output: ControlEditor,
        press_delay_ms: u64,
        release_delay_ms: u64,
        spam_trigger: ControlEditor,
        spam_output: ControlEditor,
        spam_cps: u32,
        spam2_trigger: ControlEditor,
        spam2_output: ControlEditor,
        spam2_cps: u32,
        #[serde(alias = "stop_key")]
        toggle_key: u16,
    }
    impl Default for SavedSettings {
        fn default() -> Self {
            Self {
                toggle_key: VK_F12 as u16,
                trigger: ControlEditor::keyboard(VK_F6 as u16),
                output: ControlEditor::keyboard(VK_SPACE as u16),
                press_delay_ms: 50,
                release_delay_ms: 50,
                spam_trigger: ControlEditor::keyboard(VK_F7 as u16),
                spam_output: ControlEditor::keyboard(VK_SPACE as u16),
                spam_cps: 10,
                spam2_trigger: ControlEditor::keyboard(VK_F8 as u16),
                spam2_output: ControlEditor::keyboard(VK_SPACE as u16),
                spam2_cps: 10,
            }
        }
    }
    fn settings_path() -> Option<std::path::PathBuf> {
        if let Some(app_data) = std::env::var_os("APPDATA") {
            let directory = std::path::PathBuf::from(app_data).join("Moonrock Fortnite Macros");
            let _ = std::fs::create_dir_all(&directory);
            return Some(directory.join("settings.json"));
        }
        std::env::current_exe().ok().and_then(|path| {
            path.parent()
                .map(|parent| parent.join("moonrock_settings.json"))
        })
    }

    fn load_settings() -> Option<SavedSettings> {
        let path = settings_path()?;
        if let Ok(data) = std::fs::read_to_string(&path) {
            if let Ok(settings) = serde_json::from_str(&data) {
                return Some(settings);
            }
        }

        let app_data = std::env::var_os("APPDATA")?;
        let legacy_path = std::path::PathBuf::from(app_data)
            .join("Moonrock RustLng Macro")
            .join("settings.json");
        let data = std::fs::read_to_string(legacy_path).ok()?;
        serde_json::from_str(&data).ok()
    }

    const MOUSE_BUTTONS: [MouseButton; 5] = [
        MouseButton::Left,
        MouseButton::Right,
        MouseButton::Middle,
        MouseButton::X1,
        MouseButton::X2,
    ];

    impl SavedSettings {
        fn controls(&self) -> [&ControlEditor; 6] {
            [
                &self.trigger,
                &self.output,
                &self.spam_trigger,
                &self.spam_output,
                &self.spam2_trigger,
                &self.spam2_output,
            ]
        }

        fn config(&self, index: usize) -> Result<RuntimeConfig, String> {
            let controls = self.controls();
            let trigger = controls[index * 2].control("trigger")?;
            let output = controls[index * 2 + 1].control("output")?;
            if index == 0 {
                Ok(RuntimeConfig::Hold(Config {
                    trigger,
                    output,
                    press_delay_ms: self.press_delay_ms,
                    release_delay_ms: self.release_delay_ms,
                }))
            } else {
                Ok(RuntimeConfig::Spam(SpamConfig {
                    trigger,
                    output,
                    cps: if index == 1 {
                        self.spam_cps
                    } else {
                        self.spam2_cps
                    },
                }))
            }
        }

        fn choose(&mut self, slot: i32, name: &str) -> Result<(), String> {
            let button = MOUSE_BUTTONS
                .into_iter()
                .find(|b| b.label().eq_ignore_ascii_case(name.trim()));
            let editor = if let Some(mouse) = button {
                if slot >= 6 {
                    return Err("Choose a keyboard shortcut.".into());
                }
                ControlEditor {
                    kind: ControlKind::Mouse,
                    mouse,
                    ..ControlEditor::keyboard(VK_SPACE as u16)
                }
            } else {
                let key = parse_key(name)
                    .filter(|k| (8..=254).contains(k))
                    .ok_or("Enter a key name or VK code such as 0x75.")?;
                ControlEditor::keyboard(key)
            };
            let mut next = self.clone();
            match slot {
                0 => next.trigger = editor,
                1 => next.output = editor,
                2 => next.spam_trigger = editor,
                3 => next.spam_output = editor,
                4 => next.spam2_trigger = editor,
                5 => next.spam2_output = editor,
                6 => next.toggle_key = editor.key,
                _ => return Err("Invalid selection".into()),
            }
            if !next.available_shortcut(next.toggle_key) {
                return Err("Choose a hotkey that differs from all triggers.".into());
            }
            *self = next;
            Ok(())
        }

        fn available_shortcut(&self, key: u16) -> bool {
            (8..=254).contains(&key)
                && self.controls().iter().step_by(2).all(|editor| {
                    !matches!(editor.control("trigger"), Ok(Control::Key(k)) if overlaps(k, key))
                })
        }

        fn sync(&self, ui: &MainWindow) {
            let mut labels: Vec<slint::SharedString> = self
                .controls()
                .iter()
                .map(|editor| match editor.control("key") {
                    Ok(Control::Key(k)) => key_name(k).into(),
                    Ok(Control::Mouse(button)) => button.label().into(),
                    Err(_) => "Select".into(),
                })
                .collect();
            labels.push(key_name(self.toggle_key).into());
            ui.set_keys(slint::ModelRc::new(slint::VecModel::from(labels)));
            ui.set_numbers(slint::ModelRc::new(slint::VecModel::from(vec![
                self.press_delay_ms as i32,
                self.release_delay_ms as i32,
                self.spam_cps as i32,
                self.spam2_cps as i32,
            ])));
            TOGGLE_KEY.store(self.toggle_key, Ordering::Release);
        }

        fn save(&self, ui: &MainWindow) {
            self.sync(ui);
            let result = settings_path()
                .ok_or_else(|| io::Error::other("Settings folder unavailable"))
                .and_then(|path| std::fs::write(path, serde_json::to_vec_pretty(self)?));
            ui.set_error(
                result
                    .err()
                    .map(|e| format!("Settings could not be saved: {e}"))
                    .unwrap_or_default()
                    .into(),
            );
        }
    }

    fn overlaps(a: u16, b: u16) -> bool {
        key_matches(a, b) || key_matches(b, a)
    }

    const ALL: i32 = 3;
    static TOGGLE_KEY: AtomicU16 = AtomicU16::new(0);
    static WINDOW: OnceLock<slint::Weak<MainWindow>> = OnceLock::new();
    static SESSIONS: Mutex<[Option<Arc<Runtime>>; 3]> = Mutex::new([None, None, None]);

    fn current_runtimes() -> [Option<Arc<Runtime>>; 3] {
        SESSIONS.lock().unwrap().clone()
    }

    fn toggle(
        settings: &SavedSettings,
        mouse: &mut Option<HookThread>,
        slot: i32,
        start: bool,
    ) -> Result<(), String> {
        let mut next = current_runtimes();
        for (i, session) in next.iter_mut().enumerate() {
            if slot != ALL && slot != i as i32 {
                continue;
            }
            if !start {
                if let Some(runtime) = session.take() {
                    runtime.stop.store(true, Ordering::Release);
                    release_output(&runtime);
                }
            } else if session.is_none() {
                *session = Some(Arc::new(Runtime {
                    config: settings.config(i)?,
                    state: Mutex::new(RuntimeState {
                        trigger_down: false,
                        output_down: false,
                        generation: 0,
                    }),
                    stop: AtomicBool::new(false),
                }));
            }
        }
        let needs_mouse = next
            .iter()
            .flatten()
            .any(|r| matches!(runtime_trigger(r), Control::Mouse(_)));
        if needs_mouse && mouse.is_none() {
            *mouse = Some(HookThread::start(WH_MOUSE_LL)?);
        }
        *SESSIONS.lock().unwrap() = next;
        if !needs_mouse {
            *mouse = None;
        }
        Ok(())
    }

    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        let ui = MainWindow::new()?;
        let mut settings = load_settings().unwrap_or_default();
        settings.press_delay_ms = settings.press_delay_ms.min(60000);
        settings.release_delay_ms = settings.release_delay_ms.min(60000);
        settings.spam_cps = settings.spam_cps.clamp(1, 1000);
        settings.spam2_cps = settings.spam2_cps.clamp(1, 1000);
        if !settings.available_shortcut(settings.toggle_key) {
            settings.toggle_key = (VK_F1..=VK_F12)
                .rev()
                .map(|v| v as u16)
                .find(|&v| settings.available_shortcut(v))
                .expect("three triggers cannot occupy all twelve function keys");
        }
        settings.sync(&ui);
        ui.set_active(slint::ModelRc::new(slint::VecModel::from(vec![false; 3])));
        let keys: Vec<slint::SharedString> = COMMON_KEY_VALUES
            .iter()
            .map(|&k| key_name(k).into())
            .collect();
        let settings = std::rc::Rc::new(std::cell::RefCell::new(settings));
        let weak = ui.as_weak();
        ui.on_open_picker(move |slot| {
            let ui = weak.unwrap();
            let mut choices = keys.clone();
            if slot < 6 {
                choices.extend(MOUSE_BUTTONS.map(|b| slint::SharedString::from(b.label())));
            }
            ui.set_choices(slint::ModelRc::new(slint::VecModel::from(choices)));
            ui.set_error("".into());
            ui.set_picking(slot);
        });
        let weak = ui.as_weak();
        let edit = settings.clone();
        ui.on_choose(move |slot, name| {
            let ui = weak.unwrap();
            let mut settings = edit.borrow_mut();
            match settings.choose(slot, &name) {
                Ok(()) => {
                    ui.set_picking(-1);
                    settings.save(&ui);
                }
                Err(e) => ui.set_error(e.into()),
            }
        });
        let weak = ui.as_weak();
        let edit = settings.clone();
        ui.on_change(move |slot, value| {
            let mut settings = edit.borrow_mut();
            match slot {
                0 => settings.press_delay_ms = value as u64,
                1 => settings.release_delay_ms = value as u64,
                2 => settings.spam_cps = value as u32,
                3 => settings.spam2_cps = value as u32,
                _ => return,
            }
            settings.save(&weak.unwrap());
        });
        let weak = ui.as_weak();
        let mouse = std::rc::Rc::new(std::cell::RefCell::new(None));
        let listener = mouse.clone();
        ui.on_toggle(move |slot, start| {
            let ui = weak.unwrap();
            ui.set_picking(-1);
            let result = toggle(&settings.borrow(), &mut listener.borrow_mut(), slot, start);
            ui.set_error(result.err().unwrap_or_default().into());
            ui.set_active(slint::ModelRc::new(slint::VecModel::from(
                current_runtimes()
                    .iter()
                    .map(Option::is_some)
                    .collect::<Vec<_>>(),
            )));
        });
        WINDOW
            .set(ui.as_weak())
            .map_err(|_| "Window already created")?;
        let keyboard = HookThread::start(WH_KEYBOARD_LL)?;
        let local = unsafe {
            SetWindowsHookExW(
                WH_GETMESSAGE,
                Some(window_message),
                null_mut(),
                GetCurrentThreadId(),
            )
        };
        if local.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        let result = ui.run();
        unsafe {
            UnhookWindowsHookEx(local);
        }
        drop(keyboard);
        ui.invoke_toggle(ALL, false);
        Ok(result?)
    }
    fn runtime_trigger(runtime: &Runtime) -> Control {
        match runtime.config {
            RuntimeConfig::Hold(config) => config.trigger,
            RuntimeConfig::Spam(config) => config.trigger,
        }
    }

    fn runtime_output(runtime: &Runtime) -> Control {
        match runtime.config {
            RuntimeConfig::Hold(config) => config.output,
            RuntimeConfig::Spam(config) => config.output,
        }
    }

    struct HookThread {
        id: u32,
        thread: Option<JoinHandle<()>>,
    }

    impl HookThread {
        fn start(kind: i32) -> Result<Self, String> {
            let (tx, rx) = channel();
            let thread = thread::Builder::new()
                .name("macro-input".into())
                .spawn(move || {
                    let mut message: winapi::um::winuser::MSG = unsafe { zeroed() };
                    let callback: winapi::um::winuser::HOOKPROC = if kind == WH_KEYBOARD_LL {
                        Some(keyboard_proc)
                    } else {
                        Some(mouse_proc)
                    };
                    unsafe {
                        PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE);
                        let hook = SetWindowsHookExW(kind, callback, null_mut(), 0);
                        if hook.is_null() {
                            let _ = tx.send(Err(format!(
                                "Input hook failed: {}",
                                io::Error::last_os_error()
                            )));
                            return;
                        }
                        if tx.send(Ok(GetCurrentThreadId())).is_ok() {
                            while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {}
                        }
                        UnhookWindowsHookEx(hook);
                    }
                })
                .map_err(|e| e.to_string())?;
            let id = rx.recv().map_err(|e| e.to_string())??;
            Ok(Self {
                id,
                thread: Some(thread),
            })
        }
    }
    impl Drop for HookThread {
        fn drop(&mut self) {
            unsafe {
                PostThreadMessageW(self.id, WM_QUIT, 0, 0);
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    const OWN_INPUT: usize = 0x4D524F43;

    fn toggle_from_keyboard() {
        if let Some(ui) = WINDOW.get() {
            let _ = ui.upgrade_in_event_loop(|ui| ui.invoke_toggle_all());
        }
    }

    // Handle the shortcut before Slint dispatches it to the focused control.
    unsafe extern "system" fn window_message(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION && wparam == PM_REMOVE as usize {
            let msg = unsafe { &mut *(lparam as *mut MSG) };
            if matches!(
                msg.message,
                WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP
            ) && unsafe { GetMessageExtraInfo() } as usize != OWN_INPUT
            {
                let key = match msg.wParam as i32 {
                    VK_CONTROL if msg.lParam & (1 << 24) != 0 => VK_RCONTROL,
                    VK_CONTROL => VK_LCONTROL,
                    VK_MENU if msg.lParam & (1 << 24) != 0 => VK_RMENU,
                    VK_MENU => VK_LMENU,
                    VK_SHIFT if (msg.lParam >> 16) & 255 == 0x36 => VK_RSHIFT,
                    VK_SHIFT => VK_LSHIFT,
                    vk => vk,
                };
                if key_matches(TOGGLE_KEY.load(Ordering::Acquire), key as u16) {
                    if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN)
                        && msg.lParam & (1 << 30) == 0
                    {
                        toggle_from_keyboard();
                    }
                    msg.message = WM_NULL;
                }
            }
        }
        unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
    }

    // Only physical shortcut presses are consumed. Ignore auto-repeat until key-up.
    thread_local! {
        static PRESSED: std::cell::RefCell<[bool;256]>=const {std::cell::RefCell::new([false;256])};
    }

    unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION {
            let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
            let down = matches!(wparam as UINT, WM_KEYDOWN | WM_SYSKEYDOWN);
            let up = matches!(wparam as UINT, WM_KEYUP | WM_SYSKEYUP);
            if info.flags & LLKHF_INJECTED == 0 && (down || up) && info.vkCode < 256 {
                let key = info.vkCode as u16;
                let shortcut = key_matches(TOGGLE_KEY.load(Ordering::Acquire), key);
                if shortcut {
                    let mut pid = 0;
                    unsafe {
                        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
                    }
                    if pid == std::process::id() {
                        PRESSED.with_borrow_mut(|pressed| pressed[key as usize] = down);
                        return unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) };
                    }
                }
                let held = PRESSED.with_borrow_mut(|pressed| {
                    let held = pressed[key as usize];
                    pressed[key as usize] = down && (held || shortcut);
                    held
                });
                if held || (down && shortcut) {
                    if down && !held {
                        toggle_from_keyboard();
                    }
                    return 1;
                }
                for runtime in current_runtimes().into_iter().flatten() {
                    if let Control::Key(trigger) = runtime_trigger(&runtime)
                        && key_matches(trigger, key)
                    {
                        handle_trigger(runtime, down);
                    }
                }
            }
        }
        unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
    }

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION {
            let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
            if info.flags & LLMHF_INJECTED == 0 {
                if let Some((button, is_down)) = mouse_event(wparam as UINT, info.mouseData) {
                    for runtime in current_runtimes().into_iter().flatten() {
                        if runtime_trigger(&runtime) == Control::Mouse(button) {
                            handle_trigger(runtime, is_down);
                        }
                    }
                }
            }
        }

        unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
    }

    fn mouse_event(message: UINT, mouse_data: DWORD) -> Option<(MouseButton, bool)> {
        match message {
            WM_LBUTTONDOWN => Some((MouseButton::Left, true)),
            WM_LBUTTONUP => Some((MouseButton::Left, false)),
            WM_RBUTTONDOWN => Some((MouseButton::Right, true)),
            WM_RBUTTONUP => Some((MouseButton::Right, false)),
            WM_MBUTTONDOWN => Some((MouseButton::Middle, true)),
            WM_MBUTTONUP => Some((MouseButton::Middle, false)),
            WM_XBUTTONDOWN => match (mouse_data >> 16) as u16 {
                XBUTTON1 => Some((MouseButton::X1, true)),
                XBUTTON2 => Some((MouseButton::X2, true)),
                _ => None,
            },
            WM_XBUTTONUP => match (mouse_data >> 16) as u16 {
                XBUTTON1 => Some((MouseButton::X1, false)),
                XBUTTON2 => Some((MouseButton::X2, false)),
                _ => None,
            },
            _ => None,
        }
    }

    fn key_matches(configured: u16, actual: u16) -> bool {
        match configured as i32 {
            VK_CONTROL => matches!(actual as i32, VK_CONTROL | VK_LCONTROL | VK_RCONTROL),
            VK_SHIFT => matches!(actual as i32, VK_SHIFT | VK_LSHIFT | VK_RSHIFT),
            VK_MENU => matches!(actual as i32, VK_MENU | VK_LMENU | VK_RMENU),
            _ => configured == actual,
        }
    }

    fn handle_trigger(runtime: Arc<Runtime>, is_down: bool) {
        if runtime.stop.load(Ordering::Acquire) {
            return;
        }

        let (generation, delay) = {
            let mut state = runtime.state.lock().expect("state mutex poisoned");
            if is_down {
                if state.trigger_down {
                    return;
                }
                state.trigger_down = true;
                state.generation = state.generation.wrapping_add(1);
                let delay = match runtime.config {
                    RuntimeConfig::Hold(config) => config.press_delay_ms,
                    RuntimeConfig::Spam(_) => 0,
                };
                (state.generation, delay)
            } else {
                if !state.trigger_down {
                    return;
                }
                state.trigger_down = false;
                let delay = match runtime.config {
                    RuntimeConfig::Hold(config) => config.release_delay_ms,
                    RuntimeConfig::Spam(_) => 0,
                };
                (state.generation, delay)
            }
        };

        if matches!(runtime.config, RuntimeConfig::Spam(_)) {
            if is_down {
                thread::spawn(move || spam_loop(runtime, generation));
            }
        } else if is_down {
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(delay));
                let mut state = runtime.state.lock().expect("state mutex poisoned");
                if runtime.stop.load(Ordering::Acquire)
                    || !state.trigger_down
                    || state.generation != generation
                    || state.output_down
                {
                    return;
                }
                send_control(runtime_output(&runtime), true);
                state.output_down = true;
            });
        } else {
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(delay));
                let mut state = runtime.state.lock().expect("state mutex poisoned");
                if runtime.stop.load(Ordering::Acquire)
                    || state.trigger_down
                    || state.generation != generation
                    || !state.output_down
                {
                    return;
                }
                send_control(runtime_output(&runtime), false);
                state.output_down = false;
            });
        }
    }

    fn release_output(runtime: &Arc<Runtime>) {
        let mut state = runtime.state.lock().expect("state mutex poisoned");
        if state.output_down {
            send_control(runtime_output(runtime), false);
            state.output_down = false;
        }
        state.trigger_down = false;
    }

    fn spam_loop(runtime: Arc<Runtime>, generation: u64) {
        let (output, cps) = match runtime.config {
            RuntimeConfig::Spam(config) => (config.output, config.cps.max(1)),
            RuntimeConfig::Hold(_) => return,
        };
        let interval = Duration::from_micros(1_000_000 / u64::from(cps));
        loop {
            {
                let state = runtime.state.lock().expect("state mutex poisoned");
                if runtime.stop.load(Ordering::Acquire)
                    || !state.trigger_down
                    || state.generation != generation
                {
                    return;
                }
            }
            send_control(output, true);
            send_control(output, false);
            thread::sleep(interval);
        }
    }

    fn send_control(control: Control, down: bool) {
        let mut input: INPUT = unsafe { zeroed() };
        match control {
            Control::Key(vk) => {
                input.type_ = INPUT_KEYBOARD;
                unsafe {
                    *input.u.ki_mut() = KEYBDINPUT {
                        wVk: vk,
                        wScan: 0,
                        dwFlags: if down { 0 } else { KEYEVENTF_KEYUP },
                        time: 0,
                        dwExtraInfo: OWN_INPUT,
                    };
                }
            }
            Control::Mouse(button) => {
                input.type_ = INPUT_MOUSE;
                unsafe {
                    *input.u.mi_mut() = MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: button.mouse_data(),
                        dwFlags: button.event_flags(down),
                        time: 0,
                        dwExtraInfo: 0,
                    };
                }
            }
        }

        let sent = unsafe { SendInput(1, &mut input, size_of::<INPUT>() as i32) };
        if sent != 1 {
            eprintln!(
                "Windows rejected the input event: {}",
                io::Error::last_os_error()
            );
        }
    }

    fn parse_key(input: &str) -> Option<u16> {
        let normalized = input.trim().to_ascii_uppercase();
        if normalized.is_empty() {
            return None;
        }

        if let Some(value) = normalized.strip_prefix("0X") {
            return u16::from_str_radix(value, 16)
                .ok()
                .filter(|value| *value <= 0xFF);
        }

        if normalized.len() > 1
            && let Ok(value) = normalized.parse::<u16>()
        {
            return (value <= 0xFF).then_some(value);
        }

        if normalized.len() == 1 {
            let byte = normalized.as_bytes()[0];
            if byte.is_ascii_alphanumeric() {
                return Some(byte as u16);
            }
        }

        match normalized.as_str() {
            "BACKSPACE" | "BACK" => Some(VK_BACK as u16),
            "CAPSLOCK" | "CAPS" => Some(VK_CAPITAL as u16),
            "CTRL" | "CONTROL" => Some(VK_CONTROL as u16),
            "DELETE" | "DEL" => Some(VK_DELETE as u16),
            "DOWN" | "ARROWDOWN" => Some(VK_DOWN as u16),
            "END" => Some(VK_END as u16),
            "ESC" | "ESCAPE" => Some(VK_ESCAPE as u16),
            "HOME" => Some(VK_HOME as u16),
            "INSERT" | "INS" => Some(VK_INSERT as u16),
            "LEFT" | "ARROWLEFT" => Some(VK_LEFT as u16),
            "ALT" => Some(VK_MENU as u16),
            "PAGEDOWN" | "PGDN" => Some(VK_NEXT as u16),
            "PAGEUP" | "PGUP" => Some(VK_PRIOR as u16),
            "ENTER" | "RETURN" => Some(VK_RETURN as u16),
            "RIGHT" | "ARROWRIGHT" => Some(VK_RIGHT as u16),
            "SHIFT" => Some(VK_SHIFT as u16),
            "SPACE" | "SPACEBAR" => Some(VK_SPACE as u16),
            "TAB" => Some(VK_TAB as u16),
            "UP" | "ARROWUP" => Some(VK_UP as u16),
            value if value.starts_with('F') => {
                let number = value[1..].parse::<u16>().ok()?;
                match number {
                    1 => Some(VK_F1 as u16),
                    2 => Some(VK_F2 as u16),
                    3 => Some(VK_F3 as u16),
                    4 => Some(VK_F4 as u16),
                    5 => Some(VK_F5 as u16),
                    6 => Some(VK_F6 as u16),
                    7 => Some(VK_F7 as u16),
                    8 => Some(VK_F8 as u16),
                    9 => Some(VK_F9 as u16),
                    10 => Some(VK_F10 as u16),
                    11 => Some(VK_F11 as u16),
                    12 => Some(VK_F12 as u16),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn key_name(vk: u16) -> String {
        match vk as i32 {
            VK_BACK => "Backspace".to_owned(),
            VK_CAPITAL => "CapsLock".to_owned(),
            VK_CONTROL => "Ctrl".to_owned(),
            VK_DELETE => "Delete".to_owned(),
            VK_DOWN => "Down".to_owned(),
            VK_END => "End".to_owned(),
            VK_ESCAPE => "Escape".to_owned(),
            VK_HOME => "Home".to_owned(),
            VK_INSERT => "Insert".to_owned(),
            VK_LEFT => "Left".to_owned(),
            VK_MENU => "Alt".to_owned(),
            VK_NEXT => "PageDown".to_owned(),
            VK_PRIOR => "PageUp".to_owned(),
            VK_RETURN => "Enter".to_owned(),
            VK_RIGHT => "Right".to_owned(),
            VK_SHIFT => "Shift".to_owned(),
            VK_SPACE => "Space".to_owned(),
            VK_TAB => "Tab".to_owned(),
            VK_UP => "Up".to_owned(),
            VK_F1..=VK_F12 => format!("F{}", vk as i32 - VK_F1 + 1),
            value if (b'A' as i32..=b'Z' as i32).contains(&value) => {
                (value as u8 as char).to_string()
            }
            value if (b'0' as i32..=b'9' as i32).contains(&value) => {
                (value as u8 as char).to_string()
            }
            _ => format!("0x{vk:02X}"),
        }
    }
}

#[cfg(windows)]
fn main() {
    if let Err(error) = app::run() {
        eprintln!("GUI error: {error}");
    }
}
