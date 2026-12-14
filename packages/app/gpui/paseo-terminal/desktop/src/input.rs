//! The focusable input half of the terminal: GPUI key events and IME text become the
//! `onTerminalInput` / `onTerminalKey` events the Android input view already sends.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    canvas, div, App, AppContext, Bounds, ClipboardItem, Context, ElementInputHandler, Entity, EntityInputHandler,
    FocusHandle, InputHandler, InteractiveElement, IntoElement, ParentElement, Pixels, Styled, Subscription,
    TextInputConfiguration, UTF16Selection, Window,
};

use crate::keys::{encode, KeyAction, Mods};
use crate::{OnFocusChange, OnTerminalInput, OnTerminalCopy, OnTerminalKey, OnTerminalPaste, PaseoTerminalInputEventSender};

/// Where a painter and its input meet: both sit at the same window origin, so that origin is the key.
/// The painter draws the composition at its cursor, and the IME places its candidate window there.
pub type OriginKey = (i32, i32);

#[derive(Default)]
struct Registry {
    cursors: HashMap<OriginKey, Bounds<Pixels>>,
    marked: Option<(OriginKey, String)>,
}

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::new(Registry::default());
}

pub fn origin_key(bounds: &Bounds<Pixels>) -> OriginKey {
    (f32::from(bounds.origin.x).round() as i32, f32::from(bounds.origin.y).round() as i32)
}

pub fn publish_cursor(origin: OriginKey, rect: Option<Bounds<Pixels>>) {
    REGISTRY.with(|r| {
        let mut r = r.borrow_mut();
        match rect {
            Some(rect) => r.cursors.insert(origin, rect),
            None => r.cursors.remove(&origin),
        };
    });
}

fn store_marked(origin: OriginKey, text: &str) {
    if text.is_empty() {
        clear_marked(origin);
    } else {
        REGISTRY.with(|r| r.borrow_mut().marked = Some((origin, text.to_owned())));
    }
}

fn clear_marked(origin: OriginKey) {
    REGISTRY.with(|r| {
        let mut r = r.borrow_mut();
        if r.marked.as_ref().is_some_and(|(key, _)| *key == origin) {
            r.marked = None;
        }
    });
}

pub fn marked_text(origin: OriginKey) -> Option<String> {
    REGISTRY.with(|r| r.borrow().marked.as_ref().filter(|(key, _)| *key == origin).map(|(_, text)| text.clone()))
}

/// IME state. `marked` is text still being composed; it is sent only when the IME commits it.
pub struct Ime {
    events: PaseoTerminalInputEventSender,
    marked: String,
    origin: OriginKey,
}

impl Drop for Ime {
    fn drop(&mut self) {
        clear_marked(self.origin);
    }
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

impl Ime {
    fn set_marked(&mut self, text: &str, window: &mut Window) {
        self.marked = text.to_owned();
        store_marked(self.origin, text);
        window.refresh();
    }

    fn commit(&mut self, text: &str, window: &mut Window) {
        self.set_marked("", window);
        if text.is_empty() {
            return;
        }
        self.events.terminal_input(OnTerminalInput { data: text.replace("\r\n", "\r").replace('\n', "\r") });
    }
}

impl EntityInputHandler for Ime {
    fn text_for_range(&mut self, _range: Range<usize>, adjusted: &mut Option<Range<usize>>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<String> {
        *adjusted = Some(0..utf16_len(&self.marked));
        Some(self.marked.clone())
    }

    fn selected_text_range(&mut self, _ignore: bool, _w: &mut Window, _cx: &mut Context<Self>) -> Option<UTF16Selection> {
        let end = utf16_len(&self.marked);
        Some(UTF16Selection { range: end..end, reversed: false })
    }

    fn marked_text_range(&self, _w: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..utf16_len(&self.marked))
    }

    fn unmark_text(&mut self, w: &mut Window, _cx: &mut Context<Self>) {
        self.set_marked("", w);
    }

