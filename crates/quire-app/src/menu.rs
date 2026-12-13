//! The main menu: Quire, File, Edit, View, Window. Items target the first responder chain.

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

fn item(mtm: MainThreadMarker, title: &str, action: Option<Sel>, key: &str) -> Retained<NSMenuItem> {
    // SAFETY: the actions are standard responder-chain selectors or ones AppDelegate implements.
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    }
}

fn submenu(mtm: MainThreadMarker, bar: &NSMenu, title: &str, items: &[Retained<NSMenuItem>]) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
    for i in items {
        menu.addItem(i);
    }
    let holder = item(mtm, title, None, "");
    holder.setSubmenu(Some(&menu));
    bar.addItem(&holder);
    menu
}

pub fn install_main_menu(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    let bar = NSMenu::new(mtm);

    submenu(
        mtm,
        &bar,
        "Quire",
        &[
            item(mtm, "Hide Quire", Some(sel!(hide:)), "h"),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "Quit Quire", Some(sel!(terminate:)), "q"),
        ],
    );
    submenu(
        mtm,
        &bar,
        "File",
        &[item(mtm, "Open…", Some(sel!(openDocument:)), "o"), item(mtm, "Close", Some(sel!(performClose:)), "w")],
    );
    submenu(mtm, &bar, "Edit", &[item(mtm, "Copy", Some(sel!(copy:)), "c")]);
    let full = item(mtm, "Enter Full Screen", Some(sel!(toggleFullScreen:)), "f");
    full.setKeyEquivalentModifierMask(NSEventModifierFlags::Control | NSEventModifierFlags::Command);
    let fit_width = item(mtm, "Fit Width", Some(sel!(fitWidth:)), "1");
    let fit_page = item(mtm, "Fit Page", Some(sel!(fitPage:)), "2");
    submenu(
        mtm,
        &bar,
        "View",
        &[
            item(mtm, "Zoom In", Some(sel!(zoomIn:)), "="),
            item(mtm, "Zoom Out", Some(sel!(zoomOut:)), "-"),
            item(mtm, "Actual Size", Some(sel!(zoomActualSize:)), "0"),
            NSMenuItem::separatorItem(mtm),
            fit_width,
            fit_page,
            NSMenuItem::separatorItem(mtm),
            full,
        ],
    );
    let window = submenu(
        mtm,
        &bar,
        "Window",
        &[item(mtm, "Minimize", Some(sel!(performMiniaturize:)), "m"), item(mtm, "Zoom", Some(sel!(performZoom:)), "")],
    );

    app.setMainMenu(Some(&bar));
    app.setWindowsMenu(Some(&window));
}
