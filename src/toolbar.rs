use super::*;
use crate::{
    details::{Details, Preview},
    theme::Theme,
};
mod assets;
use assets::Assets;
use std::cell::{Cell, RefCell};
use std::time::Instant;
use windows::Win32::{
    Storage::FileSystem::GetLogicalDrives,
    UI::Controls::{EM_SETCUEBANNER, EM_SETSEL, WC_EDITW},
};
use windows_core::PCWSTR;

fn dpi(hwnd: HWND) -> i32 {
    unsafe { GetDpiForWindow(hwnd).max(1) as i32 }
}
pub fn scale(hwnd: HWND, n: i32) -> i32 {
    (n * dpi(hwnd) + 48) / 96
}

pub fn text(hwnd: HWND) -> HSTRING {
    unsafe {
        let mut buf = vec![0; GetWindowTextLengthW(hwnd) as usize + 1];
        let count = GetWindowTextW(hwnd, &mut buf) as usize;
        HSTRING::from_wide(&buf[..count])
    }
}
pub fn select_all(hwnd: HWND) {
    unsafe {
        let _ = SetFocus(Some(hwnd));
        SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
    }
}

struct Fonts {
    emphasis: HFONT,
    caption: HFONT,
    mini: HFONT,
    normal: HFONT,
    icon: HFONT,
    small: HFONT,
}
impl Fonts {
    fn new(window: HWND) -> Self {
        let font = |size, weight, name: PCWSTR| unsafe {
            CreateFontW(
                -scale(window, size),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                name,
            )
        };
        Self {
            normal: font(14, 400, w!("Segoe UI Variable Text")),
            emphasis: font(15, 600, w!("Segoe UI Variable Text")),
            caption: font(12, 600, w!("Segoe UI Variable Small")),
            small: font(12, 400, w!("Segoe UI Variable Small")),
            mini: font(11, 400, w!("Segoe Fluent Icons")),
            icon: font(16, 400, w!("Segoe Fluent Icons")),
        }
    }
}
impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            for font in [
                self.normal,
                self.emphasis,
                self.caption,
                self.mini,
                self.icon,
                self.small,
            ] {
                let _ = DeleteObject(font.into());
            }
        }
    }
}

