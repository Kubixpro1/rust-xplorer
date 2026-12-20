use std::{cell::RefCell, path::Path, ptr::null, rc::Rc};
use windows::Win32::{
    Foundation::*,
    Storage::EnhancedStorage::PKEY_FileName,
    System::{
        Com::*,
        Search::{Common::COP_VALUE_CONTAINS, *},
    },
    UI::{
        Shell::{Common::ITEMIDLIST, *},
        WindowsAndMessaging::*,
    },
};
use windows_core::{Error, GUID, HSTRING, PCWSTR, Ref, Result, implement, w};

pub const BROWSE_FAILED: u32 = WM_APP + 1;
pub const NAVIGATED: u32 = WM_APP + 2;

#[derive(Clone)]
struct Location {
    item: IShellItem,
    address: HSTRING,
    title: HSTRING,
}
type Current = Rc<RefCell<Option<Location>>>;

#[implement(IExplorerBrowserEvents)]
struct Events {
    window: HWND,
    host: HWND,
    current: Current,
}

impl IExplorerBrowserEvents_Impl for Events_Impl {
    fn OnNavigationPending(&self, _: *const ITEMIDLIST) -> Result<()> {
        Ok(())
    }
    fn OnViewCreated(&self, _: Ref<IShellView>) -> Result<()> {
        Ok(())
    }
    fn OnNavigationComplete(&self, pidl: *const ITEMIDLIST) -> Result<()> {
        // The PIDL is borrowed for this callback. Keep an owned item for search.
        unsafe {
            let item: IShellItem = SHCreateItemFromIDList(pidl)?;
            let title = display_name(&item, SIGDN_NORMALDISPLAY)?;
            let address = display_name(&item, SIGDN_FILESYSPATH).unwrap_or_else(|_| title.clone());
            self.current.replace(Some(Location {
                item,
                address,
                title,
            }));
            SendMessageW(
                self.window,
                NAVIGATED,
                Some(WPARAM(self.host.0 as usize)),
                None,
            );
        }
        Ok(())
    }
    fn OnNavigationFailed(&self, _: *const ITEMIDLIST) -> Result<()> {
        unsafe {
            PostMessageW(
                Some(self.window),
                BROWSE_FAILED,
                WPARAM(self.host.0 as usize),
                LPARAM(0),
            )
        }
    }
}

fn display_name(item: &IShellItem, kind: SIGDN) -> Result<HSTRING> {
    unsafe {
        let text = item.GetDisplayName(kind)?;
        let value = HSTRING::from_wide(text.as_wide());
        CoTaskMemFree(Some(text.0.cast()));
        Ok(value)
    }
}

// One live shell view per tab. Windows continues to handle changes, selection,
// drag and drop, history and context menus while the tab is open.
pub struct Browser {
    pub host: HWND,
    control: IExplorerBrowser,
    cookie: u32,
    current: Current,
}

impl Browser {
    pub fn new(window: HWND, rect: RECT) -> Result<Self> {
        unsafe {
            let control: IExplorerBrowser =
                CoCreateInstance(&ExplorerBrowser, None, CLSCTX_INPROC_SERVER)?;
            let host = CreateWindowExW(
                WS_EX_CONTROLPARENT,
                w!("Static"),
                w!(""),
                WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                Some(window),
                None,
                None,
                None,
            )?;
            let settings = FOLDERSETTINGS {
                ViewMode: FVM_ICON.0 as u32,
                fFlags: (FWF_AUTOARRANGE | FWF_NOCLIENTEDGE | FWF_NOHEADERINALLVIEWS).0 as u32,
            };
            let current = Current::default();
            let events: IExplorerBrowserEvents = Events {
                window,
                host,
                current: current.clone(),
            }
            .into();
            let area = RECT {
                right: rect.right - rect.left,
                bottom: rect.bottom - rect.top,
                ..Default::default()
            };
            let cookie = match control
                .SetOptions(EBO_NOBORDER)
                .and_then(|_| control.Initialize(host, &area, Some(&settings)))
                .and_then(|_| control.Advise(&events))
            {
                Ok(cookie) => cookie,
                Err(e) => {
                    let _ = control.Destroy();
                    let _ = DestroyWindow(host);
                    return Err(e);
                }
            };
            Ok(Self {
                host,
                control,
                cookie,
                current,
            })
        }
    }

