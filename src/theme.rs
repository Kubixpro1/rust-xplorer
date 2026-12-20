use super::*;
use windows::Win32::{
    Graphics::Dwm::*,
    System::LibraryLoader::GetProcAddress,
    UI::Controls::{MARGINS, SetWindowTheme},
};
use windows_core::PCSTR;

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub frame: u32,
    pub surface: u32,
    pub tab: u32,
    pub field: u32,
    pub pane: u32,
    pub ink: u32,
    pub secondary: u32,
    pub subdued: u32,
    pub line: u32,
    pub hover: u32,
    pub accent: u32,
    pub selected: u32,
    pub primary: u32,
    pub on_primary: u32,
}

impl Theme {
    pub fn system() -> Self {
        // Prefer the shell's own decision, which also respects contrast themes.
        let dark = unsafe {
            ux_export(132).is_some_and(|p| {
                let should_use_dark: unsafe extern "system" fn() -> bool = std::mem::transmute(p);
                should_use_dark()
            })
        };
        if dark {
            Self {
                dark,
                frame: 0x191c22,
                surface: 0x191919,
                tab: 0x24272b,
                field: 0x303338,
                pane: 0x232528,
                ink: 0xf4f5f6,
                secondary: 0xb8bec6,
                subdued: 0x878d94,
                line: 0x36393e,
                hover: 0x373a3f,
                accent: 0x64dec2,
                selected: 0x20463f,
                primary: 0x176653,
                on_primary: 0xf2fff9,
            }
        } else {
            Self {
                dark,
                frame: 0xe9eff3,
                surface: 0xffffff,
                tab: 0xf6f8fa,
                field: 0xffffff,
                pane: 0xf4f6f8,
                ink: 0x18202a,
                secondary: 0x525e6b,
                subdued: 0x818994,
                line: 0xdce1e6,
                hover: 0xe3e9ee,
                accent: 0x006e5b,
                selected: 0xd2eee6,
                primary: 0x00735e,
                on_primary: 0xffffff,
            }
        }
    }

    pub fn apply(&self, window: HWND) -> bool {
        unsafe {
            let dark = i32::from(self.dark);
            let _ = DwmSetWindowAttribute(
                window,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast(),
                4,
            );
            let backdrop = DWMSBT_TABBEDWINDOW;
            DwmSetWindowAttribute(
                window,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&raw const backdrop).cast(),
                4,
            )
            .is_ok()
                && DwmExtendFrameIntoClientArea(
                    window,
                    &MARGINS {
                        cyTopHeight: scale(window, 88),
                        ..Default::default()
                    },
                )
                .is_ok()
        }
    }

    pub fn edit(&self, hwnd: HWND) {
        unsafe {
            let _ = SetWindowTheme(hwnd, w!(""), w!(""));
            let _ = InvalidateRect(Some(hwnd), None, true);
        }
    }
}

// UxTheme's dark Explorer opt-in has no public Win32 binding. Only use the
// optional exports of the system library already linked for SetWindowTheme.
// Older Windows installations without the opt-in keep the light theme.
unsafe fn ux_export(ordinal: usize) -> FARPROC {
    unsafe {
        GetProcAddress(
            GetModuleHandleW(w!("uxtheme.dll")).ok()?,
            PCSTR(ordinal as _),
        )
    }
}
pub fn follow_windows() {
    unsafe {
        if let Some(proc) = ux_export(135) {
            let preferred: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(proc);
            preferred(1);
        }
    }
}
