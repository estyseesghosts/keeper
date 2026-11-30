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
use silvestris::file_browser::SearchHit;
use silvestris_controls::path_control::LocationId;
use silvestris_controls::text_field::TextField;

use crate::app::KeeperApp;
use crate::browser::KeeperBrowser;

/// Toolbar search state for one window.
pub struct KeeperSearch {
    pub view: Entity<FileSearchView>,
    pub field: Entity<TextField>,
    pub searching: bool,
    app: Rc<KeeperApp>,
    browser_model: Entity<silvestris::file_browser::FileBrowserModel>,
    browser_view: Entity<silvestris::file_browser::FileBrowserView>,
}

impl KeeperSearch {
    /// Create the search field and search view, but do not start searching.
    pub fn new(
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
    pub fn start_search(&mut self, text: &str, cx: &mut App) {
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

    /// Stop searching and restore the browser view.
    pub fn stop_search(&mut self) {
        self.searching = false;
    }

    /// The search field entity for the toolbar.
    #[must_use]
    pub fn field(&self) -> Entity<TextField> {
        self.field.clone()
    }

    /// The search view entity for the body.
    #[must_use]
    pub fn view(&self) -> Entity<FileSearchView> {
        self.view.clone()
    }

    /// Route `FileSearchViewEvent`s. `Reveal` navigates the normal browser
    /// to the hit's parent and selects the hit; `Missing` reports that the
    /// item is gone. A fallback arm covers `#[non_exhaustive]` events.
    pub fn route_event(&mut self, event: &FileSearchViewEvent, cx: &mut App) {
        match event {
            FileSearchViewEvent::Reveal(hit) => {
                let Some(parent) = self.app.provider.location_for(&hit.parent) else {
                    return;
                };
                let model = self.browser_model.clone();
                model.update(cx, |model, cx| {
                    model.navigate(LocationId::from(parent), cx);
                });
                // After the listing arrives, select the revealed item.
                let view = self.browser_view.clone();
                view.update(cx, |view, cx| {
                    view.restore_position(Some(hit.path.clone()), None, cx);
                });
                self.searching = false;
            }
            FileSearchViewEvent::Missing(hit) => {
                eprintln!("keeper: search result is gone: {}", hit.path.display());
                self.searching = false;
            }
            _ => {}
        }
    }

    /// Whether the body is currently showing search results.
    #[must_use]
    pub fn is_searching(&self) -> bool {
        self.searching
    }
}
