//! Interaction tests: a real Keeper window, driven by clicks and keys through
//! GPUI's dispatch path.

use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::Modifiers;
use gpui::TestAppContext;
use gpui::VisualTestContext;
use gpui::WindowHandle;
use silvestris::core::command::CommandId;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::FileViewMode;
use silvestris::test_support;
use silvestris::ThemePreference;

use crate::app::KeeperApp;
use crate::keeper_window;
use crate::keeper_window::KeeperWindow;

/// One app and window over a throwaway folder.
struct Fixture {
    cx: TestAppContext,
    app: Rc<KeeperApp>,
    window: WindowHandle<KeeperWindow>,
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let base = std::env::temp_dir().join(format!("keeper-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("root");
        fs::create_dir_all(root.join("child")).expect("fixture folder");
        fs::write(root.join("note.txt"), "note").expect("fixture file");
        let mut cx = TestAppContext::single();
        cx.executor().allow_parking();
        let app = cx.update(|cx| {
            test_support::initialize(ThemePreference::default(), cx);
            Rc::new(KeeperApp::open(
                base.join("preferences.json"),
                base.join("restoration.json"),
                cx,
            ))
        });
        cx.update(|cx| keeper_window::open(&app, &root, cx))
            .expect("window opens");
        let window = cx.windows()[0]
            .downcast::<KeeperWindow>()
            .expect("the window root is a Keeper window");
        let mut fixture = Self {
            cx,
            app,
            window,
            root,
        };
        fixture.draw();
        fixture
    }

    fn visual(&self) -> VisualTestContext {
        VisualTestContext::from_window(*self.window, &self.cx)
    }

    fn draw(&mut self) {
        let mut cx = self.visual();
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }

    fn click(&mut self, selector: &'static str) {
        let mut cx = self.visual();
        let bounds = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("nothing is rendered as {selector:?}"));
        cx.simulate_click(bounds.center(), Modifiers::default());
        self.draw();
    }

    /// Run a command as its menu item or shortcut would.
    fn dispatch(&mut self, id: &str) {
        let id = CommandId::new(id);
        let handle: gpui::AnyWindowHandle = *self.window;
        let registry = self
            .window
            .read_with(&self.cx, |window, _| window.browser().registry.clone())
            .expect("window is open");
        handle
            .update(&mut self.cx, |_, window, cx| {
                silvestris::command::dispatch(&registry, None, &id, window, cx);
            })
            .expect("window is open");
        self.draw();
    }

    fn title(&mut self, id: &str) -> String {
        self.window
            .read_with(&self.cx, |window, cx| {
                let registry = window.browser().registry.read(cx);
                let descriptor = registry.descriptors().get(&CommandId::new(id));
                descriptor.expect("a registered command").label.clone()
            })
            .expect("window is open")
    }

    /// Replace the focused field's text.
    fn type_over(&mut self, text: &str) {
        let mut cx = self.visual();
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input(text);
        self.draw();
    }

