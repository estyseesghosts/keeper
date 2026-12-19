//! Toolbar search backed by `FileSearchView`.
//!
//! The toolbar search field drives a real file search; it is not a local
//! name filter. When the query is nonempty, the body switches from
//! `FileBrowserView` to `FileSearchView`; when cleared, the browser view is
//! restored without recreating its model or losing its state.

use std::rc::Rc;

use gpui::App;
use gpui::AppContext;
use gpui::Entity;
use gpui::Window;
use silvestris::file_browser::FileProvider;
use silvestris::file_browser::FileSearchView;
use silvestris::file_browser::FileSearchViewEvent;
use silvestris_controls::path_control::LocationId;
use silvestris_controls::text_field::TextField;

use crate::app::KeeperApp;
use crate::browser::opens_folders_in_new_window;
use crate::browser::KeeperBrowser;
use crate::keeper_window;

/// Toolbar search state for one window.
pub(crate) struct KeeperSearch {
    pub view: Entity<FileSearchView>,
    pub field: Entity<TextField>,
    pub searching: bool,
    app: Rc<KeeperApp>,
    browser_model: Entity<silvestris::file_browser::FileBrowserModel>,
    browser_view: Entity<silvestris::file_browser::FileBrowserView>,
}

impl KeeperSearch {
    /// Create the search field and search view, but do not start searching.
    pub(crate) fn new(
        app: &Rc<KeeperApp>,
        browser: &KeeperBrowser,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Self> {
        let view = cx.new(|cx| {
            FileSearchView::new(app.provider.clone(), cx)
                .expect("the provider has a search backend")
        });
        let field = cx.new(|cx| {
            let mut field = TextField::new(window, cx);
            field.set_placeholder("Search", cx);
            field
        });
        Some(Self {
            view,
            field,
            searching: false,
            app: app.clone(),
            browser_model: browser.model.clone(),
            browser_view: browser.view.clone(),
        })
    }

    /// Start a search for `text` under the browser's current location.
    pub(crate) fn start_search(&mut self, text: &str, cx: &mut App) {
        let Some(path) = self
            .app
            .provider
            .resolve(self.browser_model.read(cx).location())
        else {
            return;
        };
        self.view.update(cx, |view, cx| {
            view.set_query(path, text, cx);
        });
        self.searching = true;
    }

    /// Cancel any running search, clear its results and show the browser.
    pub(crate) fn stop_search(&mut self, cx: &mut App) {
        let search = self.view.read(cx).search().clone();
        search.update(cx, |search, cx| search.cancel(cx));
        self.searching = false;
    }

    /// Leave search mode: empty the field and stop the search.
    pub(crate) fn leave(&mut self, cx: &mut App) {
        self.field.update(cx, |field, cx| {
            if !field.text().is_empty() {
                field.set_text("", cx);
            }
        });
        self.stop_search(cx);
    }

    /// The search field entity for the toolbar.
    #[must_use]
    pub(crate) fn field(&self) -> Entity<TextField> {
        self.field.clone()
    }

    /// The search view entity for the body.
    #[must_use]
    pub(crate) fn view(&self) -> Entity<FileSearchView> {
        self.view.clone()
    }

    /// Act on a chosen result. `Reveal` leaves search, shows the hit's folder
    /// and selects the hit. Returns a message when the hit cannot be shown.
    pub(crate) fn route_event(
        &mut self,
        event: &FileSearchViewEvent,
        cx: &mut App,
    ) -> Option<&'static str> {
        const GONE: &str = "That item is no longer available.";
        if !self.searching {
            return None;
        }
        let (FileSearchViewEvent::Reveal(hit) | FileSearchViewEvent::Missing(hit)) = event else {
            return None;
        };
        let search = self.view.read(cx).search().read(cx);
        if !search.hits().iter().any(|current| current.path == hit.path) {
            return None;
        }
        match event {
            FileSearchViewEvent::Reveal(hit) => {
                if opens_folders_in_new_window(&self.app, cx) {
                    return match keeper_window::open_folder(
                        &self.app,
                        &hit.parent,
                        Some(hit.path.clone()),
                        cx,
                    ) {
                        Ok(_) => None,
                        Err(error) => {
                            eprintln!("keeper: could not open the search result: {error}");
                            // Match the Missing event: a failed reveal leaves
                            // search rather than showing stale results.
                            self.leave(cx);
                            Some(GONE)
                        }
                    };
                }
                self.leave(cx);
                let Some(parent) = self.app.provider.location_for(&hit.parent) else {
                    return Some(GONE);
                };
                self.browser_model.update(cx, |model, cx| {
                    model.navigate(LocationId::from(parent), cx);
                });
                // The view selects the path once the listing arrives.
                self.browser_view.update(cx, |view, cx| {
                    view.restore_position(Some(hit.path.clone()), None, cx);
                });
                None
            }
            FileSearchViewEvent::Missing(hit) => {
                eprintln!("keeper: search result is gone: {}", hit.path.display());
                self.leave(cx);
                Some(GONE)
            }
            // A new event is ignored until it is given a meaning here.
            _ => None,
        }
    }

    /// Whether the body is currently showing search results.
    #[must_use]
    pub(crate) fn is_searching(&self) -> bool {
        self.searching
    }
}
