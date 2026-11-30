//! The Go to Folder sheet: Silvestris's location editor with Cancel and Go,
//! laid out as in the Finder.

use gpui::div;
use gpui::px;
use gpui::AnyWindowHandle;
use gpui::App;
use gpui::AppContext;
use gpui::Context;
use gpui::Entity;
use gpui::FocusHandle;
use gpui::IntoElement;
use gpui::ParentElement;
use gpui::Render;
use gpui::SharedString;
use gpui::Styled;
use gpui::Subscription;
use gpui::Window;
use silvestris::file_browser::LocationEntry;
use silvestris::file_browser::LocationEntryEvent;
use silvestris::modal::ModalResult;
use silvestris::modal::ModalScope;
use silvestris::modal::ModalSession;
use silvestris::sheet;
use silvestris::sheet::Sheet;
use silvestris_controls::button::Button;
use silvestris_controls::path_control::LocationEditorEvent;

/// Width of the sheet: the editor's 320 px plus 20 px margins.
const WIDTH: f32 = 360.0;

/// The content of one presented sheet.
struct GoToFolder {
    entry: Entity<LocationEntry>,
    session: Entity<ModalSession>,
    cancel: FocusHandle,
    go: FocusHandle,
    /// Why the last path was refused.
    message: Option<SharedString>,
    _subscription: Subscription,
}

impl GoToFolder {
    fn entry_event(
        &mut self,
        event: &LocationEntryEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            // The browser navigates; the sheet only has to leave.
            LocationEntryEvent::Resolved(_) => self.close(ModalResult::Accepted, window, cx),
            LocationEntryEvent::Cancelled => self.close(ModalResult::Rejected, window, cx),
            LocationEntryEvent::Rejected(error) => {
                self.message = Some(error.to_string().into());
                self.redraw(window, cx);
            }
            LocationEntryEvent::Edited => {
                if self.message.take().is_some() {
                    self.redraw(window, cx);
                }
            }
            // A new event is ignored until it is given a meaning here.
            _ => {}
        }
    }

    fn redraw(&self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        window.refresh();
    }

    fn close(&mut self, result: ModalResult, window: &mut Window, cx: &mut Context<Self>) {
        self.entry.update(cx, |entry, cx| entry.finish(window, cx));
        sheet::dismiss(self.session.clone(), result, window, cx);
    }
}

impl Render for GoToFolder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = self.entry.read(cx).editor();
        let submit = editor.clone();
        let this = cx.weak_entity();
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(20.))
            .child("Go to the folder:")
            .child(editor)
            .children(self.message.clone())
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(12.))
                    .child(
                        Button::new("go-to-folder-cancel", "Cancel")
                            .cancel_button(true)
                            .focus_handle(self.cancel.clone())
                            .on_click(move |_, window, cx| {
                                // Failure means the sheet is already gone.
                                let _ = this.update(cx, |this, cx| {
                                    this.close(ModalResult::Rejected, window, cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("go-to-folder-go", "Go")
                            .default_button(true)
                            .focus_handle(self.go.clone())
                            .on_click(move |_, _, cx| {
                                submit.update(cx, |editor, cx| {
                                    let text = editor.text(cx);
                                    cx.emit(LocationEditorEvent::Submitted(text));
                                });
                            }),
                    ),
            )
    }
}

/// Show the sheet over `owner`. Does nothing when that window already has a
/// sheet.
pub fn present(entry: &Entity<LocationEntry>, window: &mut Window, cx: &mut App) {
    let owner: AnyWindowHandle = window.window_handle();
    let editor_focus = entry.read(cx).editor().read(cx).focus_handle(cx);
    let cancel = cx.focus_handle().tab_stop(true);
    let go = cx.focus_handle().tab_stop(true);
    let stops = vec![editor_focus, cancel.clone(), go.clone()];
    let session = cx.new(|_| ModalSession::new(ModalScope::Document).with_focus_stops(stops));
    let content = cx.new(|cx| GoToFolder {
        entry: entry.clone(),
        session: session.clone(),
        cancel,
        go,
        message: None,
        _subscription: cx.subscribe_in(
            entry,
            window,
            |this: &mut GoToFolder, _, event, window, cx| {
                this.entry_event(event, window, cx);
            },
        ),
    });
    let sheet = Sheet::new(
        "Go to Folder",
        WIDTH,
        session,
        move |_, _| content.clone().into_any_element(),
        cx,
    );
    if sheet::present(owner, sheet, cx) {
        entry.update(cx, |entry, cx| entry.begin(window, cx));
    }
}