    fn replace_text_in_range(&mut self, _range: Option<Range<usize>>, text: &str, w: &mut Window, _cx: &mut Context<Self>) {
        self.commit(text, w);
    }

    fn replace_and_mark_text_in_range(&mut self, _range: Option<Range<usize>>, new_text: &str, _sel: Option<Range<usize>>, w: &mut Window, _cx: &mut Context<Self>) {
        self.set_marked(new_text, w);
    }

    fn bounds_for_range(&mut self, _range: Range<usize>, element_bounds: Bounds<Pixels>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let cursor = REGISTRY.with(|r| r.borrow().cursors.get(&origin_key(&element_bounds)).copied());
        Some(cursor.unwrap_or(element_bounds))
    }

    fn character_index_for_point(&mut self, _point: gpui::Point<Pixels>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        Some(0)
    }
}

/// The element handler with two changes the terminal needs: a held printable key repeats instead
/// of opening the accent picker, and option stays a Meta key while a CJK input source is active.
struct TerminalInputHandler(ElementInputHandler<Ime>);

impl InputHandler for TerminalInputHandler {
    fn selected_text_range(&mut self, ignore: bool, w: &mut Window, cx: &mut App) -> Option<UTF16Selection> {
        self.0.selected_text_range(ignore, w, cx)
    }
    fn marked_text_range(&mut self, w: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.0.marked_text_range(w, cx)
    }
    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, w: &mut Window, cx: &mut App) -> Option<String> {
        self.0.text_for_range(range, adjusted, w, cx)
    }
    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, w: &mut Window, cx: &mut App) {
        self.0.replace_text_in_range(range, text, w, cx)
    }
    fn replace_and_mark_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, sel: Option<Range<usize>>, w: &mut Window, cx: &mut App) {
        self.0.replace_and_mark_text_in_range(range, text, sel, w, cx)
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut App) {
        self.0.unmark_text(w, cx)
    }
    fn paste(&mut self, item: ClipboardItem, w: &mut Window, cx: &mut App) {
        self.0.paste(item, w, cx)
    }
    fn bounds_for_range(&mut self, range: Range<usize>, w: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        self.0.bounds_for_range(range, w, cx)
    }
    fn selection_bounds_for_range(&mut self, range: Range<usize>, w: &mut Window, cx: &mut App) -> Vec<Bounds<Pixels>> {
        self.0.selection_bounds_for_range(range, w, cx)
    }
    fn character_index_for_point(&mut self, point: gpui::Point<Pixels>, w: &mut Window, cx: &mut App) -> Option<usize> {
        self.0.character_index_for_point(point, w, cx)
    }
    fn set_selected_text_range(&mut self, range: Range<usize>, w: &mut Window, cx: &mut App) {
        self.0.set_selected_text_range(range, w, cx)
    }
    fn element_bounds(&mut self, w: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        self.0.element_bounds(w, cx)
    }
    fn text_length_utf16(&mut self, w: &mut Window, cx: &mut App) -> Option<usize> {
        self.0.text_length_utf16(w, cx)
    }
    fn accepts_text_input(&mut self, w: &mut Window, cx: &mut App) -> bool {
        self.0.accepts_text_input(w, cx)
    }
    fn text_input_editable_range(&mut self, w: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.0.text_input_editable_range(w, cx)
    }
    fn text_input_configuration(&mut self, w: &mut Window, cx: &mut App) -> TextInputConfiguration {
        self.0.text_input_configuration(w, cx)
    }
    fn apple_press_and_hold_enabled(&mut self) -> bool {
        false
    }
    fn prefers_ime_for_printable_keys(&mut self, w: &mut Window, cx: &mut App) -> bool {
        !w.modifiers().alt && self.0.prefers_ime_for_printable_keys(w, cx)
    }
}

pub struct Focus {
    pub handle: FocusHandle,
    pub ime: Entity<Ime>,
    _subscriptions: Vec<Subscription>,
}

pub type Shared = Rc<RefCell<Option<Focus>>>;

