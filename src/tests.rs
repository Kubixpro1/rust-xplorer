use super::*;
use std::{
    fs,
    time::{Duration, Instant},
};
use windows_core::Interface;

fn wait_for(app: &App, what: &str, ready: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(12);
    while !ready() {
        assert!(
            Instant::now() < deadline,
            "Timed out waiting for {what}, address = {}",
            text(app.bar.address)
        );
        let mut msg = MSG::default();
        unsafe {
            if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                assert_ne!(msg.message, BROWSE_FAILED, "Navigation failed for {what}");
                app.dispatch(&msg);
            } else {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

fn at(app: &App, path: &Path) {
    wait_for(app, &path.display().to_string(), || {
        Path::new(&text(app.bar.address).to_os_string()) == path
    });
}

fn exercise(root: &Path, nested: &Path) -> Result<()> {
    let app = App::new()?;
    unsafe {
        SetWindowLongPtrW(app.window, GWLP_USERDATA, std::ptr::from_ref(&app) as isize);
        app.browser().this_pc()?;
        wait_for(&app, "This PC", || !text(app.bar.address).is_empty());
        app.browser().open(root)?;
        at(&app, root);
        SetWindowTextW(app.bar.address, w!("Łódź test"))?;
        app.go()?;
        at(&app, nested);
        app.command(Action::Back);
        at(&app, root);
        app.command(Action::Forward);
        at(&app, nested);
        app.command(Action::Up);
        at(&app, root);
        app.command(Action::Refresh);
        assert!(app.browser().open(&root.join("other.txt")).is_err());
        assert!(app.browser().open(&root.join("missing")).is_err());
        app.browser().search(&HSTRING::from("needle"))?;
        wait_for(&app, "search view", || {
            text(app.bar.address).to_string().contains("needle")
        });
        wait_for(&app, "one matching file", || {
            let Ok(view) = app.browser().view().and_then(|v| v.cast::<IFolderView2>()) else {
                return false;
            };
            if view.ItemCount(SVGIO_ALLVIEW) != Ok(1) {
                return false;
            }
            let Ok(item) = view.GetItem::<IShellItem>(0) else {
                return false;
            };
            let Ok(name) = item.GetDisplayName(SIGDN_FILESYSPATH) else {
                return false;
            };
            let path = PathBuf::from(HSTRING::from_wide(name.as_wide()).to_os_string());
            windows::Win32::System::Com::CoTaskMemFree(Some(name.0.cast()));
            path == nested.join("find-needle.txt")
        });
        if !app.bar.panel_open() {
            app.execute(Action::Inspector)?;
        }
        app.browser()
            .folder()?
            .SelectItem(0, (SVSI_SELECT.0 | SVSI_FOCUSED.0) as u32)?;
        wait_for(&app, "selected file in details pane", || {
            app.counts();
            app.bar
                .details
                .preview
                .borrow()
                .as_ref()
                .is_some_and(|p| p.name.contains("needle"))
        });
        app.execute(Action::Inspector)?;
        assert!(!app.bar.panel_open() && app.bar.details.preview.borrow().is_none());
        app.command(Action::Back);
        at(&app, root);
        app.new_tab()?;
        app.browser().open(nested)?;
        at(&app, nested);
        app.execute(Action::NewFolder)?;
        wait_for(&app, "new folder", || nested.join("New folder").is_dir());
        app.execute(Action::NewFolder)?;
        wait_for(&app, "folder collision", || {
            fs::read_dir(nested).is_ok_and(|v| v.count() == 3)
        });
        assert!(nested.join("find-needle.txt").is_file());
        app.execute(Action::Icons)?;
        app.execute(Action::Details)?;
        app.switch(0);
        at(&app, root);
        app.switch(1);
        at(&app, nested);
        app.close_tab(1);
        assert_eq!(app.tabs.borrow().len(), 1);
        at(&app, root);
        DestroyWindow(app.window)?;
    }
    Ok(())
}

#[test]
fn shell_navigation_and_search() -> Result<()> {
    let root = std::env::current_dir()?
        .join("target")
        .join(format!("rust-explorer-test-{}", std::process::id()));
    let nested = root.join("Łódź test");
    fs::create_dir(&root)?;
    fs::create_dir(&nested)?;
    fs::write(root.join("other.txt"), "")?;
    fs::write(nested.join("find-needle.txt"), "")?;
    unsafe {
        OleInitialize(None)?;
    }
    let result = exercise(&root, &nested);
    unsafe {
        OleUninitialize();
    }
    fs::remove_dir_all(&root)?;
    result
}

// Invoke explicitly in a desktop session so window creation and shell enumeration are measured.
#[test]
#[ignore]
fn navigation_timings() -> Result<()> {
    let root = std::env::current_dir()?
        .join("target")
        .join(format!("switch-{}", std::process::id()));
    fs::create_dir(&root)?;
    let folders = [root.join("A"), root.join("B")];
    for folder in &folders {
        fs::create_dir(folder)?;
        for i in 0..250 {
            fs::write(folder.join(format!("document-{i}.txt")), "")?;
        }
    }
    unsafe {
        OleInitialize(None)?;
    }
    let result = measure(&folders);
    unsafe {
        OleUninitialize();
    }
    fs::remove_dir_all(&root)?;
    result
}

fn measure(folders: &[PathBuf; 2]) -> Result<()> {
    let app = App::new()?;
    unsafe {
        SetWindowLongPtrW(app.window, GWLP_USERDATA, std::ptr::from_ref(&app) as isize);
        let _ = ShowWindow(app.window, SW_SHOWNOACTIVATE);
    }
    let loaded = |folder: &Path| -> Result<()> {
        let start = Instant::now();
        loop {
            unsafe {
                let mut msg = MSG::default();
                if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    assert_ne!(msg.message, BROWSE_FAILED);
                    app.dispatch(&msg);
                    assert!(start.elapsed() < Duration::from_secs(10));
                    continue;
                }
                if Path::new(&text(app.bar.address).to_os_string()) == folder
                    && let Ok(view) = app.browser().view().and_then(|v| v.cast::<IFolderView2>())
                    && view.ItemCount(SVGIO_ALLVIEW) == Ok(250)
                {
                    return Ok(());
                }
            }
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::yield_now();
        }
    };
    let mut samples = Vec::new();
    for i in 0..23 {
        let folder = &folders[i % 2];
        let start = Instant::now();
        app.browser().open(folder)?;
        loaded(folder)?;
        if i >= 2 {
            samples.push(start.elapsed().as_micros());
        }
    }
    samples.sort();
    println!("open us {samples:?} median {}", samples[10]);

    app.new_tab()?;
    app.browser().open(&folders[1])?;
    loaded(&folders[1])?;
    samples.clear();
    for i in 0..23 {
        let index = i % 2;
        let start = Instant::now();
        app.switch(index);
        loaded(&folders[index])?;
        if i >= 2 {
            samples.push(start.elapsed().as_micros());
        }
    }
    samples.sort();
    println!("tab switch us {samples:?} median {}", samples[10]);
    unsafe {
        DestroyWindow(app.window)?;
    }
    Ok(())
}
