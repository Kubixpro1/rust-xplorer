# Rust Xplorer

A tabbed file manager for Windows 11 in a **399.5 KiB executable**. Written in Rust, with native Windows thumbnails, context menus and drag and drop.

**[Download the Windows x64 preview](https://github.com/Kubixpro1/rust-xplorer/releases/download/v0.1.0-preview.1/rust-explorer.exe)** · [Release notes and checksum](https://github.com/Kubixpro1/rust-xplorer/releases/tag/v0.1.0-preview.1) · [Build from source](#build-from-source)

![Rust Xplorer with three tabs open, a photo gallery and the selected image's preview, dimensions and file size](docs/gallery.png)

## Try it in a minute

Download `rust-explorer.exe` and open it. No installer or administrator access is required. Windows Explorer stays in place. The preview is **unsigned** and Windows may show a SmartScreen warning. [Check the SHA-256 digest](#verify-the-download) or build it locally.

1. Press **Ctrl+L**, paste a folder path and press Enter.
2. Select a photo. **Alt+Shift+P** toggles the preview, dimensions and file properties.
3. Open another folder with **Ctrl+T**, then **Ctrl+Tab** back. The first tab keeps its history and selection.

You can also open a folder from PowerShell.

```powershell
.\rust-explorer.exe "$HOME\Downloads"
```

If Windows reports a missing `VCRUNTIME140.dll`, install Microsoft's [Visual C++ x64 Redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe).

## How it stays small

Rust draws the tabs, address bar, toolbar and details pane. Each tab hosts a Windows [IExplorerBrowser](https://learn.microsoft.com/windows/win32/api/shobjidl_core/nn-shobjidl_core-iexplorerbrowser) control. Windows supplies the file view, search provider, shortcuts and shell extensions. There is no bundled web runtime.

Keeping a live view per tab trades memory for quick returns to folders. In one local run with two 250-file folders, switching tabs took **13 ms** at the median. Reopening the folder in the same app took **142 ms**. [See the method, raw timings and limitations](docs/timings.md).

## Shortcuts

| Action | Keys |
| --- | --- |
| New tab or close tab | Ctrl+T or Ctrl+W |
| Next or previous tab | Ctrl+Tab or Ctrl+Shift+Tab |
| Edit location | Ctrl+L or Alt+D |
| Search filenames in the current location | Ctrl+F, type a name, Enter |
| Back, forward or up | Alt+Left, Alt+Right or Alt+Up |
| Toggle details pane | Alt+Shift+P |
| Create a folder | Ctrl+Shift+N |
| Refresh | F5 |
| Navigate the toolbar and sidebar | F6, arrow keys, Enter |
| Cancel editing or keyboard navigation | Esc |

## Preview limitations

- Tested on Windows 11 x64. Shell language, thumbnails, search and file associations follow your Windows setup. Some providers can take time to respond.
- The interface follows the Windows app theme. Mica depends on Windows settings. The hosted dark view uses optional UxTheme exports and may fall back to light mode.
- File operations affect real files. Try the preview on a disposable folder first. The toolbar asks before deleting. Windows handles deletion from shortcuts and context menus.

## Verify the download

Run this in the download directory and compare the result with [SHA256SUMS.txt](https://github.com/Kubixpro1/rust-xplorer/releases/download/v0.1.0-preview.1/SHA256SUMS.txt).

```powershell
Get-FileHash .\rust-explorer.exe -Algorithm SHA256
```

The digest identifies the published file. It does not authenticate the publisher.

## Build from source

Use [stable Rust](https://rustup.rs/) for x64 Windows MSVC, Visual Studio Build Tools with **Desktop development with C++**, and a Windows SDK. From the repository root, run

```powershell
cargo build --release --locked
cargo test --release --locked
.\target\release\rust-explorer.exe
```

The integration test needs a Windows desktop session. It uses disposable files under `target` to check navigation, Unicode paths, recursive search, previews, folder creation and tab state.

## Help test the preview

Does a folder lose its selection when you switch tabs? Does the layout clip at your display scaling? [Report a reproducible issue](https://github.com/Kubixpro1/rust-xplorer/issues/new?template=bug.yml) with your Windows build, scaling and steps. Remove private paths from screenshots.

[MIT license](LICENSE) · Independent project, unaffiliated with Microsoft.