fn paste_clipboard(events: &PaseoTerminalInputEventSender, cx: &mut App) {
    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
        events.terminal_paste(OnTerminalPaste { text });
    }
}

pub fn ensure(shared: &Shared, events: &PaseoTerminalInputEventSender, window: &mut Window, cx: &mut App) -> (FocusHandle, Entity<Ime>) {
    if let Some(focus) = shared.borrow().as_ref() {
        return (focus.handle.clone(), focus.ime.clone());
    }
    let handle = cx.focus_handle();
    let ime = cx.new(|_| Ime { events: events.clone(), marked: String::new(), origin: (0, 0) });
    let on_in = events.clone();
    let on_out = events.clone();
    let paste_handle = handle.clone();
    let paste_events = events.clone();
    let out_ime = ime.clone();
    // An interceptor, not a key handler: the app menu owns cmd+v and cmd+c and consumes them before key dispatch.
    let paste = cx.intercept_keystrokes(move |event, window, cx| {
        let stroke = &event.keystroke;
        if !stroke.modifiers.platform || !paste_handle.is_focused(window) {
            return;
        }
        if stroke.key == "v" {
            paste_clipboard(&paste_events, cx);
        } else if stroke.key == "c" {
            paste_events.terminal_copy(OnTerminalCopy { requested: true });
        }
    });
    let subscriptions = vec![
        paste,
        window.on_focus_in(&handle, cx, move |_, _| on_in.focus_change(OnFocusChange { focused: true })),
        window.on_focus_out(&handle, cx, move |_, window, cx| {
            out_ime.update(cx, |ime, _| ime.set_marked("", window));
            on_out.focus_change(OnFocusChange { focused: false });
        }),
    ];
    *shared.borrow_mut() = Some(Focus { handle: handle.clone(), ime: ime.clone(), _subscriptions: subscriptions });
    (handle, ime)
}

pub fn element(
    shared: &Shared,
    events: &PaseoTerminalInputEventSender,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let (handle, ime) = ensure(shared, events, window, cx);
    let key_events = events.clone();
    let paint_handle = handle.clone();
    div()
        .size_full()
        .track_focus(&handle)
        .on_key_down(move |event, _window, cx| {
            let stroke = &event.keystroke;
            let mods = Mods { ctrl: stroke.modifiers.control, alt: stroke.modifiers.alt, shift: stroke.modifiers.shift, platform: stroke.modifiers.platform };
            // The app menu owns cmd+c and cmd+v on macOS, where the interceptor handles them.
            match encode(&stroke.key, mods, !cfg!(target_os = "macos")) {
                KeyAction::Key(key) => {
                    key_events.terminal_key(OnTerminalKey { key, ctrl: mods.ctrl, shift: mods.shift, alt: mods.alt, meta: mods.platform });
                    cx.stop_propagation();
                }
                KeyAction::Copy => {
                    key_events.terminal_copy(OnTerminalCopy { requested: true });
                    cx.stop_propagation();
                }
                KeyAction::Paste => {
                    paste_clipboard(&key_events, cx);
                    cx.stop_propagation();
                }
                KeyAction::Ignore => {}
            }
        })
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    let origin = origin_key(&bounds);
                    ime.update(cx, |ime, _| ime.origin = origin);
                    window.handle_input(&paint_handle, TerminalInputHandler(ElementInputHandler::new(bounds, ime.clone())), cx);
                },
            )
            .size_full(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composition_shows_only_at_its_own_terminal_and_clears() {
        store_marked((10, 20), "にほ");
        assert_eq!(marked_text((10, 20)).as_deref(), Some("にほ"));
        assert_eq!(marked_text((300, 20)), None);
        // Another terminal's focus-out or drop must not wipe this one's composition.
        clear_marked((300, 20));
        assert_eq!(marked_text((10, 20)).as_deref(), Some("にほ"));
        clear_marked((10, 20));
        assert_eq!(marked_text((10, 20)), None);
        store_marked((10, 20), "a");
        store_marked((10, 20), "");
        assert_eq!(marked_text((10, 20)), None);
    }
}
