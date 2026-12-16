use crate::models::AppState;

const STORAGE_KEY: &str = "voice_notes_pwa_state_v1";

fn get_local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// Loads application state from `localStorage`, returning a clean default if absent or invalid.
pub fn load_state() -> AppState {
    let Some(storage) = get_local_storage() else {
        return AppState::default();
    };

    let Ok(Some(raw)) = storage.get_item(STORAGE_KEY) else {
        return AppState::default();
    };

    match serde_json::from_str::<AppState>(&raw) {
        Ok(mut state) => {
            if state.notes.is_empty() {
                return AppState::default();
            }
            if state.active_note().is_none() {
                state.active_note_id = state.notes[0].id.clone();
            }
            state
        }
        Err(_) => AppState::default(),
    }
}

/// Persists application state to `localStorage`.
pub fn save_state(state: &AppState) {
    let Some(storage) = get_local_storage() else {
        return;
    };
    if let Ok(serialized) = serde_json::to_string(state) {
        let _ = storage.set_item(STORAGE_KEY, &serialized);
    }
}
