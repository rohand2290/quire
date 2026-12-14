//! Quire: the AppKit shell. Kept thin; covered by the manual acceptance checks.

mod args;
#[cfg(target_os = "macos")]
mod bench;
#[cfg(target_os = "macos")]
mod canvas;
#[cfg(target_os = "macos")]
mod chrome;
#[cfg(target_os = "macos")]
mod config;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(target_os = "macos")]
mod password;
#[cfg(target_os = "macos")]
mod shell;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod stats;
#[cfg(target_os = "macos")]
mod store;
#[cfg(target_os = "macos")]
mod text;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod unlock;
#[cfg(target_os = "macos")]
mod watch;
#[cfg(target_os = "macos")]
mod window;

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Quire runs on macOS only.");
    std::process::exit(1);
}

/// Process start, for the "first page on screen" log line.
#[cfg(target_os = "macos")]
static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

#[cfg(target_os = "macos")]
fn since_start_ms() -> f64 {
    STARTED.get().map(|t| t.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0)
}

#[cfg(target_os = "macos")]
fn main() {
    STARTED.get_or_init(std::time::Instant::now);
    env_logger::init();
    app::run();
}

#[cfg(target_os = "macos")]
mod app {
    use std::cell::RefCell;
    use std::path::PathBuf;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, ProtocolObject};
    use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_app_kit::{
        NSAlert, NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSModalResponseOK, NSOpenPanel,
        NSWindow, NSWindowDelegate,
    };
    use objc2_foundation::{NSArray, NSNotification, NSObject, NSObjectProtocol, NSString, NSURL};

    use crate::canvas::CanvasView;

    #[derive(Default)]
    pub struct DelegateIvars {
        /// Open document windows and their canvases; dropped when a window closes.
        windows: RefCell<Vec<(Retained<NSWindow>, Retained<CanvasView>)>>,
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements; AppDelegate has no Drop impl.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = DelegateIvars]
        pub struct AppDelegate;

        unsafe impl NSObjectProtocol for AppDelegate {}

        unsafe impl NSApplicationDelegate for AppDelegate {
            #[unsafe(method(applicationDidFinishLaunching:))]
            fn did_finish_launching(&self, _n: &NSNotification) {
                let mtm = self.mtm();
                log::debug!("launched at {:.0} ms", crate::since_start_ms());
                crate::menu::install_main_menu(mtm);
                // Files passed on the command line (`quire paper.pdf`); with none, the last file read.
                let from_args = crate::args::paths_from_args(std::env::args().skip(1));
                let window_open = !self.ivars().windows.borrow().is_empty();
                let recent = if from_args.is_empty() && !window_open {
                    crate::store::with(|s| s.recent(20)).unwrap_or_default()
                } else {
                    vec![]
                };
                for path in crate::args::launch_files(from_args, window_open, &recent, |p| p.is_file()) {
                    self.open_path(path);
                }
                NSApplication::sharedApplication(mtm).activate();
            }

            // Finder double-click, Open With, `open -a Quire x.pdf`, drag onto the Dock icon.
            #[unsafe(method(application:openURLs:))]
            fn open_urls(&self, _app: &NSApplication, urls: &NSArray<NSURL>) {
                for url in urls.iter() {
                    if let Some(p) = url.path() {
                        self.open_path(PathBuf::from(p.to_string()));
                    }
                }
            }

            #[unsafe(method(applicationWillTerminate:))]
            fn will_terminate(&self, _n: &NSNotification) {
                for (_, canvas) in self.ivars().windows.borrow().iter() {
                    canvas.save_state();
                }
            }

            #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
            fn quit_after_last(&self, _app: &NSApplication) -> bool {
                true
            }
        }

        unsafe impl NSWindowDelegate for AppDelegate {
            #[unsafe(method(windowWillClose:))]
            fn window_will_close(&self, n: &NSNotification) {
                let Some(obj) = n.object() else { return };
                let closed: Vec<_> = {
                    let mut windows = self.ivars().windows.borrow_mut();
                    let (gone, keep) = windows.drain(..).partition(|(w, _)| std::ptr::eq(&**w as *const NSWindow as *const AnyObject, &*obj));
                    *windows = keep;
                    gone
                };
                for (_, canvas) in closed {
                    canvas.close();
                }
            }
        }

        impl AppDelegate {
            /// File > Open... (Cmd-O).
            #[unsafe(method(openDocument:))]
            fn open_document(&self, _sender: Option<&AnyObject>) {
                let panel = NSOpenPanel::openPanel(self.mtm());
                panel.setAllowsMultipleSelection(true);
                if panel.runModal() == NSModalResponseOK {
                    for url in panel.URLs().iter() {
                        if let Some(p) = url.path() {
                            self.open_path(PathBuf::from(p.to_string()));
                        }
                    }
                }
            }
        }
    );

    impl AppDelegate {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(DelegateIvars::default());
            // SAFETY: NSObject's designated initializer.
            unsafe { msg_send![super(this), init] }
        }

        fn open_path(&self, path: PathBuf) {
            if let Err(msg) = self.try_open(path).map(drop) {
                show_error(self.mtm(), &msg);
            }
        }

        /// None when the user cancels the password prompt.
        fn try_open(&self, path: PathBuf) -> Result<Option<Retained<CanvasView>>, String> {
            let Some((window, canvas)) = crate::window::make_document_window(self.mtm(), &path)? else {
                return Ok(None);
            };
            window.setDelegate(Some(ProtocolObject::from_ref(self)));
            self.ivars().windows.borrow_mut().push((window, canvas.clone()));
            Ok(Some(canvas))
        }
    }

    thread_local! {
        static DELEGATE: RefCell<Option<Retained<AppDelegate>>> = const { RefCell::new(None) };
    }

    /// Open a document in a new window (`:open`). Errors go back to the asking window.
    pub fn open_path_from(path: PathBuf, asking: &CanvasView) {
        open_path_at(path, None, asking);
    }

    /// Open a document in a new window, at `at` when given (a bookmark) instead of its saved
    /// place.
    pub fn open_path_at(path: PathBuf, at: Option<quire_core::Pos>, asking: &CanvasView) {
        let Some(d) = DELEGATE.with(|d| d.borrow().clone()) else { return };
        match d.try_open(path) {
            Ok(None) => {}
            Ok(Some(canvas)) => {
                if let Some(p) = at {
                    canvas.restore_at(p);
                }
            }
            Err(msg) => {
                log::error!("{msg}");
                asking.send(quire_core::Event::Error(msg));
            }
        }
    }

    /// Open errors before any window exists go to an alert; inside a window they would be
    /// lost when it fails to appear.
    fn show_error(mtm: MainThreadMarker, msg: &str) {
        log::error!("{msg}");
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str("Quire cannot open this file"));
        alert.setInformativeText(&NSString::from_str(msg));
        alert.runModal();
    }

    pub fn run() {
        let mtm = MainThreadMarker::new().expect("main thread");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        let delegate = AppDelegate::new(mtm);
        app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        DELEGATE.with(|d| *d.borrow_mut() = Some(delegate.clone()));
        app.run();
    }
}
