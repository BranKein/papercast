//! The macOS half of the menu bar: an `NSStatusItem` whose menu calls back into the app.
//! All of it must run on the main thread, which is where GPUI's app callbacks run.

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol},
    sel,
};
use objc2_app_kit::{NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
use objc2_foundation::NSString;

use super::{Command, Model};

struct Handler(Box<dyn Fn(Command)>);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PapercastMenuTarget"]
    #[ivars = Handler]
    struct Target;

    unsafe impl NSObjectProtocol for Target {}

    impl Target {
        #[unsafe(method(openWindow:))]
        fn open_window(&self, _sender: Option<&AnyObject>) {
            (self.ivars().0)(Command::OpenWindow);
        }

        #[unsafe(method(toggleAutoRun:))]
        fn toggle_auto_run(&self, _sender: Option<&AnyObject>) {
            (self.ivars().0)(Command::ToggleAutoRun);
        }

        #[unsafe(method(togglePlayback:))]
        fn toggle_playback(&self, _sender: Option<&AnyObject>) {
            (self.ivars().0)(Command::TogglePlayback);
        }

        #[unsafe(method(skipBack:))]
        fn skip_back(&self, _sender: Option<&AnyObject>) {
            (self.ivars().0)(Command::SkipBack);
        }

        #[unsafe(method(skipForward:))]
        fn skip_forward(&self, _sender: Option<&AnyObject>) {
            (self.ivars().0)(Command::SkipForward);
        }

        #[unsafe(method(stopRun:))]
        fn stop_run(&self, _sender: Option<&AnyObject>) {
            (self.ivars().0)(Command::Stop);
        }

        #[unsafe(method(quitApp:))]
        fn quit_app(&self, _sender: Option<&AnyObject>) {
            (self.ivars().0)(Command::Quit);
        }
    }
);

pub struct StatusItem {
    mtm: MainThreadMarker,
    item: Retained<NSStatusItem>,
    // AppKit keeps only a weak pointer to a menu item's target, so this must stay alive.
    target: Retained<Target>,
}

impl StatusItem {
    /// `None` when not on the main thread.
    pub fn new(handler: impl Fn(Command) + 'static) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let target = mtm.alloc::<Target>().set_ivars(Handler(Box::new(handler)));
        let target: Retained<Target> = unsafe { msg_send![super(target), init] };
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        Some(Self { mtm, item, target })
    }

    /// Replaces the title and the whole menu; the menu is small, so no diffing.
    pub fn apply(&self, model: &Model) {
        if let Some(button) = self.item.button(self.mtm) {
            // Two copies can run at once (installed app and a dev build), so mark the dev one.
            let title = if crate::profile::is_dev() {
                format!("{} dev", model.title)
            } else {
                model.title.to_owned()
            };
            button.setTitle(&NSString::from_str(&title));
        }
        let menu = NSMenu::new(self.mtm);
        menu.setAutoenablesItems(false);
        for line in &model.lines {
            menu.addItem(&self.entry(line, None));
        }
        if let Some(playback) = &model.playback {
            menu.addItem(&self.entry(&playback.title, None));
            menu.addItem(&self.entry(playback.toggle_action(), Some(sel!(togglePlayback:))));
            menu.addItem(&self.entry("15초 뒤로", Some(sel!(skipBack:))));
            menu.addItem(&self.entry("15초 앞으로", Some(sel!(skipForward:))));
        }
        menu.addItem(&NSMenuItem::separatorItem(self.mtm));
        menu.addItem(&self.entry("창 열기", Some(sel!(openWindow:))));
        if let Some(title) = model.auto_run_action() {
            menu.addItem(&self.entry(title, Some(sel!(toggleAutoRun:))));
        }
        if model.can_stop {
            menu.addItem(&self.entry("중지", Some(sel!(stopRun:))));
        }
        menu.addItem(&NSMenuItem::separatorItem(self.mtm));
        menu.addItem(&self.entry("종료", Some(sel!(quitApp:))));
        self.item.setMenu(Some(&menu));
    }

    /// An item without an action is a plain, greyed-out text line.
    fn entry(&self, title: &str, action: Option<objc2::runtime::Sel>) -> Retained<NSMenuItem> {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                self.mtm.alloc(),
                &NSString::from_str(title),
                action,
                &NSString::new(),
            )
        };
        if action.is_some() {
            unsafe { item.setTarget(Some(&self.target)) };
            item.setEnabled(true);
        } else {
            item.setEnabled(false);
        }
        item
    }
}
