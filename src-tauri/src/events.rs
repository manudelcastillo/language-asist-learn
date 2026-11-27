//! Puente de eventos de la fachada hacia la webview.

use std::sync::OnceLock;

use learn_core::ops::{AppEvent, EventSink};
use tauri::{AppHandle, Emitter};

/// Nombre del evento que recibe la webview.
pub const APP_EVENT: &str = "app-event";

/// Emite cada `AppEvent` a todas las ventanas. El `AppHandle` no existe hasta
/// `setup`; antes de eso, los eventos se descartan.
#[derive(Default)]
pub struct TauriSink {
    handle: OnceLock<AppHandle>,
}

impl TauriSink {
    pub fn set_handle(&self, handle: AppHandle) {
        let _ = self.handle.set(handle);
    }
}

impl EventSink for TauriSink {
    /// Se llama desde tareas en segundo plano: nunca entra en pánico; si no
    /// hay handle o el envío falla, el evento se descarta.
    fn emit(&self, event: AppEvent) {
        if let Some(handle) = self.handle.get() {
            let _ = handle.emit(APP_EVENT, event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_event_name_is_stable() {
        assert_eq!(APP_EVENT, "app-event");
    }

    #[test]
    fn emit_before_handle_is_dropped_without_panic() {
        TauriSink::default().emit(AppEvent::SectionDelta {
            operation_id: uuid::Uuid::new_v4(),
            section_id: uuid::Uuid::new_v4(),
            delta: "texto".into(),
        });
    }
}