    /// Right-click the browser's empty area, below the last row.
    fn right_click_background(&mut self) {
        let mut cx = self.visual();
        let size = cx.update(|window, _| window.viewport_size());
        let position = gpui::point(size.width * 0.7, size.height * 0.7);
        cx.simulate_mouse_down(position, gpui::MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(position, gpui::MouseButton::Right, Modifiers::default());
        self.draw();
        self.draw();
    }

    fn keys(&mut self, keys: &str) {
        self.visual().simulate_keystrokes(keys);
        self.draw();
    }

    /// Run the app until `done` holds for the fixture folder.
    fn wait_for(&mut self, done: impl Fn(&std::path::Path) -> bool) {
        for _ in 0..200 {
            self.draw();
            if done(&self.root) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the expected change to the folder never happened");
    }

    fn view_mode(&mut self) -> FileViewMode {
        self.window
            .read_with(&self.cx, |window, cx| {
                window.browser().model.read(cx).view()
            })
            .expect("window is open")
    }

    fn location(&mut self) -> Option<PathBuf> {
        let provider = self.app.provider.clone();
        self.window
            .read_with(&self.cx, |window, cx| {
                provider.resolve(window.browser().model.read(cx).location())
            })
            .expect("window is open")
    }

    fn navigate(&mut self, path: PathBuf) {
        let location = self.app.provider.location_for(&path).expect("a location");
        self.window
            .update(&mut self.cx, |window, _, cx| {
                window
                    .browser()
                    .model
                    .update(cx, |model, cx| model.navigate(location, cx));
            })
            .expect("window is open");
        self.draw();
    }
}

#[test]
fn view_segments_change_the_view() {
    let mut fixture = Fixture::new("views");
    for (selector, mode) in [
        ("segment-view-columns", FileViewMode::Columns),
        ("segment-view-list", FileViewMode::List),
        ("segment-view-icons", FileViewMode::Icons),
    ] {
        fixture.click(selector);
        assert_eq!(fixture.view_mode(), mode, "after clicking {selector}");
    }
}

#[test]
fn back_and_forward_walk_the_history() {
    let mut fixture = Fixture::new("history");
    let root = fixture.root.clone();
    let child = root.join("child");
    fixture.navigate(child.clone());
    assert_eq!(fixture.location(), Some(child.clone()));

    fixture.click("segment-back");
    assert_eq!(fixture.location(), Some(root));

    fixture.click("segment-forward");
    assert_eq!(fixture.location(), Some(child));
}

#[test]
fn go_to_folder_sheet_navigates() {
    let mut fixture = Fixture::new("goto");
    let child = fixture.root.join("child");
    fixture.dispatch(silvestris::file_browser::commands::GO_TO_LOCATION);
    let typed = child.display().to_string();
    fixture.type_over(&typed);
    let mut visual = fixture.visual();
    visual
        .executor()
        .advance_clock(std::time::Duration::from_secs(1));
    fixture.draw();
    fixture
        .window
        .read_with(&fixture.cx, |window, cx| {})
        .unwrap();
    fixture.click("go-to-folder-go");
    assert_eq!(fixture.location(), Some(child));
}

#[test]
fn view_commands_toggle_the_path_bar_and_sidebar() {
    let mut fixture = Fixture::new("toggles");
    assert_eq!(
        fixture.title(crate::commands::TOGGLE_PATH_BAR),
        "Show Path Bar"
    );
    fixture.dispatch(crate::commands::TOGGLE_PATH_BAR);
    assert_eq!(
        fixture.title(crate::commands::TOGGLE_PATH_BAR),
        "Hide Path Bar"
    );
    assert_eq!(
        fixture.title(crate::commands::TOGGLE_SIDEBAR),
        "Hide Sidebar"
    );
    fixture.dispatch(crate::commands::TOGGLE_SIDEBAR);
    assert_eq!(
        fixture.title(crate::commands::TOGGLE_SIDEBAR),
        "Show Sidebar"
    );
    fixture.dispatch(crate::commands::TOGGLE_SIDEBAR);
}

#[test]
fn right_click_shows_a_menu_whose_commands_run() {
    let mut fixture = Fixture::new("context");
    fixture.click("segment-view-list");
    fixture.right_click_background();
    // "New Folder" is the first entry of the background menu.
    fixture.keys("down enter");
    fixture.wait_for(|root| fs::read_dir(root).expect("fixture folder").count() == 3);
}

#[test]
fn a_new_window_takes_the_view_preference() {
    let mut fixture = Fixture::new("defaults");
    assert_eq!(fixture.view_mode(), FileViewMode::Icons);
    let app = fixture.app.clone();
    fixture.cx.update(|cx| {
        app.preferences
            .update(cx, |preferences, cx| {
                preferences.set(
                    "default_view_mode",
                    |value| value.default_view_mode = FileViewMode::Columns,
                    cx,
                )
            })
            .expect("preference saves");
    });
    let root = fixture.root.clone();
    fixture
        .cx
        .update(|cx| keeper_window::open(&app, &root, cx))
        .expect("window opens");
    fixture.window = fixture
        .cx
        .windows()
        .into_iter()
        .filter_map(|window| window.downcast::<KeeperWindow>())
        .find(|window| *window != fixture.window)
        .expect("a second window");
    fixture.draw();
    assert_eq!(fixture.view_mode(), FileViewMode::Columns);
}

#[test]
fn customize_toolbar_opens_the_palette() {
    let mut fixture = Fixture::new("customize");
    fixture.dispatch(crate::commands::CUSTOMIZE_TOOLBAR);
    assert_eq!(fixture.cx.windows().len(), 2);
    let main: gpui::AnyWindowHandle = *fixture.window;
    let preferences = fixture
        .cx
        .windows()
        .into_iter()
        .find(|window| *window != main)
        .expect("a preferences window");
    let mut cx = VisualTestContext::from_window(preferences, &fixture.cx);
    cx.run_until_parked();
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
    assert!(cx.debug_bounds("toolbar-palette").is_some());
}