pub struct Toolbar {
    theme: Cell<Theme>,
    mica: Cell<bool>,
    assets: Assets,
    fade: Cell<Option<Instant>>,
    panel: Cell<bool>,
    pub details: Details,
    pub view: Cell<FOLDERVIEWMODE>,
    pub address: HWND,
    pub search: HWND,
    window: HWND,
    fonts: RefCell<Fonts>,
    hits: RefCell<Vec<(RECT, Action)>>,
    hover: Cell<Option<usize>>,
    key: Cell<Option<usize>>,
    pub counts: Cell<(i32, i32)>,
    scroll: Cell<i32>,
    max_scroll: Cell<i32>,
    drives: Cell<u32>,
}
impl Toolbar {
    pub fn new(window: HWND) -> Result<Self> {
        let edit = |id: usize, cue: PCWSTR| unsafe {
            let handle = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                WC_EDITW,
                w!(""),
                WS_CHILD | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                0,
                0,
                Some(window),
                Some(HMENU(id as _)),
                None,
                None,
            )?;
            SendMessageW(handle, EM_SETCUEBANNER, None, Some(LPARAM(cue.0 as isize)));
            Ok::<_, Error>(handle)
        };
        let bar = Self {
            assets: Assets::new(),
            theme: Cell::new(Theme::system()),
            mica: Cell::default(),
            fade: Cell::default(),
            panel: Cell::new({
                let mut r = RECT::default();
                unsafe {
                    let _ = GetClientRect(window, &mut r);
                }
                r.right >= scale(window, 1000)
            }),
            details: Details::new()?,
            view: Cell::default(),
            window,
            address: edit(106, w!("Folder path"))?,
            search: edit(108, w!(""))?,
            fonts: RefCell::new(Fonts::new(window)),
            hits: RefCell::default(),
            hover: Cell::default(),
            key: Cell::default(),
            counts: Cell::default(),
            scroll: Cell::default(),
            max_scroll: Cell::default(),
            drives: Cell::new(unsafe { GetLogicalDrives() }),
        };
        bar.set_fonts();
        bar.apply_theme();
        Ok(bar)
    }
    pub fn apply_theme(&self) {
        let t = Theme::system();
        self.theme.set(t);
        self.mica.set(t.apply(self.window));
        t.edit(self.address);
        t.edit(self.search);
        self.redraw();
    }
    pub fn edit_colors(&self, dc: HDC) -> LRESULT {
        let t = self.theme.get();
        unsafe {
            SetBkColor(dc, color(t.field));
            SetTextColor(dc, color(t.ink));
            SetDCBrushColor(dc, color(t.field));
            LRESULT(GetStockObject(DC_BRUSH).0 as isize)
        }
    }
    pub fn panel_open(&self) -> bool {
        self.panel.get()
    }
    pub fn toggle_panel(&self) {
        self.panel.set(!self.panel.get());
        if !self.panel.get() {
            self.details.clear();
        }
    }
    fn set_fonts(&self) {
        let font = self.fonts.borrow().normal;
        for hwnd in [self.address, self.search] {
            unsafe {
                SendMessageW(
                    hwnd,
                    WM_SETFONT,
                    Some(WPARAM(font.0 as usize)),
                    Some(LPARAM(1)),
                );
            }
        }
    }
    pub fn update_font(&self) {
        let old = self.fonts.replace(Fonts::new(self.window));
        self.set_fonts();
        drop(old);
    }
    pub fn refresh_drives(&self) {
        self.drives.set(unsafe { GetLogicalDrives() });
        self.redraw();
    }
    pub fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.window), None, false);
        }
    }
    pub fn edit_search(&self) {
        unsafe {
            let _ = ShowWindow(self.search, SW_SHOW);
        }
        select_all(self.search);
    }
    pub fn edit_address(&self) {
        unsafe {
            let _ = ShowWindow(self.address, SW_SHOW);
        }
        select_all(self.address);
    }
    pub fn hide_address(&self) {
        unsafe {
            let _ = ShowWindow(self.address, SW_HIDE);
        }
        self.redraw();
    }
    pub fn is_control(&self, hwnd: HWND) -> bool {
        hwnd == self.address || hwnd == self.search
    }
    pub fn scroll(&self, dir: i32) {
        self.scroll
            .set((self.scroll.get() + dir * 72).clamp(0, self.max_scroll.get()));
        self.redraw();
    }
    fn hit(&self, p: POINT) -> Option<usize> {
        self.hits
            .borrow()
            .iter()
            .rposition(|(r, _)| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom)
    }
    pub fn action(&self, p: POINT) -> Option<Action> {
        self.hit(p).map(|i| self.hits.borrow()[i].1.clone())
    }
    pub fn begin_keys(&self) {
        unsafe {
            let _ = SetFocus(Some(self.window));
        }
        self.key.set(Some(0));
        self.redraw();
    }
    pub fn move_key(&self, delta: i32) {
        let n = self.hits.borrow().len() as i32;
        if n > 0 {
            self.key.set(Some(
                (self.key.get().unwrap_or_default() as i32 + delta).rem_euclid(n) as usize,
            ));
            self.redraw();
        }
    }
    pub fn key_mode(&self) -> bool {
        self.key.get().is_some()
    }
    pub fn finish_keys(&self) -> Option<Action> {
        let index = self.key.take()?;
        self.redraw();
        self.hits.borrow().get(index).map(|(_, a)| a.clone())
    }
    pub fn hover(&self, p: POINT) {
        let next = self.hit(p);
        if self.hover.replace(next) != next {
            let mut animate = windows_core::BOOL(0);
            unsafe {
                let _ = SystemParametersInfoW(
                    SPI_GETCLIENTAREAANIMATION,
                    0,
                    Some((&raw mut animate).cast()),
                    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                );
                if next.is_some() && animate.as_bool() {
                    self.fade.set(Some(Instant::now()));
                    SetTimer(Some(self.window), 2, 16, None);
                } else {
                    self.fade.set(None);
                }
            }
            self.redraw();
        }
    }
    pub fn animate(&self) {
        if self
            .fade
            .get()
            .is_none_or(|t| t.elapsed().as_millis() >= 90)
        {
            self.fade.set(None);
            unsafe {
                let _ = KillTimer(Some(self.window), 2);
            }
        }
        self.redraw();
    }
    fn size(&self) -> (i32, i32) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.window, &mut r);
        }
        let dpi = dpi(self.window);
        (
            (r.right * 96 + dpi / 2) / dpi,
            (r.bottom * 96 + dpi / 2) / dpi,
        )
    }
    pub fn side_width(&self) -> i32 {
        (self.size().0 / 6).clamp(162, 214)
    }
    fn pane_width(&self, w: i32) -> i32 {
        if self.panel.get() {
            (w * 22 / 100).clamp(202, 304)
        } else {
            0
        }
    }
    pub fn layout(&self) -> Result<RECT> {
        let (w, h) = self.size();
        let px = |n| scale(self.window, n);
        let search = (w / 4).clamp(170, 340);
        unsafe {
            MoveWindow(
                self.address,
                px(206),
                px(55),
                px((w - search - 241).max(0)),
                px(19),
                true,
            )?;
            MoveWindow(
                self.search,
                px(w - search + 5),
                px(55),
                px(search - 56),
                px(19),
                true,
            )?;
        }
        let left = self.side_width() + 12;
        Ok(RECT {
            left: px(left),
            top: px(142),
            right: px((w - self.pane_width(w) - 12).max(left)),
            bottom: px((h - 37).max(142)),
        })
    }

    pub fn paint(&self, tabs: &[String], active: usize, path: &Path) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let target = BeginPaint(self.window, &mut ps);
            let mut rect = RECT::default();
            let _ = GetClientRect(self.window, &mut rect);
            let dc = CreateCompatibleDC(Some(target));
            let mut bits = std::ptr::null_mut();
            let header = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: rect.right,
                biHeight: -rect.bottom,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            };
            let info = BITMAPINFO {
                bmiHeader: header,
                ..Default::default()
            };
            let Ok(bitmap) =
                CreateDIBSection(Some(target), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(dc);
                let _ = EndPaint(self.window, &ps);
                return;
            };
            let original = SelectObject(dc, bitmap.into());
            SelectObject(dc, GetStockObject(DC_PEN));
            SelectObject(dc, GetStockObject(DC_BRUSH));
            SetBkMode(dc, TRANSPARENT);
            let (w, h) = self.size();
            let side = self.side_width();
            let pane = self.pane_width(w);
            let theme = self.theme.get();
            let mut canvas = Canvas {
                dc,
                dpi: dpi(self.window),
                t: theme,
                assets: &self.assets,
                fade: self
                    .fade
                    .get()
                    .map_or(1.0, |t| (t.elapsed().as_millis() as f32 / 90.).min(1.)),
                fonts: &self.fonts.borrow(),
                hits: Vec::new(),
                hover: self.key.get().or(self.hover.get()),
            };
            canvas.fill(0, 0, w + 1, h + 1, theme.surface, 0);
            canvas.tabs(w, tabs, active, path, IsZoomed(self.window).as_bool());
            canvas.navigation(
                w,
                path,
                IsWindowVisible(self.address).as_bool(),
                GetFocus() == self.search,
                IsWindowVisible(self.search).as_bool(),
            );
            canvas.commands(w, side, self.counts.get().1, self.panel_open());
            let max = canvas.sidebar(side, h, path, self.drives.get(), self.scroll.get());
            self.max_scroll.set(max);
            self.scroll.set(self.scroll.get().min(max));
            if pane > 0 {
                canvas.inspector(
                    [w - pane, 132, pane, h - 161],
                    &self.details.preview.borrow(),
                    self.counts.get(),
                    tabs.get(active).map(String::as_str).unwrap_or_default(),
                );
            }
            canvas.status(w, h, self.counts.get(), self.view.get());
            if let Some(index) = self.key.get()
                && let Some((rect, _)) = canvas.hits.get(index)
            {
                let _ = DrawFocusRect(dc, rect);
            }
            self.hits.replace(canvas.hits);
            // DWM composites only the extended title area. Keep text and controls
            // fully opaque, tinting the Mica backdrop through the frame color.
            if self.mica.get() && !bits.is_null() {
                let _ = GdiFlush();
                let rows = rect.bottom.min(scale(self.window, 88)).max(0);
                let pixels = std::slice::from_raw_parts_mut(
                    bits.cast::<u32>(),
                    rect.right as usize * rows as usize,
                );
                let a = if theme.dark { 145u32 } else { 190 };
                let tint = (a << 24)
                    | ((((theme.frame & 0xff00ff) * a) >> 8) & 0xff00ff)
                    | ((((theme.frame & 0xff00) * a) >> 8) & 0xff00);
                // The system can draw its caption buttons behind our client
                // area. Mask that region even on a fractional DPI boundary.
                let caption_start = (rect.right - scale(self.window, 140)).max(0) as usize;
                for line in pixels.chunks_exact_mut(rect.right.max(1) as usize) {
                    for (x, pixel) in line.iter_mut().enumerate() {
                        *pixel = if x < caption_start && *pixel & 0xffffff == theme.frame {
                            tint
                        } else {
                            *pixel | 0xff000000
                        };
                    }
                }
            }
            let r = ps.rcPaint;
            let _ = BitBlt(
                target,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                Some(dc),
                r.left,
                r.top,
                SRCCOPY,
            );
            SelectObject(dc, original);
            let _ = DeleteDC(dc);
            let _ = DeleteObject(bitmap.into());
            let _ = EndPaint(self.window, &ps);
        }
    }
}

