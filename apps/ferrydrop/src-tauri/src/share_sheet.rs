//! Opens the share sheet of macOS, which includes the real AirDrop.

use std::{cell::RefCell, path::PathBuf};

use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSSharingServicePicker, NSView};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSRectEdge, NSSize, NSString, NSURL};
use tauri::WebviewWindow;

thread_local! {
    /// The sheet must exist as long as it is open.
    static OPEN: RefCell<Option<Retained<NSSharingServicePicker>>> = const { RefCell::new(None) };
}

/// What to share.
pub enum Content {
    /// Files and folders.
    Files(Vec<PathBuf>),
    /// Any text.
    Text(String),
    /// A web link. AirDrop accepts links, but no other texts.
    Link(String),
}

/// Opens the sheet in the middle of the window.
pub fn open(window: &WebviewWindow, content: Content) -> tauri::Result<()> {
    let target = window.clone();
    window.run_on_main_thread(move || {
        if let Err(error) = show(&target, &content) {
            tracing::warn!("cannot open the share sheet: {error}");
        }
    })
}

#[allow(
    unsafe_code,
    reason = "the interface of macOS cannot be used without it"
)]
fn show(window: &WebviewWindow, content: &Content) -> tauri::Result<()> {
    let Some(main_thread) = MainThreadMarker::new() else {
        return Ok(());
    };
    let view = window.ns_view()?.cast::<NSView>();
    // SAFETY: Tauri returns the view of an open window. It can only be closed on this thread, so it
    // exists until this function ends.
    let Some(view) = (unsafe { view.as_ref() }) else {
        return Ok(());
    };

    let items = NSArray::from_retained_slice(&items(content));
    // SAFETY: The list only holds links and strings, which are types that can be shared.
    let picker = unsafe { NSSharingServicePicker::initWithItems(main_thread.alloc(), &items) };
    let area = view.bounds();
    let middle = NSPoint::new(
        area.origin.x + area.size.width / 2.0,
        area.origin.y + area.size.height / 2.0,
    );
    picker.showRelativeToRect_ofView_preferredEdge(
        NSRect::new(middle, NSSize::new(1.0, 1.0)),
        view,
        NSRectEdge::MinY,
    );
    OPEN.set(Some(picker));
    Ok(())
}

fn items(content: &Content) -> Vec<Retained<AnyObject>> {
    match content {
        Content::Files(paths) => paths
            .iter()
            .map(|path| {
                let path = NSString::from_str(&path.to_string_lossy());
                NSURL::fileURLWithPath(&path).into_super().into_super()
            })
            .collect(),
        Content::Text(text) => vec![string(text)],
        Content::Link(link) => {
            let url = NSURL::URLWithString(&NSString::from_str(link));
            vec![url.map_or_else(|| string(link), |url| url.into_super().into_super())]
        }
    }
}

fn string(text: &str) -> Retained<AnyObject> {
    NSString::from_str(text).into_super().into_super()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_every_file() {
        let files = Content::Files(vec![PathBuf::from("/tmp/a b.txt"), PathBuf::from("/tmp/c")]);

        assert_eq!(items(&files).len(), 2);
        assert_eq!(items(&Content::Text("hello".to_owned())).len(), 1);
        assert_eq!(
            items(&Content::Link("https://example.com".to_owned())).len(),
            1
        );
    }
}
