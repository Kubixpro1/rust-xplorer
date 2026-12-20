use super::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows_core::{GUID, PCWSTR};

pub struct Icon(HICON);
impl Icon {
    pub fn stock(id: SHSTOCKICONID) -> Self {
        unsafe {
            let mut info = SHSTOCKICONINFO {
                cbSize: size_of::<SHSTOCKICONINFO>() as u32,
                ..Default::default()
            };
            let _ = SHGetStockIconInfo(id, SHGSI_ICON | SHGSI_LARGEICON, &mut info);
            Self(info.hIcon)
        }
    }
    pub fn draw(&self, dc: HDC, r: RECT) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DrawIconEx(
                    dc,
                    r.left,
                    r.top,
                    self.0,
                    r.right - r.left,
                    r.bottom - r.top,
                    0,
                    None,
                    DI_NORMAL,
                );
            }
        }
    }
}
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}

pub struct Place {
    pub label: &'static str,
    pub action: Action,
    pub icon: Icon,
    pub path: PathBuf,
}

impl Place {
    fn new(label: &'static str, id: GUID) -> Self {
        let mut path = PathBuf::new();
        let mut icon = SHFILEINFOW::default();
        unsafe {
            if let Ok(pidl) = SHGetKnownFolderIDList(&id, KF_FLAG_DONT_VERIFY.0 as u32, None) {
                if let Ok(text) = SHGetNameFromIDList(pidl, SIGDN_FILESYSPATH)
                    .or_else(|_| SHGetNameFromIDList(pidl, SIGDN_NORMALDISPLAY))
                {
                    path = PathBuf::from(HSTRING::from_wide(text.as_wide()).to_os_string());
                    CoTaskMemFree(Some(text.0.cast()));
                }
                SHGetFileInfoW(
                    PCWSTR(pidl.cast()),
                    Default::default(),
                    Some(&mut icon),
                    size_of::<SHFILEINFOW>() as u32,
                    SHGFI_PIDL | SHGFI_ICON | SHGFI_LARGEICON,
                );
                CoTaskMemFree(Some(pidl.cast()));
            }
        }
        let action = if id == FOLDERID_ComputerFolder {
            Action::ThisPc
        } else {
            Action::Known(id)
        };
        Self {
            label,
            action,
            path,
            icon: if icon.hIcon.is_invalid() {
                Icon::stock(SIID_FOLDER)
            } else {
                Icon(icon.hIcon)
            },
        }
    }
}
pub struct Assets {
    pub places: Vec<Place>,
    pub folder: Icon,
    pub drive: Icon,
}
impl Assets {
    pub fn new() -> Self {
        let places = [
            ("Home", FOLDERID_Profile),
            ("Desktop", FOLDERID_Desktop),
            ("Downloads", FOLDERID_Downloads),
            ("Documents", FOLDERID_Documents),
            ("Pictures", FOLDERID_Pictures),
            ("Music", FOLDERID_Music),
            ("Videos", FOLDERID_Videos),
            ("This PC", FOLDERID_ComputerFolder),
            ("Network", FOLDERID_NetworkFolder),
            ("Recycle Bin", FOLDERID_RecycleBinFolder),
        ]
        .into_iter()
        .map(|(label, id)| Place::new(label, id))
        .collect();
        Self {
            places,
            folder: Icon::stock(SIID_FOLDER),
            drive: Icon::stock(SIID_DRIVEFIXED),
        }
    }
    pub fn icon(&self, path: &Path) -> &Icon {
        self.places
            .iter()
            .find(|p| p.path == path)
            .map(|p| &p.icon)
            .unwrap_or(&self.folder)
    }
}