fn color(rgb: u32) -> COLORREF {
    COLORREF(rgb.swap_bytes() >> 8)
}

struct Canvas<'a> {
    t: Theme,
    assets: &'a Assets,
    fade: f32,
    dc: HDC,
    dpi: i32,
    fonts: &'a Fonts,
    hits: Vec<(RECT, Action)>,
    hover: Option<usize>,
}

impl Canvas<'_> {
    fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        let px = |n: i32| (n * self.dpi + 48) / 96;
        RECT {
            left: px(x),
            top: px(y),
            right: px(x + w),
            bottom: px(y + h),
        }
    }
    fn fill(&self, x: i32, y: i32, w: i32, h: i32, rgb: u32, radius: i32) {
        let r = self.rect(x, y, w, h);
        unsafe {
            SetDCBrushColor(self.dc, color(rgb));
            if radius > 0 {
                SetDCPenColor(self.dc, color(rgb));
                let diameter = radius * 2 * self.dpi / 96;
                let _ = RoundRect(
                    self.dc, r.left, r.top, r.right, r.bottom, diameter, diameter,
                );
            } else {
                FillRect(self.dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
            }
        }
    }
    fn label(&self, bounds: [i32; 4], text: &str, font: HFONT, rgb: u32, center: bool) {
        let [x, y, w, h] = bounds;
        // DrawTextW still inspects the pointer when the slice is empty.
        if text.is_empty() || w <= 0 || h <= 0 {
            return;
        }
        let mut r = self.rect(x, y, w, h);
        let mut chars: Vec<_> = text.encode_utf16().collect();
        unsafe {
            SelectObject(self.dc, font.into());
            SetTextColor(self.dc, color(rgb));
            DrawTextW(
                self.dc,
                &mut chars,
                &mut r,
                DT_SINGLELINE
                    | DT_VCENTER
                    | DT_NOPREFIX
                    | DT_END_ELLIPSIS
                    | if center { DT_CENTER } else { DT_LEFT },
            );
        }
    }
    fn glyph(&self, x: i32, y: i32, icon: &str, rgb: u32) {
        self.label([x, y, 24, 24], icon, self.fonts.icon, rgb, true);
    }

    fn hit(&mut self, bounds: [i32; 4], action: Action) {
        let [x, y, w, h] = bounds;
        if self.hover == Some(self.hits.len()) {
            let base = if y < 40 {
                self.t.frame
            } else if y < 88 {
                self.t.tab
            } else {
                self.t.surface
            };
            let channel = |shift: u32| {
                let a = ((base >> shift) & 255) as f32;
                let b = ((self.t.hover >> shift) & 255) as f32;
                ((a + (b - a) * self.fade).round() as u32) << shift
            };
            self.fill(x, y, w, h, channel(0) | channel(8) | channel(16), 5);
        }
        self.hits.push((self.rect(x, y, w, h), action));
    }

    fn tabs(&mut self, w: i32, titles: &[String], active: usize, path: &Path, maximized: bool) {
        let t = self.t;
        self.fill(0, 0, w + 1, 40, t.frame, 0);
        let n = titles.len().min(((w - 250) / 108).max(1) as usize);
        let width = ((w - 250) / n.max(1) as i32).min(218);
        let mut x = 10;
        for (i, title) in titles
            .iter()
            .enumerate()
            .skip((active + 1).saturating_sub(n))
            .take(n)
        {
            self.hit([x, 6, width - 2, 34], Action::Tab(i));
            let icon = if i == active {
                self.fill(x, 6, width - 2, 42, t.tab, 7);
                self.assets.icon(path)
            } else {
                &self.assets.folder
            };
            icon.draw(self.dc, self.rect(x + 13, 14, 18, 18));
            self.label(
                [x + 40, 6, width - 80, 34],
                if title.is_empty() { "New tab" } else { title },
                self.fonts.normal,
                t.ink,
                false,
            );
            self.hit([x + width - 34, 11, 24, 24], Action::Close(i));
            self.label(
                [x + width - 34, 11, 24, 24],
                "\u{e8bb}",
                self.fonts.mini,
                t.secondary,
                true,
            );
            x += width;
        }
        self.hit([x + 6, 9, 30, 28], Action::NewTab);
        self.glyph(x + 9, 11, "\u{e710}", t.ink);
        for (i, (cmd, icon)) in [
            (SC_MINIMIZE, "\u{e921}"),
            if maximized {
                (SC_RESTORE, "\u{e923}")
            } else {
                (SC_MAXIMIZE, "\u{e922}")
            },
            (SC_CLOSE, "\u{e8bb}"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = w - 138 + 46 * i as i32;
            let danger = cmd == SC_CLOSE && self.hover == Some(self.hits.len());
            self.hit([x, 0, 46, 34], Action::System(cmd));
            if danger {
                self.fill(x, 0, 46, 34, 0xc42b1c, 0);
            }
            self.label(
                [x, 0, 46, 34],
                icon,
                self.fonts.mini,
                if danger { 0xffffff } else { t.ink },
                true,
            );
        }
    }

    fn navigation(&mut self, w: i32, path: &Path, editing: bool, searching: bool, has_edit: bool) {
        let t = self.t;
        self.fill(0, 40, w + 1, 48, t.tab, 0);
        for (i, (icon, action)) in [
            ("\u{e72b}", Action::Back),
            ("\u{e72a}", Action::Forward),
            ("\u{e74a}", Action::Up),
            ("\u{e72c}", Action::Refresh),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 12 + 38 * i as i32;
            self.hit([x, 48, 32, 32], action);
            self.glyph(x + 4, 52, icon, t.ink);
        }
        let split = w - (w / 4).clamp(170, 340);
        for (x, width, focused) in [
            (170, split - 184, editing),
            (split - 8, w - split - 5, searching),
        ] {
            self.fill(x, 48, width, 33, t.line, 6);
            self.fill(x + 1, 49, width - 2, 31, t.field, 5);
            if focused {
                self.fill(x + 2, 79, width - 4, 2, t.accent, 1);
            }
        }
        self.hits
            .push((self.rect(171, 49, split - 186, 31), Action::Address));
        self.assets
            .icon(path)
            .draw(self.dc, self.rect(181, 55, 18, 18));
        if !editing {
            let mut crumbs = Vec::new();
            let mut available = split - 226;
            for part in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
                let name = part
                    .file_name()
                    .unwrap_or(part.as_os_str())
                    .to_string_lossy();
                let mut size = SIZE::default();
                unsafe {
                    SelectObject(self.dc, self.fonts.normal.into());
                    let _ = GetTextExtentPoint32W(
                        self.dc,
                        &name.encode_utf16().collect::<Vec<_>>(),
                        &mut size,
                    );
                }
                let width = (size.cx * 96 + self.dpi - 1) / self.dpi + 15;
                if width + 16 > available && !crumbs.is_empty() {
                    break;
                }
                crumbs.push((part, name, width.min(available - 16)));
                available -= width + 16;
            }
            let mut x = 206;
            for (i, (part, name, width)) in crumbs.into_iter().rev().enumerate() {
                if i > 0 {
                    self.label(
                        [x, 49, 16, 30],
                        "\u{e76c}",
                        self.fonts.mini,
                        t.subdued,
                        true,
                    );
                    x += 16;
                }
                self.hit(
                    [x, 51, width, 27],
                    if path == part {
                        Action::Address
                    } else {
                        Action::Path(part.to_owned())
                    },
                );
                self.label(
                    [x + 6, 51, width - 11, 27],
                    &name,
                    self.fonts.normal,
                    if path == part { t.ink } else { t.secondary },
                    false,
                );
                x += width;
            }
        }
        if !has_edit {
            let folder = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy();
            self.label(
                [split + 5, 49, w - split - 55, 30],
                &format!("Search {folder}"),
                self.fonts.normal,
                t.secondary,
                false,
            );
            self.hits
                .push((self.rect(split - 8, 48, w - split - 5, 33), Action::Search));
        } else {
            self.hit([w - 46, 50, 29, 28], Action::Search);
        }
        self.glyph(w - 44, 52, "\u{e721}", t.secondary);
        self.fill(0, 87, w, 1, t.line, 0);
    }

    fn commands(&mut self, w: i32, side: i32, selected: i32, open: bool) {
        let t = self.t;
        let x = side + 15;
        let compact = w - side < 675;
        let new_width = if compact { 34 } else { 109 };
        self.hit([x, 96, new_width, 28], Action::NewFolder);
        self.fill(x, 96, new_width, 28, t.primary, 5);
        self.glyph(x + 5, 98, "\u{e8f4}", t.on_primary);
        if !compact {
            self.label(
                [x + 33, 96, 75, 28],
                "New folder",
                self.fonts.normal,
                t.on_primary,
                false,
            );
        }
        let base = x + new_width + 20;
        self.fill(base - 10, 101, 1, 18, t.line, 0);
        for (i, (symbol, action)) in [
            ("\u{e8c6}", Action::Cut),
            ("\u{e8c8}", Action::Copy),
            ("\u{e77f}", Action::Paste),
            ("\u{e8ac}", Action::Rename),
            ("\u{e74d}", Action::Delete),
        ]
        .into_iter()
        .enumerate()
        {
            let x = base + i as i32 * 36;
            let enabled = selected > 0 || action == Action::Paste;
            if enabled {
                self.hit([x, 95, 32, 30], action);
            }
            self.glyph(x + 4, 98, symbol, if enabled { t.ink } else { t.subdued });
        }
        self.fill(base + 184, 101, 1, 18, t.line, 0);
        let mut x = base + 195;
        for (icon, label, action) in [
            ("\u{e8cb}", "Sort", Action::Sort),
            ("\u{e8a9}", "View", Action::View),
        ] {
            self.hit([x, 95, 83, 30], action);
            self.glyph(x + 1, 98, icon, t.ink);
            self.label([x + 30, 95, 37, 30], label, self.fonts.normal, t.ink, false);
            self.label(
                [x + 63, 95, 16, 30],
                "\u{e70d}",
                self.fonts.mini,
                t.secondary,
                true,
            );
            x += 86;
        }
        self.hit([x + 5, 95, 32, 30], Action::More);
        self.glyph(x + 9, 98, "\u{e712}", t.ink);
        let width = if compact { 34 } else { 88 };
        let ix = w - 14 - width;
        self.hit([ix, 96, width, 28], Action::Inspector);
        if open {
            self.fill(ix, 96, width, 28, t.selected, 5);
        }
        self.glyph(ix + 5, 98, "\u{e8a1}", if open { t.accent } else { t.ink });
        if !compact {
            self.label(
                [ix + 35, 96, width - 37, 28],
                "Details",
                self.fonts.normal,
                t.ink,
                false,
            );
        }
        self.fill(side, 131, w - side, 1, t.line, 0);
    }

    fn sidebar(&mut self, side: i32, h: i32, path: &Path, drives: u32, scroll: i32) -> i32 {
        let t = self.t;
        let bottom = h - 29;
        let max = (88 + 88 + 32 * (10 + drives.count_ones() as i32) - bottom).max(0);
        let mut y = 88 - scroll.min(max);
        self.fill(0, 88, side, bottom - 88, t.tab, 0);
        self.fill(side, 88, 1, bottom - 88, t.line, 0);
        let assets = self.assets;
        for (i, p) in assets.places.iter().enumerate() {
            if i == 0 || i == 7 {
                if i == 7 {
                    if y + 8 >= 88 && y + 8 < bottom {
                        self.fill(16, y + 8, side - 32, 1, t.line, 0);
                    }
                    y += 10;
                }
                if y >= 88 && y + 34 < bottom {
                    self.label(
                        [22, y + 3, side - 30, 31],
                        if i == 0 { "Quick access" } else { "Locations" },
                        self.fonts.caption,
                        t.secondary,
                        false,
                    );
                }
                y += 34;
            }
            if y >= 88 && y + 32 <= bottom {
                let selected = path == p.path && !p.path.as_os_str().is_empty();
                self.hit([10, y, side - 20, 31], p.action.clone());
                if selected {
                    self.fill(10, y, side - 20, 31, t.selected, 5);
                    self.fill(10, y + 7, 3, 17, t.accent, 2);
                }
                p.icon.draw(self.dc, self.rect(23, y + 6, 19, 19));
                self.label(
                    [53, y, side - 68, 31],
                    p.label,
                    self.fonts.normal,
                    t.ink,
                    false,
                );
            }
            y += 32;
            if p.action != Action::ThisPc {
                continue;
            }
            for i in 0..26 {
                if drives & (1 << i) == 0 {
                    continue;
                }
                let letter = char::from(b'A' + i);
                let root = PathBuf::from(format!("{letter}:\\"));
                if y >= 88 && y + 32 <= bottom {
                    let selected =
                        path.starts_with(&root) && !assets.places.iter().any(|p| path == p.path);
                    self.hit([10, y, side - 20, 31], Action::Path(root));
                    if selected {
                        self.fill(10, y, side - 20, 31, t.selected, 5);
                        self.fill(10, y + 7, 3, 17, t.accent, 2);
                    }
                    assets.drive.draw(self.dc, self.rect(36, y + 6, 19, 19));
                    self.label(
                        [66, y, side - 80, 31],
                        &format!("Drive ({letter}:)"),
                        self.fonts.normal,
                        t.ink,
                        false,
                    );
                }
                y += 32;
            }
        }
        max
    }

    fn inspector(
        &mut self,
        bounds: [i32; 4],
        preview: &Option<Preview>,
        (items, selected): (i32, i32),
        title: &str,
    ) {
        let [x, y, w, h] = bounds;
        let t = self.t;
        self.fill(x, y, w, h, t.pane, 0);
        self.fill(x, y, 1, h, t.line, 0);
        let center = x + w / 2;
        let ph = (h * 34 / 100).clamp(56, 222);
        let top = y + if h < 390 { 12 } else { 26 };
        let preview = preview.as_ref().filter(|_| selected <= 1);
        if let Some(picture) = preview.and_then(|p| p.picture.as_ref()) {
            picture.draw(self.dc, self.rect(x + 18, top, w - 36, ph));
        } else {
            let size = ph.min(58);
            self.assets.folder.draw(
                self.dc,
                self.rect(center - size / 2, top + (ph - size) / 2, size, size),
            );
        }
        let count = if selected > 0 {
            format!("{selected} selected")
        } else {
            format!("{items} item{}", if items == 1 { "" } else { "s" })
        };
        let name = preview.map_or(
            if selected > 1 {
                "Multiple items"
            } else if selected == 1 {
                "1 selected"
            } else {
                title
            },
            |p| &p.name,
        );
        let kind = if selected == 0 {
            count.as_str()
        } else {
            preview.map_or("", |p| p.kind.as_str())
        };
        let cy = top + ph + 12;
        self.label(
            [x + 12, cy, w - 24, 23],
            name,
            self.fonts.emphasis,
            t.ink,
            true,
        );
        self.label(
            [x + 12, cy + 24, w - 24, 19],
            kind,
            self.fonts.small,
            t.secondary,
            true,
        );
        if selected > 0 {
            for (i, (symbol, action)) in [
                ("\u{e8ac}", Action::Rename),
                ("\u{e8c8}", Action::Copy),
                ("\u{e74d}", Action::Delete),
                ("\u{e712}", Action::More),
            ]
            .into_iter()
            .enumerate()
            {
                if selected > 1 && i == 0 {
                    continue;
                }
                let left = center - 74 + 38 * i as i32;
                self.fill(left, cy + 56, 34, 29, t.field, 5);
                self.hit([left, cy + 56, 34, 29], action);
                self.glyph(left + 5, cy + 59, symbol, t.ink);
            }
        }
        let Some(p) = preview else {
            return;
        };
        let info = cy + if selected > 0 { 109 } else { 69 };
        if p.fields.is_empty() || info + 65 > y + h {
            return;
        }
        self.fill(x + 18, info - 6, w - 36, 1, t.line, 0);
        self.label(
            [x + 18, info + 2, w - 36, 26],
            "Information",
            self.fonts.caption,
            t.ink,
            false,
        );
        for (i, (key, value)) in p.fields.iter().enumerate() {
            let row = info + 35 + 27 * i as i32;
            if row + 24 > y + h {
                break;
            }
            self.label(
                [x + 18, row, 75, 22],
                key,
                self.fonts.small,
                t.secondary,
                false,
            );
            let mut r = self.rect(x + 88, row, w - 106, 22);
            unsafe {
                SelectObject(self.dc, self.fonts.small.into());
                SetTextColor(self.dc, color(t.ink));
                DrawTextW(
                    self.dc,
                    &mut value.encode_utf16().collect::<Vec<_>>(),
                    &mut r,
                    DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
            }
        }
    }

    fn status(&mut self, w: i32, h: i32, (items, selected): (i32, i32), mode: FOLDERVIEWMODE) {
        let t = self.t;
        self.fill(0, h - 29, w + 1, 30, t.tab, 0);
        self.fill(0, h - 29, w, 1, t.line, 0);
        let mut status = format!("{items} item{}", if items == 1 { "" } else { "s" });
        if selected > 0 {
            status.push_str(&format!("     |     {selected} selected"));
        }
        if let Some(index) = self.hover
            && let Some((_, action)) = self.hits.get(index)
        {
            let hint = match action {
                Action::Inspector => "Details pane  (Alt+Shift+P)",
                Action::NewFolder => "New folder  (Ctrl+Shift+N)",
                Action::Details => "Details view",
                Action::Icons => "Large icons",
                Action::NewTab => "New tab  (Ctrl+T)",
                Action::Close(_) => "Close tab",
                Action::Back => "Back  (Alt+Left)",
                Action::Forward => "Forward  (Alt+Right)",
                Action::Up => "Up  (Alt+Up)",
                Action::Refresh => "Refresh  (F5)",
                Action::Cut => "Cut  (Ctrl+X)",
                Action::Copy => "Copy  (Ctrl+C)",
                Action::Paste => "Paste  (Ctrl+V)",
                Action::Rename => "Rename  (F2)",
                Action::Delete => "Delete",
                Action::More => "More options",
                Action::Address => "Edit address  (Ctrl+L)",
                Action::Search => "Search  (Ctrl+F)",
                _ => "",
            };
            if !hint.is_empty() {
                status.push_str("     |     ");
                status.push_str(hint);
            }
        }

        self.label(
            [18, h - 28, w - 110, 28],
            &status,
            self.fonts.small,
            t.secondary,
            false,
        );
        for (i, (icon, action, active)) in [
            ("\u{e8fd}", Action::Details, mode == FVM_DETAILS),
            ("\u{e8a9}", Action::Icons, mode == FVM_ICON),
        ]
        .into_iter()
        .enumerate()
        {
            let x = w - 75 + 32 * i as i32;
            self.hit([x, h - 26, 28, 24], action);
            if active {
                self.fill(x, h - 26, 28, 24, t.selected, 4);
            }
            self.glyph(
                x + 2,
                h - 26,
                icon,
                if active { t.accent } else { t.secondary },
            );
        }
    }
}
