use super::*;
use std::sync::mpsc::{self, Receiver, Sender};
use windows::Win32::{
    Storage::EnhancedStorage::*,
    System::Com::{CoTaskMemFree, StructuredStorage::PropVariantClear},
    UI::Shell::PropertiesSystem::{PDFF_DEFAULT, PSFormatForDisplay},
};
use windows_core::Interface;

// Shell image providers can block on disk or codec work. Resolve a fresh item
// on a worker apartment, never sending UI-thread COM interfaces across threads.
pub struct Picture(HBITMAP);
// The bitmap is unselected, has a single owner and is only drawn on the UI thread.
unsafe impl Send for Picture {}
impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}
impl Picture {
    pub fn draw(&self, dc: HDC, bounds: RECT) {
        unsafe {
            let mut info = BITMAP::default();
            if GetObjectW(
                self.0.into(),
                size_of::<BITMAP>() as i32,
                Some((&raw mut info).cast()),
            ) == 0
            {
                return;
            }
            let (w, h) = (info.bmWidth, info.bmHeight.abs());
            if w <= 0 || h <= 0 {
                return;
            }
            let (bw, bh) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
            let factor = (bw as f64 / w as f64).min(bh as f64 / h as f64).min(1.0);
            let (dw, dh) = (
                (w as f64 * factor).round() as i32,
                (h as f64 * factor).round() as i32,
            );
            let src = CreateCompatibleDC(Some(dc));
            let old = SelectObject(src, self.0.into());
            let _ = AlphaBlend(
                dc,
                bounds.left + (bw - dw) / 2,
                bounds.top + (bh - dh) / 2,
                dw,
                dh,
                src,
                0,
                0,
                w,
                h,
                BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: if info.bmBitsPixel == 32 {
                        AC_SRC_ALPHA as u8
                    } else {
                        0
                    },
                },
            );
            SelectObject(src, old);
            let _ = DeleteDC(src);
        }
    }
}

pub struct Preview {
    pub name: String,
    pub kind: String,
    pub fields: Vec<(&'static str, String)>,
    pub picture: Option<Picture>,
}
fn property(item: &IShellItem2, key: &PROPERTYKEY) -> String {
    unsafe {
        let Ok(mut value) = item.GetProperty(key) else {
            return String::new();
        };
        let mut buf = [0u16; 256];
        let ok = PSFormatForDisplay(key, &value, PDFF_DEFAULT, &mut buf);
        let _ = PropVariantClear(&mut value);
        if ok.is_err() {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..buf.iter().position(|v| *v == 0).unwrap_or(buf.len())])
    }
}
fn name(item: &IShellItem, kind: SIGDN) -> Result<HSTRING> {
    unsafe {
        let raw = item.GetDisplayName(kind)?;
        let value = HSTRING::from_wide(raw.as_wide());
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(value)
    }
}
fn load(path: &HSTRING) -> Result<Preview> {
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(path, None)?;
        let picture = item
            .cast::<IShellItemImageFactory>()
            .and_then(|factory| factory.GetImage(SIZE { cx: 448, cy: 448 }, SIIGBF_RESIZETOFIT))
            .ok()
            .map(Picture);
        let mut fields = Vec::new();
        for (label, key) in [
            ("Size", PKEY_Size),
            ("Dimensions", PKEY_Image_Dimensions),
            ("Modified", PKEY_DateModified),
            ("Created", PKEY_DateCreated),
        ] {
            let value = property(&item, &key);
            if !value.is_empty() {
                fields.push((label, value));
            }
        }
        Ok(Preview {
            name: name(&item, SIGDN_NORMALDISPLAY)?.to_string(),
            kind: property(&item, &PKEY_ItemTypeText),
            fields,
            picture,
        })
    }
}

pub struct Details {
    requests: Sender<(u64, HSTRING)>,
    results: Receiver<(u64, Option<Preview>)>,
    generation: Cell<u64>,
    path: RefCell<Option<HSTRING>>,
    pub preview: RefCell<Option<Preview>>,
}
impl Details {
    pub fn new() -> Result<Self> {
        let (requests, rx) = mpsc::channel::<(u64, HSTRING)>();
        let (tx, results) = mpsc::channel();
        std::thread::Builder::new()
            .name("Shell preview".into())
            .spawn(move || unsafe {
                if OleInitialize(None).is_err() {
                    return;
                }
                while let Ok(request) = rx.recv() {
                    let (generation, path) = rx.try_iter().last().unwrap_or(request);
                    if tx.send((generation, load(&path).ok())).is_err() {
                        break;
                    }
                }
                OleUninitialize();
            })?;
        Ok(Self {
            requests,
            results,
            generation: Cell::default(),
            path: RefCell::default(),
            preview: RefCell::default(),
        })
    }
    pub fn clear(&self) {
        self.path.take();
        self.generation.set(self.generation.get().wrapping_add(1));
        self.preview.take();
    }
    pub fn update(&self, folder: &IFolderView2, count: i32) -> bool {
        let selected = if count <= 1 {
            unsafe {
                folder
                    .GetSelection(count == 0)
                    .and_then(|s| s.GetItemAt(0))
                    .and_then(|item| name(&item, SIGDN_DESKTOPABSOLUTEPARSING))
                    .ok()
            }
        } else {
            None
        };
        let mut changed = false;
        if *self.path.borrow() != selected {
            self.clear();
            if let Some(path) = selected {
                let _ = self.requests.send((self.generation.get(), path.clone()));
                self.path.replace(Some(path));
            }
            changed = true;
        }
        for (generation, preview) in self.results.try_iter() {
            if self.generation.get() == generation {
                self.preview.replace(preview);
                changed = true;
            }
        }
        changed
    }
}
