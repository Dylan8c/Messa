use messa_core::MessaCore;
use tauri::{AppHandle, Emitter, EventTarget};

use crate::window_chrome::MAIN_WINDOW;

pub(crate) fn after_read(app: &AppHandle, core: &MessaCore, email_id: String) {
    let app = app.clone();
    core.request_neighbor_prefetch(email_id, move |ids| {
        let _ = app.emit_to(
            EventTarget::webview_window(MAIN_WINDOW),
            "messa://inbox-bodies-cached",
            ids,
        );
    });
}
