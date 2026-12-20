#![windows_subsystem = "windows"]

mod actions;
mod browser;
#[cfg(test)]
mod tests;
use actions::Action;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
mod details;
mod theme;
mod toolbar;

use std::path::{Path, PathBuf};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Ole::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
use windows_core::{Error, HSTRING, Result, w};

use browser::{BROWSE_FAILED, Browser, NAVIGATED};
use toolbar::*;

struct App {
    window: HWND,
    bar: Toolbar,
    tabs: RefCell<Vec<Rc<Browser>>>,
    active: Cell<usize>,
    pressed: RefCell<Option<Action>>,
}

fn alert(parent: Option<HWND>, message: &str) {
    unsafe {
        MessageBoxW(
            parent,
            &HSTRING::from(message),
            w!("Rust Explorer"),
            MB_OK | MB_ICONWARNING,
        );
    }
}

impl App {
    fn new() -> Result<Self> {
        unsafe {
            theme::follow_windows();
            let instance = GetModuleHandleW(None)?.into();
            let mut icon = SHSTOCKICONINFO {
                cbSize: size_of::<SHSTOCKICONINFO>() as u32,
                ..Default::default()
            };
            SHGetStockIconInfo(SIID_FOLDER, SHGSI_ICON, &mut icon)?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hIcon: icon.hIcon,
                hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
                lpszClassName: w!("RustExplorerWindow"),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(Error::from_thread());
            }
            let dpi = GetDpiForSystem() as i32;
            let window = CreateWindowExW(
                WS_EX_CONTROLPARENT,
                class.lpszClassName,
                w!("Rust Explorer"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                1180 * dpi / 96,
                760 * dpi / 96,
                None,
                None,
                Some(instance),
                None,
            )?;
            SetWindowPos(
                window,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED,
            )?;
            let bar = Toolbar::new(window)?;
            let browser = Browser::new(window, bar.layout()?)?;
            browser.show(true);
            Ok(Self {
                window,
                bar,
                tabs: RefCell::new(vec![Rc::new(browser)]),
                active: Cell::new(0),
                pressed: RefCell::default(),
            })
        }
    }

    fn go(&self) -> Result<()> {
        let input = text(self.bar.address);
        let current = self.browser().address();
        if input == current {
            self.focus_view();
            return Ok(());
        }
        let raw = input.to_os_string();
        let path = Path::new(&raw);
        if path.is_absolute() {
            return self.browser().open(path);
        }
        let base = PathBuf::from(current.to_os_string());
        if !base.is_absolute() || raw.is_empty() {
            return Err(Error::new(E_INVALIDARG, "Enter a full folder path."));
        }
        self.browser().open(&base.join(path))
    }

    fn focus_view(&self) {
        if let Ok(view) = self.browser().view() {
            unsafe {
                let _ = view.UIActivate(SVUIA_ACTIVATE_FOCUS.0 as u32);
            }
        }
    }

    fn browser(&self) -> Rc<Browser> {
        self.tabs.borrow()[self.active.get()].clone()
    }

    fn sync(&self) {
        let browser = self.browser();
        unsafe {
            let _ = SetWindowTextW(self.bar.address, &browser.address());
            let _ = SetWindowTextW(self.bar.search, w!(""));
            let _ = ShowWindow(self.bar.search, SW_HIDE);
            let _ = SetWindowTextW(
                self.window,
                &HSTRING::from(format!("{}  —  Rust Explorer", browser.title())),
            );
        }
        self.bar.details.clear();
        self.bar.counts.set((0, 0));
        self.bar.hide_address();
    }

    fn new_tab(&self) -> Result<()> {
        let tab = Rc::new(Browser::new(self.window, self.bar.layout()?)?);
        tab.this_pc()?;
        let index = self.tabs.borrow().len();
        self.tabs.borrow_mut().push(tab);
        self.switch(index);
        Ok(())
    }

    fn switch(&self, index: usize) {
        if index >= self.tabs.borrow().len() || index == self.active.get() {
            return;
        }
        let old = self.browser();
        self.active.set(index);
        let current = self.browser();
        current.show(true);
        old.show(false);
        self.sync();
        self.focus_view();
        self.counts();
    }

