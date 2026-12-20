use super::*;
use windows::Win32::Storage::{EnhancedStorage::*, FileSystem::FILE_ATTRIBUTE_DIRECTORY};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows_core::{PCSTR, PCWSTR, s};

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    System(u32),
    Back,
    Forward,
    Up,
    Refresh,
    ThisPc,
    Address,
    Search,
    Go,
    Known(windows_core::GUID),
    Path(PathBuf),
    Tab(usize),
    Close(usize),
    NewTab,
    NewFolder,
    Cut,
    Copy,
    Paste,
    Rename,
    Delete,
    Sort,
    View,
    More,
    Details,
    Icons,
    Inspector,
}

fn menu(window: HWND, labels: &[&str]) -> Result<usize> {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt)?;
        let menu = CreatePopupMenu()?;
        let choice = (|| {
            for (i, label) in labels.iter().enumerate() {
                AppendMenuW(menu, MF_STRING, i + 1, &HSTRING::from(*label))?;
            }
            Ok(TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                None,
                window,
                None,
            )
            .0 as usize)
        })();
        let _ = DestroyMenu(menu);
        choice
    }
}

impl App {
    fn verb(&self, which: _SVGIO, verb: PCSTR) -> Result<()> {
        unsafe {
            let context: IContextMenu = self.browser().view()?.GetItemObject(which)?;
            let popup = CreatePopupMenu()?;
            let result = context
                .QueryContextMenu(popup, 0, 1, 0x7fff, CMF_NORMAL)
                .ok()
                .and_then(|_| {
                    context.InvokeCommand(&CMINVOKECOMMANDINFO {
                        cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                        hwnd: self.window,
                        lpVerb: verb,
                        nShow: SW_SHOWNORMAL.0,
                        ..Default::default()
                    })
                });
            let _ = DestroyMenu(popup);
            result
        }
    }

    fn new_folder(&self) -> Result<()> {
        unsafe {
            let path = PathBuf::from(self.browser().address().to_os_string());
            if !path.is_absolute() {
                return Err(Error::new(
                    E_INVALIDARG,
                    "Choose a filesystem folder first.",
                ));
            }
            let folder: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            op.SetOwnerWindow(self.window)?;
            op.SetOperationFlags(FOF_RENAMEONCOLLISION | FOF_ALLOWUNDO)?;
            op.NewItem(
                &folder,
                FILE_ATTRIBUTE_DIRECTORY.0,
                w!("New folder"),
                PCWSTR::null(),
                None,
            )?;
            op.PerformOperations()
        }
    }

    pub fn execute(&self, action: Action) -> Result<()> {
        use Action::*;
        let browser = self.browser();
        unsafe {
            match action {
                System(cmd) => PostMessageW(
                    Some(self.window),
                    WM_SYSCOMMAND,
                    WPARAM(cmd as usize),
                    LPARAM(0),
                ),
                Back => browser.navigate(SBSP_NAVIGATEBACK),
                Forward => browser.navigate(SBSP_NAVIGATEFORWARD),
                Up => browser.navigate(SBSP_PARENT),
                Refresh => browser.view()?.Refresh(),
                ThisPc => browser.this_pc(),
                Known(id) => browser.known(&id),
                Path(path) => browser.open(&path),
                Address => {
                    self.bar.edit_address();
                    Ok(())
                }
                Go => self.go(),
                Search => {
                    let query = text(self.bar.search);
                    if query.is_empty() {
                        self.bar.edit_search();
                        Ok(())
                    } else {
                        browser.search(&query)
                    }
                }
                Tab(index) => {
                    self.switch(index);
                    Ok(())
                }
                Close(index) => {
                    self.close_tab(index);
                    Ok(())
                }
                Inspector => {
                    self.bar.toggle_panel();
                    self.arrange()?;
                    self.counts();
                    Ok(())
                }
                NewTab => self.new_tab(),
                NewFolder => self.new_folder(),
                Cut => self.verb(SVGIO_SELECTION, s!("cut")),
                Copy => self.verb(SVGIO_SELECTION, s!("copy")),
                Paste => self.verb(SVGIO_BACKGROUND, s!("paste")),
                Delete => {
                    let count = browser.folder()?.ItemCount(SVGIO_SELECTION)?;
                    if count > 0
                        && MessageBoxW(
                            Some(self.window),
                            &HSTRING::from(format!(
                                "Delete {count} selected item(s)? Windows may permanently delete items on some drives."
                            )),
                            w!("Rust Explorer"),
                            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                        ) == IDYES
                    {
                        self.verb(SVGIO_SELECTION, s!("delete"))?;
                    }
                    Ok(())
                }
                Rename => {
                    let folder = browser.folder()?;
                    let index = folder.GetSelectionMarkedItem()?;
                    if index >= 0 {
                        self.focus_view();
                        folder.SelectItem(
                            index,
                            (SVSI_EDIT.0 | SVSI_FOCUSED.0 | SVSI_ENSUREVISIBLE.0) as u32,
                        )?;
                    }
                    Ok(())
                }
                Sort => {
                    let folder = browser.folder()?;
                    let mut sort = [SORTCOLUMN {
                        propkey: PKEY_ItemNameDisplay,
                        direction: SORT_ASCENDING,
                    }];
                    let _ = folder.GetSortColumns(&mut sort);
                    match menu(
                        self.window,
                        &[
                            "Name",
                            "Date modified",
                            "Type",
                            "Size",
                            "Ascending",
                            "Descending",
                        ],
                    )? {
                        1 => sort[0].propkey = PKEY_ItemNameDisplay,
                        2 => sort[0].propkey = PKEY_DateModified,
                        3 => sort[0].propkey = PKEY_ItemTypeText,
                        4 => sort[0].propkey = PKEY_Size,
                        5 => sort[0].direction = SORT_ASCENDING,
                        6 => sort[0].direction = SORT_DESCENDING,
                        _ => return Ok(()),
                    }
                    folder.SetSortColumns(&sort)
                }
                View | Details | Icons => {
                    let mode = match action {
                        Details => 4,
                        Icons => 1,
                        _ => menu(
                            self.window,
                            &[
                                "Large icons",
                                "Small icons",
                                "List",
                                "Details",
                                "Tiles",
                                "Content",
                            ],
                        )?,
                    };
                    let (kind, size) = match mode {
                        1 => (FVM_ICON, 96),
                        2 => (FVM_SMALLICON, 16),
                        3 => (FVM_LIST, 16),
                        4 => (FVM_DETAILS, 16),
                        5 => (FVM_TILE, 48),
                        6 => (FVM_CONTENT, 32),
                        _ => return Ok(()),
                    };
                    browser.folder()?.SetViewModeAndIconSize(kind, size)
                }
                More => match menu(
                    self.window,
                    &[
                        "Select all",
                        "Clear selection",
                        "Properties",
                        "New tab    Ctrl+T",
                        "Close tab    Ctrl+W",
                    ],
                )? {
                    1 => browser.folder()?.SelectItem(-1, SVSI_SELECT.0 as u32),
                    2 => browser
                        .folder()?
                        .SelectItem(-1, SVSI_DESELECTOTHERS.0 as u32),
                    3 => self.verb(
                        if browser.folder()?.ItemCount(SVGIO_SELECTION)? > 0 {
                            SVGIO_SELECTION
                        } else {
                            SVGIO_BACKGROUND
                        },
                        s!("properties"),
                    ),
                    4 => self.new_tab(),
                    5 => {
                        self.close_tab(self.active.get());
                        Ok(())
                    }
                    _ => Ok(()),
                },
            }
        }
    }
}