    pub fn show(&self, visible: bool) {
        unsafe {
            let _ = ShowWindow(self.host, if visible { SW_SHOWNA } else { SW_HIDE });
        }
    }
    pub fn resize(&self, rect: RECT) {
        unsafe {
            let width = (rect.right - rect.left).max(0);
            let height = (rect.bottom - rect.top).max(0);
            let _ = MoveWindow(self.host, rect.left, rect.top, width, height, true);
            let _ = self.control.SetRect(
                None,
                RECT {
                    right: width,
                    bottom: height,
                    ..Default::default()
                },
            );
        }
    }
    pub fn view(&self) -> Result<IShellView> {
        unsafe { self.control.GetCurrentView() }
    }
    pub fn folder(&self) -> Result<IFolderView2> {
        unsafe { self.control.GetCurrentView() }
    }
    pub fn title(&self) -> HSTRING {
        self.current
            .borrow()
            .as_ref()
            .map(|loc| loc.title.clone())
            .unwrap_or_default()
    }
    pub fn address(&self) -> HSTRING {
        self.current
            .borrow()
            .as_ref()
            .map(|loc| loc.address.clone())
            .unwrap_or_default()
    }

    pub fn known(&self, id: &GUID) -> Result<()> {
        unsafe {
            let item: IShellItem = SHGetKnownFolderItem(id, KF_FLAG_DEFAULT, None)?;
            self.control.BrowseToObject(&item, SBSP_ABSOLUTE)
        }
    }
    pub fn this_pc(&self) -> Result<()> {
        self.known(&FOLDERID_ComputerFolder)
    }
    pub fn open(&self, path: &Path) -> Result<()> {
        let path = std::path::absolute(path)?;
        if !path.metadata()?.is_dir() {
            return Err(Error::new(E_INVALIDARG, "Choose a folder."));
        }
        unsafe {
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
            self.control.BrowseToObject(&item, SBSP_ABSOLUTE)
        }
    }
    pub fn navigate(&self, direction: u32) -> Result<()> {
        unsafe { self.control.BrowseToIDList(null(), direction) }
    }
    pub fn search(&self, query: &HSTRING) -> Result<()> {
        let location = self
            .current
            .borrow()
            .clone()
            .ok_or_else(|| Error::new(E_FAIL, "Wait for the folder to load."))?;
        unsafe {
            let scope: IShellItemArray = SHCreateShellItemArrayFromShellItem(&location.item)?;
            let conditions: IConditionFactory2 =
                CoCreateInstance(&ConditionFactory, None, CLSCTX_INPROC_SERVER)?;
            let filter: ICondition = conditions.CreateStringLeaf(
                &PKEY_FileName,
                COP_VALUE_CONTAINS,
                query,
                PCWSTR::null(),
                CONDITION_CREATION_DEFAULT,
            )?;
            let results: ISearchFolderItemFactory =
                CoCreateInstance(&SearchFolderItemFactory, None, CLSCTX_INPROC_SERVER)?;
            results.SetScope(&scope)?;
            results.SetCondition(&filter)?;
            results.SetDisplayName(&HSTRING::from(format!(
                "Results for “{query}” in {}",
                location.address
            )))?;
            let item: IShellItem = results.GetShellItem()?;
            self.control.BrowseToObject(&item, SBSP_ABSOLUTE)
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        unsafe {
            let _ = self.control.Unadvise(self.cookie);
            let _ = self.control.Destroy();
            if IsWindow(Some(self.host)).as_bool() {
                let _ = DestroyWindow(self.host);
            }
        }
    }
}
