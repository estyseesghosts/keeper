//! Interaction tests: a real Keeper window, driven by clicks and keys through
//! GPUI's dispatch path.

use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::AnyWindowHandle;
use gpui::Modifiers;
use gpui::TestAppContext;
use gpui::VisualTestContext;
use gpui::WindowHandle;
use silvestris::core::command::CommandId;
use silvestris::core::command::MenuEntry;
use silvestris::file_browser::commands;
use silvestris::file_browser::FileBrowserViewEvent;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::FileSearchViewEvent;
use silvestris::file_browser::FileViewMode;
use silvestris::file_browser::SearchScope;
use silvestris::operations::ConflictDecision;
use silvestris::operations::ConflictReply;
use silvestris::operations::OperationRequest;
use silvestris::test_support;
use silvestris::ThemePreference;
use silvestris_views::drag::DragOperation;
use silvestris_views::drag::DropPayload;
use silvestris_views::source_list::SourceDragItem;
use silvestris_views::source_list::SourceDrop;
use silvestris_views::source_list::SourceListDrag;
use silvestris_views::source_list::SourceListEvent;
use silvestris_views::table_view::TableDrag;

use crate::app::KeeperApp;
use crate::keeper_window;
use crate::keeper_window::KeeperWindow;
use crate::persistence::KeeperPreferences;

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
        let _unused = fs::remove_dir_all(&base);
        let root = base.join("root");
        fs::create_dir_all(root.join("child")).expect("fixture folder");
        fs::write(root.join("note.txt"), "note").expect("fixture file");
        let cx = TestAppContext::single();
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

    fn enabled(&mut self, id: &str) -> bool {
        self.read(|window, cx| {
            let registry = window.browser().registry.read(cx);
            let descriptor = registry.descriptors().get(&CommandId::new(id));
            descriptor.expect("a registered command").enabled
        })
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

    fn read<R>(&mut self, read: impl FnOnce(&KeeperWindow, &gpui::App) -> R) -> R {
        self.window
            .read_with(&self.cx, read)
            .expect("window is open")
    }

    fn update<R>(
        &mut self,
        update: impl FnOnce(&mut KeeperWindow, &mut gpui::Context<'_, KeeperWindow>) -> R,
    ) -> R {
        let result = self
            .window
            .update(&mut self.cx, |window, _, cx| update(window, cx))
            .expect("window is open");
        self.draw();
        result
    }

    fn status(&mut self) -> Option<String> {
        self.read(|window, _| window.status_message().map(ToString::to_string))
    }

    fn id_of(&self, path: &std::path::Path) -> silvestris_controls::path_control::LocationId {
        self.app.provider.location_for(path).expect("a location")
    }

    /// Type `text` into the toolbar search field.
    fn search_for(&mut self, text: &str) {
        let field = self.read(|window, _| window.search().field());
        let handle: gpui::AnyWindowHandle = *self.window;
        handle
            .update(&mut self.cx, |_, window, cx| {
                let focus = gpui::Focusable::focus_handle(field.read(cx), cx);
                window.focus(&focus, cx);
            })
            .expect("window is open");
        self.draw();
        self.type_over(text);
    }

    fn search_text(&mut self) -> String {
        self.read(|window, cx| window.search().field().read(cx).text().to_string())
    }

    fn searching(&mut self) -> bool {
        self.read(|window, _| window.search().is_searching())
    }

    /// Let timers and background work run until `done` holds.
    fn until(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        for _ in 0..200 {
            self.visual()
                .executor()
                .advance_clock(std::time::Duration::from_millis(100));
            self.draw();
            if done(self) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("timed out waiting for {what}");
    }

    /// Select the entry at `path` in the browser.
    fn select(&mut self, path: PathBuf) {
        self.update(|window, cx| {
            window.browser().view.update(cx, |view, cx| {
                view.restore_position(Some(path), None, cx);
            });
        });
    }

    fn selection(&mut self) -> Vec<String> {
        self.read(|window, cx| {
            window
                .browser()
                .view
                .read(cx)
                .targets(cx)
                .iter()
                .map(|target| target.entry.name.to_string())
                .collect()
        })
    }

    fn drop_on_sidebar(&mut self, item: SourceDragItem, target: SourceDrop) {
        self.update(|window, cx| {
            window.sidebar_mut().source_list.update(cx, |_, cx| {
                cx.emit(SourceListEvent::Dropped {
                    payload: DropPayload::Items(item),
                    target,
                    operation: DragOperation::Copy,
                });
            });
        });
    }

    fn favorites(&mut self) -> Vec<PathBuf> {
        let app = self.app.clone();
        self.cx
            .update(|cx| app.preferences.read(cx).value().favorites.clone())
    }

    fn set_preference(&mut self, key: &str, change: impl FnOnce(&mut KeeperPreferences) + 'static) {
        let app = self.app.clone();
        self.cx.update(|cx| {
            app.preferences
                .update(cx, |preferences, cx| preferences.set(key, change, cx))
                .expect("preference saves");
        });
    }

    /// Ids of Keeper windows currently showing exactly `path`.
    fn windows_showing(
        &self,
        path: &std::path::Path,
    ) -> Vec<silvestris::window_controller::AppWindowId> {
        let provider = self.app.provider.clone();
        self.cx
            .windows()
            .into_iter()
            .filter_map(|handle| {
                let keeper = handle.downcast::<KeeperWindow>()?;
                let (id, shown) = keeper
                    .read_with(&self.cx, |window, cx| {
                        (
                            window.id(),
                            provider.resolve(window.browser().model.read(cx).location()),
                        )
                    })
                    .ok()?;
                (shown.as_deref() == Some(path)).then_some(id)
            })
            .collect()
    }

    /// Where the Keeper window `id` is showing.
    fn location_of(&self, id: silvestris::window_controller::AppWindowId) -> Option<PathBuf> {
        let record = self
            .cx
            .read(|cx| silvestris::window_controller::record(id, cx))?;
        let keeper = record.handle.downcast::<KeeperWindow>()?;
        let provider = self.app.provider.clone();
        keeper
            .read_with(&self.cx, |window, cx| {
                provider.resolve(window.browser().model.read(cx).location())
            })
            .ok()
            .flatten()
    }

    /// The selected entry names in the Keeper window `id`.
    fn selection_of(&self, id: silvestris::window_controller::AppWindowId) -> Vec<String> {
        let Some(record) = self
            .cx
            .read(|cx| silvestris::window_controller::record(id, cx))
        else {
            return Vec::new();
        };
        let Some(keeper) = record.handle.downcast::<KeeperWindow>() else {
            return Vec::new();
        };
        keeper
            .read_with(&self.cx, |window, cx| {
                window
                    .browser()
                    .view
                    .read(cx)
                    .targets(cx)
                    .iter()
                    .map(|target| target.entry.name.to_string())
                    .collect()
            })
            .unwrap_or_default()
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

    fn navigate(&mut self, path: &std::path::Path) {
        let location = self.app.provider.location_for(path).expect("a location");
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
    fixture.navigate(&child);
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
    let visual = fixture.visual();
    visual
        .executor()
        .advance_clock(std::time::Duration::from_secs(1));
    fixture.draw();
    fixture.click("go-to-folder-go");
    assert_eq!(fixture.location(), Some(child));
}

#[test]
fn view_commands_toggle_the_window_chrome() {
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
    assert_eq!(
        fixture.title(crate::commands::TOGGLE_TOOLBAR),
        "Hide Toolbar"
    );
    fixture.dispatch(crate::commands::TOGGLE_TOOLBAR);
    assert_eq!(
        fixture.title(crate::commands::TOGGLE_TOOLBAR),
        "Show Toolbar"
    );
    // The window still draws with the toolbar hidden.
    fixture.draw();
    assert_eq!(
        fixture.title(crate::commands::TOGGLE_STATUS_BAR),
        "Hide Status Bar"
    );
    fixture.dispatch(crate::commands::TOGGLE_STATUS_BAR);
    assert_eq!(
        fixture.title(crate::commands::TOGGLE_STATUS_BAR),
        "Show Status Bar"
    );
    fixture.draw();
}

#[test]
fn list_view_uses_measured_finder_attribute_columns() {
    let mut fixture = Fixture::new("list-columns");
    fixture.dispatch(silvestris::file_browser::commands::VIEW_LIST);
    fixture
        .visual()
        .simulate_resize(gpui::size(gpui::px(900.0), gpui::px(570.0)));
    fixture.draw();
    let mut cx = fixture.visual();
    let name = cx.debug_bounds("table-header-name").expect("name column");
    let modified = cx
        .debug_bounds("table-header-modified")
        .expect("date column");
    let size = cx.debug_bounds("table-header-size").expect("size column");
    let kind = cx.debug_bounds("table-header-kind").expect("kind column");
    assert_eq!(modified.left() - name.left(), gpui::px(300.0));
    assert_eq!(size.left() - modified.left(), gpui::px(181.0));
    assert_eq!(kind.left() - size.left(), gpui::px(97.0));
    assert!(kind.size.width > gpui::px(0.0));
}

#[test]
fn path_bar_is_above_the_status_strip_and_hides_during_search() {
    let mut fixture = Fixture::new("path-layout");
    fixture.dispatch(crate::commands::TOGGLE_PATH_BAR);
    let mut cx = fixture.visual();
    let path = cx.debug_bounds("path-control").expect("path bar");
    let status = cx.debug_bounds("keeper-status").expect("item count");
    assert!(path.bottom() <= status.top());

    fixture.search_for("note");
    assert!(fixture.searching());
    assert!(fixture.visual().debug_bounds("path-control").is_none());
    fixture.keys("secondary-a backspace");
    assert!(fixture.visual().debug_bounds("path-control").is_some());

    fixture.dispatch(crate::commands::TOGGLE_PATH_BAR);
    assert!(fixture.visual().debug_bounds("path-control").is_none());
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
fn navigation_dismisses_the_context_menu() {
    let mut fixture = Fixture::new("context-navigation");
    fixture.click("segment-view-list");
    fixture.right_click_background();
    assert!(fixture.read(|window, cx| window.context_menu_open(cx)));
    fixture.navigate(&fixture.root.join("child"));
    assert!(!fixture.read(|window, cx| window.context_menu_open(cx)));
}

#[test]
fn right_click_on_a_selected_row_targets_the_group() {
    let mut fixture = Fixture::new("context-selection");
    fixture.click("segment-view-list");
    fixture.update(|window, cx| {
        let controller = window.browser().model.read(cx).controller();
        controller.update(cx, |controller, _| controller.select_all());
    });
    assert_eq!(fixture.selection().len(), 2);
    let received = Rc::new(Cell::new(false));
    let _subscription = fixture.update(|window, cx| {
        let received = received.clone();
        cx.subscribe(&window.browser().view, move |_, _, event, _| {
            if matches!(event, FileBrowserViewEvent::SelectionContextMenu { .. }) {
                received.set(true);
            }
        })
    });
    let id = fixture.id_of(&fixture.root.join("note.txt"));
    let selector = format!("table-row-{id}").leak();
    let mut cx = fixture.visual();
    let position = cx.debug_bounds(selector).expect("file row").center();
    cx.simulate_mouse_down(position, gpui::MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(position, gpui::MouseButton::Right, Modifiers::default());
    fixture.draw();
    assert!(received.get());
    assert_eq!(fixture.selection().len(), 2);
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
fn restored_windows_keep_their_own_view_and_sidebar_width() {
    let mut fixture = Fixture::new("restore-own");
    // The first window: list view with a narrow sidebar.
    fixture.update(|window, cx| {
        let mut preference = window.sidebar_mut().preference();
        preference.width = 248.;
        window.sidebar_mut().set_preference(preference, cx);
    });
    fixture.click("segment-view-list");
    assert_eq!(fixture.view_mode(), FileViewMode::List);

    // The second window: columns with a wider sidebar.
    let app = fixture.app.clone();
    let root = fixture.root.clone();
    let first = fixture.window;
    fixture
        .cx
        .update(|cx| keeper_window::open(&app, &root, cx))
        .expect("window opens");
    fixture.window = fixture
        .cx
        .windows()
        .into_iter()
        .filter_map(|window| window.downcast::<KeeperWindow>())
        .find(|window| *window != first)
        .expect("a second window");
    fixture.update(|window, cx| {
        let mut preference = window.sidebar_mut().preference();
        preference.width = 332.;
        window.sidebar_mut().set_preference(preference, cx);
    });
    fixture.click("segment-view-columns");
    assert_eq!(fixture.view_mode(), FileViewMode::Columns);
    let first_width = first
        .update(&mut fixture.cx, |window, _, _| {
            window.sidebar_mut().preference().width
        })
        .expect("the first window is open");
    assert_eq!(first_width, 248., "the first window kept its own width");

    // Restart: write the snapshot, drop the windows, then restore it.
    let path = fixture.app.restoration_path.clone();
    fixture.cx.update(|cx| {
        silvestris::restoration::set_path(path, cx);
        silvestris::restoration::terminate(cx).expect("the restart snapshot writes");
        // A test process outlives the shutdown, so close the windows the
        // terminated controller left behind before restoring them.
        for window in cx.windows() {
            window
                .update(cx, |_, window, _| window.remove_window())
                .expect("the old window closes");
        }
        silvestris::restoration::reset(cx);
        assert!(
            crate::restoration::register_and_restore(&app, cx),
            "the saved windows restore"
        );
    });

    let restored: Vec<(FileViewMode, f32)> = fixture
        .cx
        .windows()
        .into_iter()
        .filter_map(|window| window.downcast::<KeeperWindow>())
        .map(|window| {
            window
                .update(&mut fixture.cx, |window, _, cx| {
                    (
                        window.browser().model.read(cx).view(),
                        window.sidebar_mut().preference().width,
                    )
                })
                .expect("a restored window")
        })
        .collect();
    assert_eq!(restored.len(), 2, "both windows came back: {restored:?}");
    assert!(
        restored.contains(&(FileViewMode::List, 248.)),
        "the first window kept its own view and width: {restored:?}"
    );
    assert!(
        restored.contains(&(FileViewMode::Columns, 332.)),
        "the second window kept its own view and width: {restored:?}"
    );
}

/// Draw the window a few times so deferred layout settles.
fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
    }
}

#[test]
fn customize_toolbar_opens_the_palette() {
    let mut fixture = Fixture::new("customize");
    fixture.dispatch(crate::commands::CUSTOMIZE_TOOLBAR);
    assert_eq!(fixture.cx.windows().len(), 2);
    let main: AnyWindowHandle = *fixture.window;
    let preferences = fixture
        .cx
        .windows()
        .into_iter()
        .find(|window| *window != main)
        .expect("a preferences window");
    let mut cx = VisualTestContext::from_window(preferences, &fixture.cx);
    cx.run_until_parked();
    settle(&mut cx);
    assert!(cx.debug_bounds("toolbar-palette").is_some());
}

fn item(fixture: &Fixture, path: &std::path::Path) -> SourceDragItem {
    SourceDragItem::Items(TableDrag::single(fixture.id_of(path)))
}

#[test]
fn the_search_shortcut_focuses_the_toolbar_field() {
    let mut fixture = Fixture::new("search-shortcut");
    fixture.keys("secondary-alt-f n");
    assert_eq!(fixture.search_text(), "n");
    assert!(fixture.searching());
}

#[test]
fn clearing_search_restores_the_browser_selection_and_keeps_search_focused() {
    let mut fixture = Fixture::new("search-clear");
    fixture.select(fixture.root.join("child"));
    assert_eq!(fixture.selection(), ["child"]);
    fixture.search_for("note");
    assert!(fixture.searching());
    fixture.keys("secondary-a backspace");
    assert!(!fixture.searching());
    let hits = fixture.read(|window, cx| {
        let view = window.search().view.read(cx);
        view.search().read(cx).hits().len()
    });
    assert_eq!(hits, 0);
    assert_eq!(fixture.selection(), ["child"]);
    fixture.keys("n");
    assert_eq!(fixture.search_text(), "n");
    assert!(fixture.searching());
}

#[test]
fn navigating_leaves_search() {
    let mut fixture = Fixture::new("search-navigate");
    let child = fixture.root.join("child");
    fixture.search_for("note");
    fixture.navigate(&child);
    assert!(!fixture.searching());
    assert_eq!(fixture.search_text(), "");
}

#[test]
fn a_late_search_reveal_cannot_undo_navigation() {
    let mut fixture = Fixture::new("late-search-reveal");
    let child = fixture.root.join("child");
    fixture.search_for("note");
    fixture.until("a hit", |fixture| {
        fixture.read(|window, cx| {
            let view = window.search().view.read(cx);
            !view.search().read(cx).hits().is_empty()
        })
    });
    let hit = fixture.read(|window, cx| {
        let view = window.search().view.read(cx);
        view.search().read(cx).hits()[0].clone()
    });
    fixture.search_for("no-match");
    fixture.update(|window, cx| {
        window.search().view.update(cx, |_, cx| {
            cx.emit(FileSearchViewEvent::Reveal(hit.clone()));
        });
    });
    assert!(fixture.searching());
    assert_eq!(fixture.search_text(), "no-match");
    fixture.navigate(&child);
    fixture.update(|window, cx| {
        window.search().view.update(cx, |_, cx| {
            cx.emit(FileSearchViewEvent::Reveal(hit));
        });
    });
    assert_eq!(fixture.location(), Some(child));
    assert!(!fixture.searching());
}

#[test]
fn revealing_a_result_selects_it_and_empties_the_field() {
    let mut fixture = Fixture::new("search-reveal");
    fs::write(fixture.root.join("child").join("needle.txt"), "x").expect("file");
    fixture.search_for("needle");
    fixture.update(|window, cx| {
        window.search().view.update(cx, |view, cx| {
            view.set_scope(SearchScope::Subtree, cx);
        });
    });
    fixture.until("a hit", |fixture| {
        fixture.read(|window, cx| {
            let view = window.search().view.read(cx);
            !view.search().read(cx).hits().is_empty()
        })
    });
    fixture.update(|window, cx| {
        let view = window.search().view.clone();
        view.update(cx, |view, cx| {
            let id = gpui::SharedString::from(view.search().read(cx).hits()[0].id().to_string());
            view.reveal(&id, cx);
        });
    });
    fixture.until("the selection", |fixture| {
        fixture.selection() == ["needle.txt"]
    });
    assert!(!fixture.searching());
    assert_eq!(fixture.search_text(), "");
    assert_eq!(fixture.location(), Some(fixture.root.join("child")));
}

#[test]
fn the_window_title_follows_the_folder() {
    let mut fixture = Fixture::new("title");
    let child = fixture.root.join("child");
    fixture.navigate(&child);
    let id = fixture.read(|window, _| window.id());
    let record = fixture
        .cx
        .update(|cx| silvestris::window_controller::record(id, cx))
        .expect("a record");
    assert_eq!(record.title.as_ref(), "child");
    assert!(record.content.is_some(), "restoration content is stored");
}

#[test]
fn status_layout_keeps_the_slider_visible_only_in_the_icon_browser() {
    let mut fixture = Fixture::new("status-layout");
    fixture.click("segment-view-icons");
    fixture
        .visual()
        .simulate_resize(gpui::size(gpui::px(420.0), gpui::px(400.0)));
    fixture.update(|window, cx| {
        window.set_status(
            "The selected files could not be moved to the requested folder.".into(),
            cx,
        );
    });
    let mut cx = fixture.visual();
    let status = cx.debug_bounds("keeper-status").expect("status text");
    let slider = cx
        .debug_bounds("keeper-icon-size")
        .expect("icon size slider");
    assert!((status.center().x - gpui::px(210.0)).as_f32().abs() <= 1.0);
    assert!(status.right() < slider.left());
    assert_eq!(slider.size.width, gpui::px(80.0));

    fixture.search_for("note");
    assert!(fixture.searching());
    assert!(fixture.visual().debug_bounds("keeper-icon-size").is_none());
    fixture.keys("secondary-a backspace");
    assert!(!fixture.searching());
    assert!(fixture.visual().debug_bounds("keeper-icon-size").is_some());
    fixture.dispatch(silvestris::file_browser::commands::VIEW_LIST);
    assert!(fixture.visual().debug_bounds("keeper-icon-size").is_none());
    assert!(fixture.visual().debug_bounds("keeper-status").is_some());
}

#[test]
fn replacement_status_gets_a_full_display_interval() {
    let mut fixture = Fixture::new("status-expiry");
    fixture.update(|window, cx| window.set_status("First operation failed.".into(), cx));
    fixture.until("the first status", |fixture| fixture.status().is_some());
    fixture
        .visual()
        .executor()
        .advance_clock(std::time::Duration::from_secs(8));
    fixture.update(|window, cx| window.set_status("Second operation failed.".into(), cx));
    fixture
        .visual()
        .executor()
        .advance_clock(std::time::Duration::from_secs(3));
    fixture.draw();
    assert_eq!(
        fixture.status().as_deref(),
        Some("Second operation failed.")
    );

    fixture.until("the status to clear", |fixture| fixture.status().is_none());
}

#[test]
fn duplicating_selects_the_new_item() {
    let mut fixture = Fixture::new("duplicate");
    fixture.click("segment-view-list");
    let note = fixture.root.join("note.txt");
    fixture.select(note);
    fixture.dispatch(silvestris::file_browser::commands::DUPLICATE);
    fixture.until("the copy to be selected", |fixture| {
        let selected = fixture.selection();
        selected.len() == 1 && selected[0] != "note.txt"
    });
    assert_eq!(fixture.status(), None);
}

#[test]
fn closing_the_source_window_does_not_stop_the_operation() {
    let mut fixture = Fixture::new("close-source");
    let root = fixture.root.clone();
    let destination = root.join("child");
    fs::write(destination.join("note.txt"), "old").expect("conflicting file");
    fixture
        .cx
        .update(|cx| keeper_window::open(&fixture.app, &root, cx))
        .expect("second window opens");
    fixture.click("segment-view-list");
    fixture.select(root.join("note.txt"));
    fixture.dispatch(commands::COPY);
    fixture.navigate(&destination);
    fixture.dispatch(commands::PASTE);

    let app = fixture.app.clone();
    let id = fixture.cx.read(|cx| {
        app.queue
            .read(cx)
            .records()
            .find(|record| {
                matches!(
                    &record.request,
                    OperationRequest::Copy { destination: target, .. } if target == &destination
                )
            })
            .expect("the copy operation")
            .id
    });
    // The conflict holds the operation in flight until it is answered.
    fixture.until("the conflict", |fixture| {
        fixture.cx.read(|cx| {
            app.queue
                .read(cx)
                .record(id)
                .is_some_and(|record| record.conflict.is_some())
        })
    });
    let source = fixture.read(|window, _| window.id());
    // A second window was opened above, so one Keeper window remains after the source closes.
    let cx = VisualTestContext::from_window(fixture.cx.windows()[1], &fixture.cx);
    let closed = fixture
        .cx
        .update(|cx| silvestris::window_controller::close(source, cx));
    cx.run_until_parked();
    assert!(closed, "the source window refused to close");
    // The operation's progress window is separate, so count only Keeper windows.
    let keeper_windows = fixture
        .cx
        .windows()
        .into_iter()
        .filter(|handle| handle.downcast::<KeeperWindow>().is_some())
        .count();
    assert_eq!(keeper_windows, 1, "the source window is still open");

    fixture.cx.update(|cx| {
        app.queue.update(cx, |queue, cx| {
            queue.resolve(id, ConflictReply::for_all(ConflictDecision::Replace), cx);
        });
    });
    let copied = destination.join("note.txt");
    // The copy runs on a background thread: the sleep, not advance_clock, gives it time to run.
    let contents = (0..200).find_map(|_| {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(100));
        cx.run_until_parked();
        let contents = fs::read_to_string(&copied).ok();
        if contents.as_deref() == Some("note") {
            contents
        } else {
            std::thread::sleep(std::time::Duration::from_millis(10));
            None
        }
    });
    assert_eq!(contents.as_deref(), Some("note"));
}

#[test]
fn sidebar_drops_add_reorder_and_transfer() {
    let mut fixture = Fixture::new("sidebar-drops");
    let root = fixture.root.clone();
    let first = root.join("child");
    let second = root.join("second");
    fs::create_dir(&second).expect("folder");
    let home = fixture.app.provider.home().expect("a home folder");
    fixture.until("sidebar places", |fixture| {
        fixture.read(|window, cx| window.has_places(cx))
    });

    // A folder dropped in the Places section becomes a favorite.
    let drag = item(&fixture, &first);
    fixture.drop_on_sidebar(drag, SourceDrop::After(home.to_string()));
    let target = SourceDrop::After(fixture.id_of(&first).to_string());
    let drag = item(&fixture, &second);
    fixture.drop_on_sidebar(drag, target);
    assert_eq!(fixture.favorites(), [first.clone(), second.clone()]);

    // Reordering touches only the favorites.
    let row = SourceDragItem::Row(SourceListDrag {
        id: fixture.id_of(&second).to_string(),
    });
    let target = SourceDrop::Before(fixture.id_of(&first).to_string());
    fixture.drop_on_sidebar(row, target);
    assert_eq!(fixture.favorites(), [second.clone(), first.clone()]);

    // A folder onto itself is refused, visibly.
    let drag = item(&fixture, &first);
    let target = SourceDrop::After(fixture.id_of(&first).to_string());
    fixture.drop_on_sidebar(drag, target);
    assert!(fixture
        .status()
        .is_some_and(|status| status.contains("itself")));

    // A file dropped on a favorite is copied there.
    let note = root.join("note.txt");
    let drag = item(&fixture, &note);
    let target = SourceDrop::After(fixture.id_of(&first).to_string());
    fixture.drop_on_sidebar(drag, target);
    fixture.until("the copy", |_| first.join("note.txt").exists());
}

#[test]
fn get_info_keeps_its_file_and_closes_with_its_window() {
    let mut fixture = Fixture::new("info");
    fixture.click("segment-view-list");
    let note = fixture.root.join("note.txt");
    let child = fixture.root.join("child");
    let info_windows =
        |fixture: &mut Fixture| fixture.read(|window, cx| window.open_info_windows(cx));
    let title = |fixture: &mut Fixture, id| {
        fixture
            .cx
            .update(|cx| silvestris::window_controller::record(id, cx))
            .map(|record| record.title.to_string())
    };
    fixture.select(note.clone());
    fixture.dispatch(crate::commands::INFO);
    let first = info_windows(&mut fixture)[0];

    fixture.select(child);
    assert_eq!(title(&mut fixture, first).as_deref(), Some("note.txt Info"));

    fixture.dispatch(crate::commands::INFO);
    let both = info_windows(&mut fixture);
    assert_eq!(both.len(), 2);
    assert_eq!(title(&mut fixture, both[1]).as_deref(), Some("child Info"));

    fixture.select(note);
    fixture.dispatch(crate::commands::INFO);
    assert_eq!(info_windows(&mut fixture), both);

    fixture
        .cx
        .update(|cx| silvestris::window_controller::close(first, cx));
    fixture.draw();
    fixture.dispatch(crate::commands::INFO);
    let reopened = info_windows(&mut fixture);
    assert_eq!(reopened.len(), 2);
    assert!(!reopened.contains(&first));

    let id = fixture.read(|window, _| window.id());
    fixture
        .cx
        .update(|cx| silvestris::window_controller::close(id, cx));
    fixture.visual().run_until_parked();
    assert!(fixture.cx.windows().is_empty());
}

#[test]
fn get_info_opens_one_window_per_item_up_to_the_cap_and_reuses_them() {
    let mut fixture = Fixture::new("info-summary");
    for index in 0..10 {
        fs::write(fixture.root.join(format!("item-{index}.txt")), "item").expect("fixture file");
    }
    fixture.dispatch(silvestris::file_browser::commands::REFRESH);
    fixture.until("all items to be listed", |fixture| {
        fixture.read(|window, cx| {
            window
                .browser()
                .model
                .read(cx)
                .controller()
                .read(cx)
                .visible_len()
                == 12
        })
    });
    fixture.update(|window, cx| {
        let controller = window.browser().model.read(cx).controller();
        controller.update(cx, |controller, _| controller.select_all());
    });
    let (owner, targets) =
        fixture.read(|window, cx| (window.id(), window.browser().view.read(cx).targets(cx)));
    let mut info = crate::info_window::InfoWindows::new(&fixture.app, owner);
    fixture.cx.update(|cx| {
        let skipped = info.show(targets.clone(), cx).expect("open windows");
        let opened = info.open_windows(cx);
        assert_eq!(
            opened.len(),
            10,
            "one window per item, no summary, up to the cap"
        );
        assert_eq!(skipped, targets.len() - 10);
        info.show(targets, cx).expect("reuse windows");
        assert_eq!(info.open_windows(cx), opened);
    });
}

#[test]
fn get_info_closes_when_its_file_disappears_from_the_listing() {
    let mut fixture = Fixture::new("info-deleted");
    let note = fixture.root.join("note.txt");
    fixture.select(note.clone());
    fixture.dispatch(crate::commands::INFO);
    let id = fixture.read(|window, cx| window.open_info_windows(cx)[0]);
    fs::remove_file(note).expect("delete the fixture file");
    fixture.dispatch(silvestris::file_browser::commands::REFRESH);
    fixture.until("the missing item's info window to close", |fixture| {
        fixture
            .cx
            .update(|cx| silvestris::window_controller::record(id, cx).is_none())
    });
}

#[test]
fn an_invalid_go_to_folder_path_keeps_the_sheet() {
    let mut fixture = Fixture::new("goto-invalid");
    let root = fixture.root.clone();
    fixture.dispatch(silvestris::file_browser::commands::GO_TO_LOCATION);
    let typed = root.join("missing").display().to_string();
    fixture.type_over(&typed);
    fixture.keys("enter");
    assert!(fixture.visual().debug_bounds("silvestris-sheet").is_some());
    assert_eq!(fixture.location(), Some(root));
}

#[test]
fn get_info_is_enabled_only_with_a_selection() {
    let mut fixture = Fixture::new("info-enabled");
    fixture.click("segment-view-list");
    assert!(!fixture.enabled(crate::commands::INFO));
    let note = fixture.root.join("note.txt");
    fixture.select(note);
    assert!(fixture.enabled(crate::commands::INFO));
}

#[test]
fn keyboard_shortcuts_switch_views_and_open_windows() {
    let mut fixture = Fixture::new("shortcuts");
    // Each switch replaces the focused view; the next shortcut must still land.
    fixture.keys("secondary-2");
    assert_eq!(fixture.view_mode(), FileViewMode::List);
    fixture.keys("secondary-3");
    assert_eq!(fixture.view_mode(), FileViewMode::Columns);
    fixture.keys("secondary-1");
    assert_eq!(fixture.view_mode(), FileViewMode::Icons);
    fixture.keys("secondary-n");
    fixture.until("a second window", |fixture| fixture.cx.windows().len() == 2);
}

#[test]
fn keyboard_shortcuts_toggle_the_window_chrome() {
    let mut fixture = Fixture::new("chrome-shortcuts");
    // The sidebar's id is not visible to debug_bounds, so it is checked by title only.
    for (id, shortcut, selector) in [
        (crate::commands::TOGGLE_SIDEBAR, "secondary-alt-s", None),
        (
            crate::commands::TOGGLE_PATH_BAR,
            "secondary-alt-p",
            Some("path-control"),
        ),
        (crate::commands::TOGGLE_TOOLBAR, "secondary-alt-t", None),
        (
            crate::commands::TOGGLE_STATUS_BAR,
            "secondary-/",
            Some("keeper-status"),
        ),
    ] {
        let before = fixture.title(id);
        // "Hide ..." means the chrome is on screen right now.
        let was_visible = before.starts_with("Hide");
        if let Some(selector) = selector {
            assert_eq!(
                fixture.visual().debug_bounds(selector).is_some(),
                was_visible,
                "{selector} disagrees with the title {before:?}"
            );
        }
        fixture.keys(shortcut);
        let after = fixture.title(id);
        assert_ne!(after, before, "{shortcut} did not flip {id}");
        if let Some(selector) = selector {
            assert_eq!(
                fixture.visual().debug_bounds(selector).is_some(),
                !was_visible,
                "{selector} did not follow {shortcut}"
            );
        }
        fixture.keys(shortcut);
        assert_eq!(
            fixture.title(id),
            before,
            "{shortcut} did not flip {id} back"
        );
        if let Some(selector) = selector {
            assert_eq!(
                fixture.visual().debug_bounds(selector).is_some(),
                was_visible,
                "{selector} did not come back after {shortcut}"
            );
        }
    }
}

#[test]
fn the_action_menu_runs_its_commands() {
    let mut fixture = Fixture::new("action");
    fixture.click("action");
    // "New Folder" is the first entry of the Action menu.
    fixture.keys("down enter");
    fixture.wait_for(|root| fs::read_dir(root).expect("fixture folder").count() == 3);
}

#[test]
fn opening_a_folder_and_choosing_a_sidebar_place_navigate() {
    let mut fixture = Fixture::new("open");
    let windows = fixture.cx.windows().len();
    let app = fixture.app.clone();
    assert!(
        !fixture
            .cx
            .read(|cx| app.preferences.read(cx).value().open_folders_in_new_window),
        "the preference defaults off"
    );
    let child = fixture.root.join("child");
    fixture.click("segment-view-list");
    fixture.select(child.clone());
    fixture.dispatch(silvestris::file_browser::commands::OPEN);
    assert_eq!(fixture.location(), Some(child));

    let home = fixture.app.provider.home().expect("a home folder");
    fixture.update(|window, cx| {
        window.sidebar_mut().source_list.update(cx, |_, cx| {
            cx.emit(SourceListEvent::Selected(home.to_string()));
        });
    });
    let expected = fixture.app.provider.resolve(&home);
    assert_eq!(fixture.location(), expected);
    assert_eq!(
        fixture.cx.windows().len(),
        windows,
        "with the preference off nothing opens a second window"
    );
}

#[test]
fn opening_a_folder_opens_a_window_when_preferred() {
    let mut fixture = Fixture::new("open-new-window");
    fixture.set_preference("open_folders_in_new_window", |value| {
        value.open_folders_in_new_window = true;
    });
    let child = fixture.root.join("child");
    fixture.click("segment-view-list");
    fixture.select(child.clone());
    fixture.dispatch(silvestris::file_browser::commands::OPEN);
    fixture.until("the folder window", |fixture| {
        !fixture.windows_showing(&child).is_empty()
    });
    let id = fixture.windows_showing(&child)[0];
    assert_eq!(fixture.location_of(id), Some(child.clone()));
    assert_eq!(
        fixture.location(),
        Some(fixture.root.clone()),
        "the source window stayed where it was"
    );
}

#[test]
fn a_sidebar_place_opens_a_window_when_preferred() {
    let mut fixture = Fixture::new("sidebar-new-window");
    fixture.set_preference("open_folders_in_new_window", |value| {
        value.open_folders_in_new_window = true;
    });
    fixture.until("sidebar places", |fixture| {
        fixture.read(|window, cx| window.has_places(cx))
    });
    let home = fixture.app.provider.home().expect("a home folder");
    let path = fixture.app.provider.resolve(&home).expect("home path");
    fixture.update(|window, cx| {
        window.sidebar_mut().source_list.update(cx, |_, cx| {
            cx.emit(SourceListEvent::Selected(home.to_string()));
        });
    });
    fixture.until("the place window", |fixture| {
        !fixture.windows_showing(&path).is_empty()
    });
    assert_eq!(fixture.location(), Some(fixture.root.clone()));
}

#[test]
fn go_to_folder_opens_a_window_when_preferred() {
    let mut fixture = Fixture::new("goto-new-window");
    fixture.set_preference("open_folders_in_new_window", |value| {
        value.open_folders_in_new_window = true;
    });
    let child = fixture.root.join("child");
    fixture.dispatch(silvestris::file_browser::commands::GO_TO_LOCATION);
    let typed = child.display().to_string();
    fixture.type_over(&typed);
    fixture
        .visual()
        .executor()
        .advance_clock(std::time::Duration::from_secs(1));
    fixture.draw();
    fixture.click("go-to-folder-go");
    fixture.until("the folder window", |fixture| {
        !fixture.windows_showing(&child).is_empty()
    });
    assert_eq!(fixture.location(), Some(fixture.root.clone()));
}

#[test]
fn revealing_a_result_opens_a_window_when_preferred() {
    let mut fixture = Fixture::new("search-reveal-window");
    fixture.set_preference("open_folders_in_new_window", |value| {
        value.open_folders_in_new_window = true;
    });
    let child = fixture.root.join("child");
    fs::write(child.join("needle.txt"), "x").expect("file");
    fixture.search_for("needle");
    fixture.update(|window, cx| {
        window
            .search()
            .view
            .update(cx, |view, cx| view.set_scope(SearchScope::Subtree, cx));
    });
    fixture.until("a hit", |fixture| {
        fixture.read(|window, cx| {
            let view = window.search().view.read(cx);
            !view.search().read(cx).hits().is_empty()
        })
    });
    fixture.update(|window, cx| {
        let view = window.search().view.clone();
        view.update(cx, |view, cx| {
            let id = gpui::SharedString::from(view.search().read(cx).hits()[0].id().to_string());
            view.reveal(&id, cx);
        });
    });
    fixture.until("the result window", |fixture| {
        !fixture.windows_showing(&child).is_empty()
    });
    let id = fixture.windows_showing(&child)[0];
    fixture.until("the selection", |fixture| {
        fixture.selection_of(id) == vec![String::from("needle.txt")]
    });
    assert!(fixture.searching(), "the source window keeps its search");
}

#[test]
fn an_open_folder_is_brought_forward_not_duplicated() {
    let mut fixture = Fixture::new("open-existing");
    fixture.set_preference("open_folders_in_new_window", |value| {
        value.open_folders_in_new_window = true;
    });
    let child = fixture.root.join("child");
    let inside = child.join("inside.txt");
    fs::write(&inside, "x").expect("file");
    fixture.click("segment-view-list");
    fixture.select(child.clone());
    fixture.dispatch(silvestris::file_browser::commands::OPEN);
    fixture.until("the folder window", |fixture| {
        !fixture.windows_showing(&child).is_empty()
    });
    let child_id = fixture.windows_showing(&child)[0];
    let windows = fixture.cx.windows().len();
    let source = fixture.read(|window, _| window.id());

    // Put the source in front, so bringing the folder window forward is
    // observable rather than already true.
    fixture
        .cx
        .update(|cx| silvestris::window_controller::activate(source, cx));
    fixture.draw();
    let active = fixture.cx.read(|cx| {
        silvestris::window_controller::window_menu(cx)
            .into_iter()
            .find(|item| item.active)
            .map(|item| item.id)
    });
    assert_eq!(active, Some(source), "the source is active before reuse");

    let app = fixture.app.clone();
    fixture.cx.update(|cx| {
        keeper_window::open_folder(&app, &child, Some(inside), cx)
            .expect("the folder window is reused")
    });
    fixture.until("the restored selection", |fixture| {
        fixture.selection_of(child_id) == vec![String::from("inside.txt")]
    });
    assert_eq!(fixture.cx.windows().len(), windows, "no second window");
    assert_eq!(fixture.windows_showing(&child).len(), 1);
    let active = fixture.cx.read(|cx| {
        silvestris::window_controller::window_menu(cx)
            .into_iter()
            .find(|item| item.active)
            .map(|item| item.id)
    });
    assert_eq!(active, Some(child_id), "the existing window came forward");
}

#[test]
fn the_open_folders_checkbox_saves_the_preference() {
    let mut fixture = Fixture::new("open-folders-checkbox");
    let app = fixture.app.clone();
    fixture.cx.update(|cx| {
        app.preferences
            .update(cx, |preferences, cx| {
                preferences.set(
                    "last_preferences_pane",
                    |value| value.last_preferences_pane = Some("general".into()),
                    cx,
                )
            })
            .expect("preference saves");
    });
    fixture.dispatch(crate::commands::PREFERENCES);
    let mut cx = VisualTestContext::from_window(fixture.cx.windows()[1], &fixture.cx);
    cx.run_until_parked();
    settle(&mut cx);
    let checkbox = cx
        .debug_bounds("pref-open-folders-in-new-window")
        .expect("the checkbox");
    cx.simulate_click(checkbox.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(fixture
        .cx
        .update(|cx| app.preferences.read(cx).value().open_folders_in_new_window));
}

#[cfg(unix)]
#[test]
fn a_non_utf8_folder_is_recognized_as_already_open() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let mut fixture = Fixture::new("open-non-utf8");
    fixture.set_preference("open_folders_in_new_window", |value| {
        value.open_folders_in_new_window = true;
    });
    let folder = fixture.root.join(OsStr::from_bytes(b"not-utf8-\xFF"));
    fs::create_dir_all(&folder).expect("non-UTF-8 fixture folder");
    let app = fixture.app.clone();
    let first = fixture
        .cx
        .update(|cx| keeper_window::open(&app, &folder, cx))
        .expect("the non-UTF-8 folder opens");
    let windows = fixture.cx.windows().len();
    let second = fixture
        .cx
        .update(|cx| keeper_window::open_folder(&app, &folder, None, cx))
        .expect("the non-UTF-8 folder is found");
    assert_eq!(second, first, "the existing window is reused");
    assert_eq!(fixture.cx.windows().len(), windows, "no duplicate window");
}

#[test]
fn the_most_recently_activated_window_of_a_folder_comes_forward() {
    let mut fixture = Fixture::new("open-tie-break");
    let child = fixture.root.join("child");
    let app = fixture.app.clone();
    let first = fixture
        .cx
        .update(|cx| keeper_window::open(&app, &child, cx))
        .expect("the folder opens");
    let second = fixture
        .cx
        .update(|cx| keeper_window::open(&app, &child, cx))
        .expect("the folder opens again");
    assert_ne!(first, second);

    fixture
        .cx
        .update(|cx| silvestris::window_controller::activate(first, cx));
    fixture.draw();
    let active = fixture.cx.read(|cx| {
        silvestris::window_controller::window_menu(cx)
            .into_iter()
            .find(|item| item.active)
            .map(|item| item.id)
    });
    assert_eq!(active, Some(first), "the first window is active");

    let windows = fixture.cx.windows().len();
    let chosen = fixture
        .cx
        .update(|cx| keeper_window::open_folder(&app, &child, None, cx))
        .expect("the folder is found");
    assert_eq!(chosen, first, "the most recently activated window wins");
    assert_eq!(fixture.cx.windows().len(), windows, "no new window");
}

#[test]
fn no_two_commands_share_a_shortcut() {
    let mut fixture = Fixture::new("clashes");
    let clashes = fixture.read(|window, cx| {
        let registry = window.browser().registry.read(cx);
        let mut seen = std::collections::BTreeMap::<String, Vec<String>>::new();
        for descriptor in registry.descriptors().iter() {
            if let Some(shortcut) = &descriptor.shortcut {
                let id = descriptor.id.as_str().to_string();
                seen.entry(shortcut.to_string()).or_default().push(id);
            }
        }
        seen.retain(|_, ids| ids.len() > 1);
        seen
    });
    assert!(clashes.is_empty(), "{clashes:?}");
}

#[test]
fn the_edit_menu_lists_focus_search() {
    let mut fixture = Fixture::new("edit-menu-focus-search");
    let focus_search = CommandId::new(crate::commands::FOCUS_SEARCH);
    let edit_entries = |fixture: &mut Fixture| -> Vec<MenuEntry> {
        fixture.read(|window, cx| {
            let models = crate::menus::finder_models(&window.browser().registry, cx);
            models
                .into_iter()
                .find(|menu| menu.label == "Edit")
                .expect("an Edit menu")
                .entries
        })
    };

    let entries = edit_entries(&mut fixture);
    assert!(
        entries.contains(&MenuEntry::Command(focus_search.clone())),
        "{entries:?}"
    );

    fixture.update(|window, cx| {
        window
            .browser()
            .registry
            .update(cx, |registry, cx| registry.remove(&focus_search, cx));
    });
    let entries = edit_entries(&mut fixture);
    assert!(
        !entries.contains(&MenuEntry::Command(focus_search)),
        "{entries:?}"
    );
    assert!(
        !matches!(entries.last(), Some(MenuEntry::Separator)),
        "the separator before Focus Search is left dangling: {entries:?}"
    );
}

#[test]
fn rename_copy_and_paste_change_the_folder() {
    use silvestris::file_browser::commands;
    let mut fixture = Fixture::new("edit");
    let root = fixture.root.clone();
    fixture.click("segment-view-list");
    fixture.select(root.join("note.txt"));
    fixture.dispatch(commands::RENAME);
    fixture.type_over("renamed.txt");
    fixture.keys("enter");
    fixture.wait_for(|root| root.join("renamed.txt").exists());

    fixture.until("the renamed row", |fixture| {
        fixture.select(fixture.root.join("renamed.txt"));
        fixture.selection() == ["renamed.txt"]
    });
    fixture.dispatch(commands::COPY);
    fixture.navigate(&root.join("child"));
    fixture.dispatch(commands::PASTE);
    fixture.wait_for(|root| root.join("child").join("renamed.txt").exists());
}

#[test]
fn the_hidden_files_checkbox_saves_the_preference() {
    let mut fixture = Fixture::new("hidden");
    let app = fixture.app.clone();
    fixture.cx.update(|cx| {
        app.preferences.update(cx, |preferences, cx| {
            preferences
                .set(
                    "last_preferences_pane",
                    |value| value.last_preferences_pane = Some("advanced".into()),
                    cx,
                )
                .expect("preference saves");
        });
    });
    fixture.dispatch(crate::commands::PREFERENCES);
    let mut cx = VisualTestContext::from_window(fixture.cx.windows()[1], &fixture.cx);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let checkbox = cx.debug_bounds("pref-show-hidden").expect("the checkbox");
    cx.simulate_click(checkbox.center(), Modifiers::default());
    cx.run_until_parked();
    assert!(fixture
        .cx
        .update(|cx| app.preferences.read(cx).value().show_hidden));
}

#[test]
fn preferences_reopen_on_the_last_pane() {
    let mut fixture = Fixture::new("prefs-last-pane");
    fixture.dispatch(crate::commands::PREFERENCES);
    let main: AnyWindowHandle = *fixture.window;
    let preferences = fixture
        .cx
        .windows()
        .into_iter()
        .find(|window| *window != main)
        .expect("a preferences window");
    let mut cx = VisualTestContext::from_window(preferences, &fixture.cx);
    cx.run_until_parked();
    settle(&mut cx);
    assert!(
        cx.debug_bounds("pref-show-sidebar").is_none(),
        "the Sidebar pane is not shown before it is chosen"
    );
    let cell = cx
        .debug_bounds("preference-pane-sidebar")
        .expect("the Sidebar pane cell");
    cx.simulate_click(cell.center(), Modifiers::default());
    cx.run_until_parked();
    settle(&mut cx);
    assert!(
        cx.debug_bounds("pref-show-sidebar").is_some(),
        "the Sidebar pane is selected"
    );

    preferences
        .update(&mut fixture.cx, |_, window, _| window.remove_window())
        .expect("the preferences window closes");

    fixture.dispatch(crate::commands::PREFERENCES);
    let preferences = fixture
        .cx
        .windows()
        .into_iter()
        .find(|window| *window != main)
        .expect("a reopened preferences window");
    let mut cx = VisualTestContext::from_window(preferences, &fixture.cx);
    cx.run_until_parked();
    settle(&mut cx);
    assert!(
        cx.debug_bounds("pref-show-sidebar").is_some(),
        "Preferences reopens on the Sidebar pane"
    );
}
