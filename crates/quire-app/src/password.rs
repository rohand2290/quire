//! The password dialog for a locked PDF.

use std::path::Path;

use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSSecureTextField};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use quire_pdf::{PdfDoc, PdfError};

/// Before a file is opened at the user's request: if it is locked, ask for its password.
/// False when the user cancels. Other problems with the file are left for the open to report.
pub fn unlock_if_locked(mtm: MainThreadMarker, path: &Path) -> Result<bool, String> {
    if !matches!(PdfDoc::open(path), Err(PdfError::Locked)) {
        return Ok(true);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    crate::unlock::ask_until_unlocked(|wrong| ask(mtm, &name, wrong), |p| PdfDoc::unlock(path, p))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// One modal prompt: what was typed, or None on Cancel.
fn ask(mtm: MainThreadMarker, name: &str, wrong: bool) -> Option<String> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(&format!("\u{201c}{name}\u{201d} is password protected")));
    let hint = if wrong { "That password is not correct. Try again." } else { "Enter the password to open it." };
    alert.setInformativeText(&NSString::from_str(hint));
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(240.0, 24.0));
    let field = NSSecureTextField::initWithFrame(NSSecureTextField::alloc(mtm), frame);
    alert.setAccessoryView(Some(&field));
    alert.addButtonWithTitle(&NSString::from_str("Unlock"));
    alert.addButtonWithTitle(&NSString::from_str("Cancel"));
    // Lay out first, so the field can take the keyboard when the alert appears.
    alert.layout();
    alert.window().setInitialFirstResponder(Some(&field));
    // At launch the app may not be in front yet.
    NSApplication::sharedApplication(mtm).activate();
    (alert.runModal() == NSAlertFirstButtonReturn).then(|| field.stringValue().to_string())
}
