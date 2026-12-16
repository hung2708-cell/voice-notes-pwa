use chrono::Local;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub content: String,
    pub created_at: String,
    pub updated_at: String,
}

impl Note {
    /// Creates a new note with a timestamped Vietnamese default title.
    pub fn new(id: String) -> Self {
        let now = Local::now();
        let formatted_title = now.format("Ghi chú %d/%m/%Y %H:%M").to_string();
        let iso = now.to_rfc3339();
        Self {
            id,
            title: formatted_title,
            content: String::new(),
            created_at: iso.clone(),
            updated_at: iso,
        }
    }

    /// Formats `updated_at` into a short readable string for the drawer.
    pub fn short_date(&self) -> String {
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&self.updated_at) {
            dt.with_timezone(&Local).format("%d/%m %H:%M").to_string()
        } else {
            String::from("Vừa xong")
        }
    }

    /// Returns a brief preview snippet for the notes drawer.
    pub fn preview(&self) -> String {
        let trimmed = self.content.trim();
        if trimmed.is_empty() {
            return String::from("Chưa có nội dung...");
        }
        let mut chars = trimmed.chars();
        let snippet: String = chars.by_ref().take(65).collect();
        if chars.next().is_some() {
            format!("{}…", snippet)
        } else {
            snippet
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppState {
    pub notes: Vec<Note>,
    pub active_note_id: String,
    pub theme: ThemeMode,
}

impl Default for AppState {
    fn default() -> Self {
        let first_id = generate_note_id();
        let first_note = Note::new(first_id.clone());
        Self {
            notes: vec![first_note],
            active_note_id: first_id,
            theme: ThemeMode::Light,
        }
    }
}

impl AppState {
    pub fn active_note(&self) -> Option<&Note> {
        self.notes
            .iter()
            .find(|n| n.id == self.active_note_id)
            .or_else(|| self.notes.first())
    }

    pub fn active_note_mut(&mut self) -> Option<&mut Note> {
        let target_id = self.active_note_id.clone();
        if let Some(pos) = self.notes.iter().position(|n| n.id == target_id) {
            self.notes.get_mut(pos)
        } else {
            self.notes.first_mut()
        }
    }

    pub fn create_note(&mut self) -> &Note {
        let id = generate_note_id();
        let note = Note::new(id.clone());
        self.notes.insert(0, note);
        self.active_note_id = id;
        self.notes.first().unwrap()
    }

    pub fn select_note(&mut self, id: &str) -> bool {
        if self.notes.iter().any(|n| n.id == id) {
            self.active_note_id = id.to_string();
            true
        } else {
            false
        }
    }

    pub fn delete_note(&mut self, id: &str) {
        self.notes.retain(|n| n.id != id);
        if self.notes.is_empty() {
            let fallback = Note::new(generate_note_id());
            self.active_note_id = fallback.id.clone();
            self.notes.push(fallback);
        } else if self.active_note_id == id {
            self.active_note_id = self.notes[0].id.clone();
        }
    }

    pub fn update_active_title(&mut self, title: String) {
        let now = Local::now().to_rfc3339();
        if let Some(note) = self.active_note_mut() {
            note.title = title;
            note.updated_at = now;
        }
    }

    pub fn update_active_content(&mut self, content: String) {
        let now = Local::now().to_rfc3339();
        if let Some(note) = self.active_note_mut() {
            note.content = content;
            note.updated_at = now;
        }
    }

    pub fn toggle_theme(&mut self) -> ThemeMode {
        self.theme = match self.theme {
            ThemeMode::Light => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::Light,
        };
        self.theme
    }
}

pub fn generate_note_id() -> String {
    let millis = Local::now().timestamp_millis();
    let rand_part = (js_sys::Math::random() * 100_000.0) as u32;
    format!("note-{}-{}", millis, rand_part)
}