    fn close_tab(&self, index: usize) {
        let len = self.tabs.borrow().len();
        if index >= len {
            return;
        }
        if len == 1 {
            unsafe {
                let _ = PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            return;
        }
        if index == self.active.get() {
            self.switch(if index + 1 < len {
                index + 1
            } else {
                index - 1
            });
        }
        if index < self.active.get() {
            self.active.set(self.active.get() - 1);
        }
        let closed = self.tabs.borrow_mut().remove(index);
        drop(closed);
        self.bar.redraw();
    }

    fn command(&self, action: Action) {
        let boundary = matches!(action, Action::Back | Action::Forward | Action::Up);
        let go = action == Action::Go;
        if let Err(e) = self.execute(action)
            && !boundary
        {
            alert(Some(self.window), &e.message());
            if go {
                self.bar.edit_address();
            }
        }
    }

    fn arrange(&self) -> Result<()> {
        let rect = self.bar.layout()?;
        let tabs = self.tabs.borrow().clone();
        for tab in tabs {
            tab.resize(rect);
        }
        self.bar.redraw();
        Ok(())
    }

    fn counts(&self) {
        if let Ok(folder) = self.browser().folder() {
            unsafe {
                let counts = (
                    folder.ItemCount(SVGIO_ALLVIEW).unwrap_or_default(),
                    folder.ItemCount(SVGIO_SELECTION).unwrap_or_default(),
                );
                let mut mode = FOLDERVIEWMODE::default();
                let mut size = 0;
                let _ = folder.GetViewModeAndIconSize(&mut mode, &mut size);
                let changed = self.bar.view.replace(mode) != mode;
                let updated = self.bar.panel_open() && self.bar.details.update(&folder, counts.1);
                if self.bar.counts.replace(counts) != counts || changed || updated {
                    self.bar.redraw();
                }
            }
        }
    }

    fn key(&self, msg: &MSG) -> bool {
        use Action::*;
        let key = VIRTUAL_KEY(msg.wParam.0 as u16);
        let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 };
        let edit = self.bar.is_control(msg.hwnd);
        let ctrl = down(VK_CONTROL);
        let alt = down(VK_MENU);
        if key == VK_F6 {
            self.bar.begin_keys();
            return true;
        }
        if self.bar.key_mode() {
            match key {
                VK_LEFT | VK_UP => self.bar.move_key(-1),
                VK_RIGHT | VK_DOWN => self.bar.move_key(1),
                VK_TAB => self.bar.move_key(if down(VK_SHIFT) { -1 } else { 1 }),
                VK_RETURN | VK_SPACE => {
                    if let Some(action) = self.bar.finish_keys() {
                        self.command(action);
                    }
                }
                VK_ESCAPE => {
                    self.bar.finish_keys();
                    self.focus_view();
                }
                _ => return false,
            }
            return true;
        }
        match key {
            VK_L if ctrl => self.bar.edit_address(),
            VK_P if alt && down(VK_SHIFT) => self.command(Inspector),
            VK_D if alt => self.bar.edit_address(),
            VK_F if ctrl => self.bar.edit_search(),
            VK_T if ctrl => self.command(NewTab),
            VK_W if ctrl => self.close_tab(self.active.get()),
            VK_N if ctrl && down(VK_SHIFT) => self.command(NewFolder),
            VK_TAB if ctrl => {
                let len = self.tabs.borrow().len();
                let step = if down(VK_SHIFT) { len - 1 } else { 1 };
                self.switch((self.active.get() + step) % len);
            }
            VK_LEFT if alt => self.command(Back),
            VK_RIGHT if alt => self.command(Forward),
            VK_UP if alt => self.command(Up),
            VK_BROWSER_BACK => self.command(Back),
            VK_BROWSER_FORWARD => self.command(Forward),
            VK_F5 => self.command(Refresh),
            VK_A if edit && ctrl => select_all(msg.hwnd),
            VK_RETURN if edit => self.command(if msg.hwnd == self.bar.search {
                Search
            } else {
                Go
            }),
            VK_ESCAPE if edit => {
                self.sync();
                self.focus_view();
            }
            VK_TAB if edit => {
                if msg.hwnd == self.bar.address {
                    self.bar.edit_search();
                } else {
                    self.focus_view();
                }
            }
            _ => {
                if !edit && let Ok(view) = self.browser().view() {
                    return unsafe { view.TranslateAccelerator(msg) == S_OK };
                }
                return false;
            }
        }
        true
    }
    fn dispatch(&self, msg: &MSG) {
        if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) && self.key(msg) {
            return;
        }
        unsafe {
            let _ = TranslateMessage(msg);
            DispatchMessageW(msg);
        }
    }

    fn run(&self, start: Option<PathBuf>) -> Result<()> {
        unsafe {
            // The UI thread keeps self at this address until WM_DESTROY clears it.
            SetWindowLongPtrW(
                self.window,
                GWLP_USERDATA,
                std::ptr::from_ref(self) as isize,
            );
            let _ = SetTimer(Some(self.window), 1, 200, None);
            let _ = ShowWindow(self.window, SW_SHOWNORMAL);
            if let Some(path) = start {
                if let Err(e) = self.browser().open(&path) {
                    alert(
                        Some(self.window),
                        &format!("Could not open {}.\n{}", path.display(), e.message()),
                    );
                    self.browser().this_pc()?;
                }
            } else {
                self.browser().this_pc()?;
            }
            let mut msg = MSG::default();
            loop {
                match GetMessageW(&mut msg, None, 0, 0).0 {
                    -1 => return Err(Error::from_thread()),
                    0 => return Ok(()),
                    _ => self.dispatch(&msg),
                }
            }
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(Some(self.window)).as_bool() {
                SetWindowLongPtrW(self.window, GWLP_USERDATA, 0);
                self.tabs.get_mut().clear();
                let _ = DestroyWindow(self.window);
            }
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        // Preserve the native resize frame, but use the caption space for tabs.
        if msg == WM_NCCALCSIZE && wp.0 != 0 {
            let params = lp.0 as *mut NCCALCSIZE_PARAMS;
            let top = (*params).rgrc[0].top;
            DefWindowProcW(hwnd, msg, wp, lp);
            let dpi = GetDpiForWindow(hwnd);
            let inset = if IsZoomed(hwnd).as_bool() {
                GetSystemMetricsForDpi(SM_CYFRAME, dpi)
                    + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
            } else {
                0
            };
            (*params).rgrc[0].top = top + inset;
            return LRESULT(0);
        }
        if msg == WM_GETMINMAXINFO {
            (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: scale(hwnd, 740),
                y: scale(hwnd, 420),
            };
            return LRESULT(0);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const App;
        let Some(app) = ptr.as_ref() else {
            return DefWindowProcW(hwnd, msg, wp, lp);
        };
        let point = POINT {
            x: lp.0 as i16 as i32,
            y: (lp.0 >> 16) as i16 as i32,
        };
        match msg {
            WM_NCHITTEST => {
                let mut p = point;
                let _ = ScreenToClient(hwnd, &mut p);
                let mut r = RECT::default();
                let _ = GetClientRect(hwnd, &mut r);
                if p.y >= 0 && p.y < scale(hwnd, 40) && p.x >= 0 && p.x < r.right {
                    if p.y < scale(hwnd, 4) && !IsZoomed(hwnd).as_bool() {
                        return LRESULT(HTTOP as isize);
                    }
                    return LRESULT(if app.bar.action(p).is_some() {
                        HTCLIENT
                    } else {
                        HTCAPTION
                    } as isize);
                }
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_SIZE if wp.0 != SIZE_MINIMIZED as usize => {
                let _ = app.arrange();
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED => {
                app.bar.apply_theme();
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            WM_CTLCOLOREDIT if app.bar.is_control(HWND(lp.0 as _)) => {
                return app.bar.edit_colors(HDC(wp.0 as _));
            }
            WM_COMMAND if (wp.0 >> 16) as u32 == EN_SETFOCUS => app.bar.redraw(),
            WM_COMMAND
                if (wp.0 >> 16) as u32 == EN_KILLFOCUS && lp.0 == app.bar.search.0 as isize =>
            {
                if GetWindowTextLengthW(app.bar.search) == 0 {
                    let _ = ShowWindow(app.bar.search, SW_HIDE);
                }
                app.bar.redraw();
            }
            WM_DPICHANGED => {
                let rect = *(lp.0 as *const RECT);
                app.bar.update_font();
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                app.bar.apply_theme();
                let _ = app.arrange();
            }
            WM_KILLFOCUS => {
                app.bar.finish_keys();
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let titles = app
                    .tabs
                    .borrow()
                    .iter()
                    .map(|tab| tab.title().to_string())
                    .collect::<Vec<_>>();
                app.bar.paint(
                    &titles,
                    app.active.get(),
                    Path::new(&app.browser().address().to_os_string()),
                );
            }
            WM_LBUTTONDOWN => {
                app.bar.finish_keys();
                app.pressed.replace(app.bar.action(point));
            }
            WM_LBUTTONUP => {
                if let Some(action) = app.pressed.take()
                    && Some(&action) == app.bar.action(point).as_ref()
                {
                    app.command(action);
                }
            }
            WM_MBUTTONUP => {
                if let Some(Action::Tab(i)) = app.bar.action(point) {
                    app.close_tab(i);
                }
            }
            WM_XBUTTONUP => {
                app.command(if (wp.0 >> 16) as u16 == XBUTTON1 {
                    Action::Back
                } else {
                    Action::Forward
                });
                return LRESULT(1);
            }
            WM_MOUSEMOVE => {
                let mut tracking = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    ..Default::default()
                };
                let _ = TrackMouseEvent(&mut tracking);
                app.bar.hover(point);
            }
            WM_MOUSEWHEEL => {
                let mut p = point;
                let _ = ScreenToClient(hwnd, &mut p);
                if p.x < scale(hwnd, app.bar.side_width()) {
                    app.bar.scroll(-((wp.0 >> 16) as i16 as i32).signum());
                } else {
                    return DefWindowProcW(hwnd, msg, wp, lp);
                }
            }
            windows::Win32::UI::Controls::WM_MOUSELEAVE => app.bar.hover(POINT { x: -1, y: -1 }),
            WM_DEVICECHANGE => app.bar.refresh_drives(),
            WM_COMMAND
                if (wp.0 >> 16) as u32 == EN_KILLFOCUS && lp.0 == app.bar.address.0 as isize =>
            {
                app.bar.hide_address();
                let _ = SetWindowTextW(app.bar.address, &app.browser().address());
            }
            WM_TIMER if wp.0 == 2 => app.bar.animate(),
            WM_TIMER if wp.0 == 1 => {
                if !IsIconic(hwnd).as_bool() {
                    app.counts();
                }
            }
            NAVIGATED => {
                if app.browser().host.0 as usize == wp.0 {
                    if let Ok(folder) = app.browser().folder() {
                        let mut mode = FOLDERVIEWMODE::default();
                        let mut size = 0;
                        if folder.GetViewModeAndIconSize(&mut mode, &mut size).is_ok()
                            && mode == FVM_ICON
                            && size < 96
                        {
                            let _ = folder.SetViewModeAndIconSize(FVM_ICON, 96);
                        }
                    }
                    app.sync();
                } else {
                    app.bar.redraw();
                }
            }
            BROWSE_FAILED => {
                if app.browser().host.0 as usize == wp.0 {
                    app.sync();
                    alert(Some(hwnd), "Windows could not open this location.");
                }
            }
            WM_DESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let tabs = app.tabs.take();
                drop(tabs);
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}
fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if let Err(e) = OleInitialize(None) {
            alert(None, &e.message());
            return;
        }
        let start = std::env::args_os().nth(1).map(PathBuf::from);
        if let Err(e) = App::new().and_then(|app| app.run(start)) {
            alert(None, &e.message());
        }
        OleUninitialize();
    }
}
