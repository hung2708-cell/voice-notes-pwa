mod audio;
mod commands;
mod export;
mod models;
mod storage;

use audio::VadProcessor;
use js_sys::{Float32Array, Function, Object, Reflect};
use models::{AppState, ThemeMode};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlElement, HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement};

#[wasm_bindgen(start)]
pub fn main_js() -> Result<(), JsValue> {
    console_error_panic_hook::set_once();

    let window = web_sys::window().ok_or_else(|| JsValue::from_str("No global window"))?;
    let document = window.document().ok_or_else(|| JsValue::from_str("No document"))?;

    let state = Rc::new(RefCell::new(storage::load_state()));

    apply_theme(&document, state.borrow().theme);
    render_active_note(&document, &state.borrow());
    render_notes_list(&document, &state);
    set_status_badge(&document, "loading", "Đang chuẩn bị AI...");

    setup_event_listeners(&document, &state)?;
    init_stt_engine(&document, &state, None);

    Ok(())
}

fn get_el(document: &Document, id: &str) -> Option<Element> {
    document.get_element_by_id(id)
}

fn apply_theme(document: &Document, theme: ThemeMode) {
    if let Some(body) = document.body() {
        let class_list = body.class_list();
        match theme {
            ThemeMode::Dark => {
                let _ = class_list.add_1("dark-glass");
            }
            ThemeMode::Light => {
                let _ = class_list.remove_1("dark-glass");
            }
        }
    }
    if let Some(btn) = get_el(document, "theme-toggle") {
        let label = match theme {
            ThemeMode::Light => "Chuyển sang Dark Glass",
            ThemeMode::Dark => "Chuyển sang Light Glass",
        };
        let _ = btn.set_attribute("aria-label", label);
        let _ = btn.set_attribute("title", label);
    }
}

fn render_active_note(document: &Document, state: &AppState) {
    let Some(note) = state.active_note() else {
        return;
    };

    if let Some(title_el) = get_el(document, "note-title").and_then(|e| e.dyn_into::<HtmlInputElement>().ok()) {
        title_el.set_value(&note.title);
    }
    if let Some(editor_el) = get_el(document, "note-editor").and_then(|e| e.dyn_into::<HtmlTextAreaElement>().ok()) {
        editor_el.set_value(&note.content);
        update_word_count(document, &note.content);
    }
}

fn update_word_count(document: &Document, content: &str) {
    if let Some(el) = get_el(document, "word-count") {
        let words = content.split_whitespace().count();
        let chars = content.chars().count();
        el.set_text_content(Some(&format!("{} từ · {} ký tự", words, chars)));
    }
}

fn render_notes_list(document: &Document, state: &Rc<RefCell<AppState>>) {
    let Some(list_el) = get_el(document, "notes-list") else {
        return;
    };
    list_el.set_inner_html("");

    let state_ref = state.borrow();
    let active_id = state_ref.active_note_id.clone();

    for note in &state_ref.notes {
        let Ok(item) = document.create_element("div") else {
            continue;
        };
        let is_active = note.id == active_id;
        item.set_class_name(if is_active {
            "note-card active"
        } else {
            "note-card"
        });

        let Ok(info) = document.create_element("div") else {
            continue;
        };
        info.set_class_name("note-card-info");

        if let Ok(title_div) = document.create_element("div") {
            title_div.set_class_name("note-card-title");
            let display_title = if note.title.trim().is_empty() {
                "Ghi chú không tiêu đề"
            } else {
                note.title.trim()
            };
            title_div.set_text_content(Some(display_title));
            let _ = info.append_child(&title_div);
        }

        if let Ok(preview_div) = document.create_element("div") {
            preview_div.set_class_name("note-card-preview");
            preview_div.set_text_content(Some(&note.preview()));
            let _ = info.append_child(&preview_div);
        }

        if let Ok(meta_div) = document.create_element("div") {
            meta_div.set_class_name("note-card-meta");
            meta_div.set_text_content(Some(&note.short_date()));
            let _ = info.append_child(&meta_div);
        }

        let _ = item.append_child(&info);

        // Select note handler
        let note_id = note.id.clone();
        let state_clone = Rc::clone(state);
        let doc_clone = document.clone();
        let on_select = Closure::wrap(Box::new(move || {
            {
                let mut st = state_clone.borrow_mut();
                st.select_note(&note_id);
                storage::save_state(&st);
                render_active_note(&doc_clone, &st);
            }
            render_notes_list(&doc_clone, &state_clone);
            toggle_drawer(&doc_clone, false);
        }) as Box<dyn FnMut()>);
        let _ = info.add_event_listener_with_callback("click", on_select.as_ref().unchecked_ref());
        on_select.forget();

        // Delete button
        if let Ok(del_btn) = document.create_element("button") {
            del_btn.set_class_name("note-delete-btn");
            let _ = del_btn.set_attribute("type", "button");
            let _ = del_btn.set_attribute("aria-label", "Xóa ghi chú");
            let _ = del_btn.set_attribute("title", "Xóa ghi chú");
            del_btn.set_inner_html("&#x2715;");

            let note_id_del = note.id.clone();
            let state_clone_del = Rc::clone(state);
            let doc_clone_del = document.clone();
            let on_delete = Closure::wrap(Box::new(move |e: web_sys::MouseEvent| {
                e.stop_propagation();
                {
                    let mut st = state_clone_del.borrow_mut();
                    st.delete_note(&note_id_del);
                    storage::save_state(&st);
                    render_active_note(&doc_clone_del, &st);
                }
                render_notes_list(&doc_clone_del, &state_clone_del);
                show_toast(&doc_clone_del, "Đã xóa ghi chú");
            }) as Box<dyn FnMut(web_sys::MouseEvent)>);
            let _ = del_btn.add_event_listener_with_callback("click", on_delete.as_ref().unchecked_ref());
            on_delete.forget();

            let _ = item.append_child(&del_btn);
        }

        let _ = list_el.append_child(&item);
    }
}

fn toggle_drawer(document: &Document, open: bool) {
    if let Some(drawer) = get_el(document, "notes-drawer") {
        let _ = if open {
            drawer.class_list().add_1("open")
        } else {
            drawer.class_list().remove_1("open")
        };
    }
    if let Some(backdrop) = get_el(document, "drawer-backdrop") {
        let _ = if open {
            backdrop.class_list().add_1("open")
        } else {
            backdrop.class_list().remove_1("open")
        };
    }
}

fn toggle_export_menu(document: &Document, open: Option<bool>) {
    if let Some(menu) = get_el(document, "export-menu") {
        let is_open = menu.class_list().contains("open");
        let target = open.unwrap_or(!is_open);
        let _ = if target {
            menu.class_list().add_1("open")
        } else {
            menu.class_list().remove_1("open")
        };
    }
}

pub fn set_status_badge(document: &Document, mode: &str, text: &str) {
    if let Some(badge) = get_el(document, "status-badge") {
        let _ = badge.set_attribute("data-status", mode);
    }
    if let Some(label) = get_el(document, "status-text") {
        label.set_text_content(Some(text));
    }
}

pub fn show_toast(document: &Document, message: &str) {
    let Some(toast) = get_el(document, "toast") else {
        return;
    };
    toast.set_text_content(Some(message));
    let _ = toast.class_list().add_1("visible");

    let toast_clone = toast.clone();
    let hide_cb = Closure::wrap(Box::new(move || {
        let _ = toast_clone.class_list().remove_1("visible");
    }) as Box<dyn FnMut()>);

    if let Some(window) = web_sys::window() {
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
            hide_cb.as_ref().unchecked_ref(),
            2800,
        );
    }
    hide_cb.forget();
}

fn update_model_progress(document: &Document, percent: u32, loaded_mb: &str, total_mb: &str) {
    if let Some(wrap) = get_el(document, "model-progress-wrap") {
        if percent >= 100 {
            let _ = wrap.class_list().add_1("hidden");
        } else {
            let _ = wrap.class_list().remove_1("hidden");
        }
    }
    if let Some(bar) = get_el(document, "model-progress-bar").and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        let _ = bar.style().set_property("width", &format!("{}%", percent.min(100)));
    }
    if let Some(label) = get_el(document, "model-progress-label") {
        let text = if !loaded_mb.is_empty() && !total_mb.is_empty() {
            format!("{}% ({}/{}MB)", percent, loaded_mb, total_mb)
        } else {
            format!("{}%", percent)
        };
        label.set_text_content(Some(&text));
    }
}

fn insert_transcript_into_editor(
    document: &Document,
    state: &Rc<RefCell<AppState>>,
    raw_text: &str,
) {
    let Some(editor) = get_el(document, "note-editor").and_then(|e| e.dyn_into::<HtmlTextAreaElement>().ok()) else {
        return;
    };

    let current_val = editor.value();
    let chars: Vec<char> = current_val.chars().collect();

    // Use cursor position if focused/valid, otherwise append at end
    let start_idx = editor
        .selection_start()
        .ok()
        .flatten()
        .map(|i| (i as usize).min(chars.len()))
        .unwrap_or(chars.len());
    let end_idx = editor
        .selection_end()
        .ok()
        .flatten()
        .map(|i| (i as usize).min(chars.len()))
        .unwrap_or(start_idx);

    let before: String = chars[..start_idx].iter().collect();
    let after: String = chars[end_idx..].iter().collect();

    let processed = commands::process_transcript(raw_text, &before);
    if processed.is_empty() {
        return;
    }

    let new_content = format!("{}{}{}", before, processed, after);
    editor.set_value(&new_content);

    let new_cursor_pos = (before.chars().count() + processed.chars().count()) as u32;
    let _ = editor.set_selection_range(new_cursor_pos, new_cursor_pos);

    // Smoothly scroll to bottom when appending near the end
    if end_idx >= chars.len().saturating_sub(4) {
        editor.set_scroll_top(editor.scroll_height());
    }

    update_word_count(document, &new_content);
    let mut st = state.borrow_mut();
    st.update_active_content(new_content);
    storage::save_state(&st);
}

fn get_voice_audio() -> Option<JsValue> {
    let window = web_sys::window()?;
    let val = Reflect::get(&window, &JsValue::from_str("voiceAudio")).ok()?;
    if val.is_undefined() || val.is_null() {
        None
    } else {
        Some(val)
    }
}

fn get_voice_stt() -> Option<JsValue> {
    let window = web_sys::window()?;
    let val = Reflect::get(&window, &JsValue::from_str("voiceStt")).ok()?;
    if val.is_undefined() || val.is_null() {
        None
    } else {
        Some(val)
    }
}

fn is_stt_idle() -> bool {
    let Some(stt) = get_voice_stt() else {
        return false;
    };
    Reflect::get(&stt, &JsValue::from_str("isIdle"))
        .ok()
        .and_then(|v| v.dyn_into::<Function>().ok())
        .and_then(|f| f.call0(&stt).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

fn send_partial_chunk(chunk: Float32Array) {
    if let Some(stt) = get_voice_stt() {
        if let Ok(enq_fn) = Reflect::get(&stt, &JsValue::from_str("enqueuePartial"))
            .and_then(|v| v.dyn_into::<Function>())
        {
            let _ = enq_fn.call1(&stt, &chunk);
        }
    }
}

fn is_mic_recording() -> bool {
    let Some(audio) = get_voice_audio() else {
        return false;
    };
    Reflect::get(&audio, &JsValue::from_str("isRecording"))
        .ok()
        .and_then(|v| v.dyn_into::<Function>().ok())
        .and_then(|f| f.call0(&audio).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

fn init_stt_engine(
    document: &Document,
    state: &Rc<RefCell<AppState>>,
    model_override: Option<String>,
) {
    let Some(stt) = get_voice_stt() else {
        set_status_badge(document, "offline-ready", "Sẵn sàng offline");
        return;
    };

    // Sync select dropdown with stored model
    if model_override.is_none() {
        if let Ok(get_fn) = Reflect::get(&stt, &JsValue::from_str("getSelectedModel"))
            .and_then(|v| v.dyn_into::<Function>())
        {
            if let Ok(val) = get_fn.call0(&stt) {
                if let Some(model_id) = val.as_string() {
                    if let Some(sel) = get_el(document, "model-select")
                        .and_then(|e| e.dyn_into::<HtmlSelectElement>().ok())
                    {
                        sel.set_value(&model_id);
                    }
                }
            }
        }
    }

    let callbacks = Object::new();

    let doc_status = document.clone();
    let on_status = Closure::wrap(Box::new(move |mode: String, text: String| {
        set_status_badge(&doc_status, &mode, &text);
    }) as Box<dyn FnMut(String, String)>);

    let doc_prog = document.clone();
    let on_progress = Closure::wrap(Box::new(move |pct: u32, loaded: String, total: String| {
        update_model_progress(&doc_prog, pct, &loaded, &total);
        set_status_badge(&doc_prog, "loading", &format!("Đang tải AI {}%", pct));
    }) as Box<dyn FnMut(u32, String, String)>);

    let doc_ready = document.clone();
    let on_ready = Closure::wrap(Box::new(move |model_id: String| {
        update_model_progress(&doc_ready, 100, "", "");
        if is_mic_recording() {
            set_status_badge(&doc_ready, "waiting", "Đang chờ giọng nói...");
        } else {
            let label = if model_id == "base-q5" {
                "Sẵn sàng offline (Base)"
            } else {
                "Sẵn sàng offline"
            };
            set_status_badge(&doc_ready, "offline-ready", label);
        }
    }) as Box<dyn FnMut(String)>);

    let doc_trans = document.clone();
    let state_trans = Rc::clone(state);
    let on_transcript = Closure::wrap(Box::new(move |raw_text: String| {
        set_live_partial(&doc_trans, "");
        insert_transcript_into_editor(&doc_trans, &state_trans, &raw_text);
        if is_mic_recording() {
            set_status_badge(&doc_trans, "waiting", "Đang chờ giọng nói...");
        } else {
            set_status_badge(&doc_trans, "offline-ready", "Sẵn sàng offline");
        }
    }) as Box<dyn FnMut(String)>);

    let doc_partial = document.clone();
    let on_partial = Closure::wrap(Box::new(move |raw_text: String| {
        let cleaned = commands::process_transcript(&raw_text, "");
        set_live_partial(&doc_partial, &cleaned);
    }) as Box<dyn FnMut(String)>);

    let doc_err = document.clone();
    let on_error = Closure::wrap(Box::new(move |msg: String| {
        update_model_progress(&doc_err, 100, "", "");
        set_live_partial(&doc_err, "");
        set_status_badge(&doc_err, "offline-ready", "AI tạm gián đoạn");
        show_toast(&doc_err, &msg);
    }) as Box<dyn FnMut(String)>);

    let _ = Reflect::set(&callbacks, &JsValue::from_str("onStatus"), on_status.as_ref().unchecked_ref());
    let _ = Reflect::set(&callbacks, &JsValue::from_str("onProgress"), on_progress.as_ref().unchecked_ref());
    let _ = Reflect::set(&callbacks, &JsValue::from_str("onReady"), on_ready.as_ref().unchecked_ref());
    let _ = Reflect::set(&callbacks, &JsValue::from_str("onTranscript"), on_transcript.as_ref().unchecked_ref());
    let _ = Reflect::set(&callbacks, &JsValue::from_str("onPartial"), on_partial.as_ref().unchecked_ref());
    let _ = Reflect::set(&callbacks, &JsValue::from_str("onError"), on_error.as_ref().unchecked_ref());

    on_status.forget();
    on_progress.forget();
    on_ready.forget();
    on_transcript.forget();
    on_partial.forget();
    on_error.forget();

    let model_arg = match model_override {
        Some(m) => JsValue::from_str(&m),
        None => JsValue::NULL,
    };

    if let Ok(init_fn) = Reflect::get(&stt, &JsValue::from_str("initModel"))
        .and_then(|v| v.dyn_into::<Function>())
    {
        let _ = init_fn.call2(&stt, &model_arg, &callbacks);
    }
}

fn set_live_partial(document: &Document, text: &str) {
    let Some(bar) = get_el(document, "live-partial-bar") else {
        return;
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        let _ = bar.class_list().add_1("hidden");
    } else {
        let _ = bar.class_list().remove_1("hidden");
        if let Some(span) = get_el(document, "live-partial-text") {
            span.set_text_content(Some(trimmed));
        }
    }
}

fn handle_completed_chunk(document: &Document, chunk: Float32Array) {
    let duration_sec = (chunk.length() as f64) / 16_000.0;
    set_status_badge(
        document,
        "loading",
        &format!("Đang dịch {:.1}s...", duration_sec),
    );

    if let Some(stt) = get_voice_stt() {
        if let Ok(enq_fn) = Reflect::get(&stt, &JsValue::from_str("enqueueAudio"))
            .and_then(|v| v.dyn_into::<Function>())
        {
            let _ = enq_fn.call1(&stt, &chunk);
        }
    }
}

fn setup_event_listeners(document: &Document, state: &Rc<RefCell<AppState>>) -> Result<(), JsValue> {
    // 1. Note title input
    if let Some(title_el) = get_el(document, "note-title") {
        let state_c = Rc::clone(state);
        let doc_c = document.clone();
        let cb = Closure::wrap(Box::new(move || {
            if let Some(input) = get_el(&doc_c, "note-title").and_then(|e| e.dyn_into::<HtmlInputElement>().ok()) {
                let val = input.value();
                {
                    let mut st = state_c.borrow_mut();
                    st.update_active_title(val);
                    storage::save_state(&st);
                }
                render_notes_list(&doc_c, &state_c);
            }
        }) as Box<dyn FnMut()>);
        title_el.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 2. Note content textarea input
    if let Some(editor_el) = get_el(document, "note-editor") {
        let state_c = Rc::clone(state);
        let doc_c = document.clone();
        let cb = Closure::wrap(Box::new(move || {
            if let Some(textarea) = get_el(&doc_c, "note-editor").and_then(|e| e.dyn_into::<HtmlTextAreaElement>().ok()) {
                let val = textarea.value();
                update_word_count(&doc_c, &val);
                let mut st = state_c.borrow_mut();
                st.update_active_content(val);
                storage::save_state(&st);
            }
        }) as Box<dyn FnMut()>);
        editor_el.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 3. Theme toggle
    if let Some(theme_btn) = get_el(document, "theme-toggle") {
        let state_c = Rc::clone(state);
        let doc_c = document.clone();
        let cb = Closure::wrap(Box::new(move || {
            let new_theme = {
                let mut st = state_c.borrow_mut();
                let t = st.toggle_theme();
                storage::save_state(&st);
                t
            };
            apply_theme(&doc_c, new_theme);
        }) as Box<dyn FnMut()>);
        theme_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 4. Drawer open / close
    if let Some(drawer_btn) = get_el(document, "drawer-toggle") {
        let doc_c = document.clone();
        let state_c = Rc::clone(state);
        let cb = Closure::wrap(Box::new(move || {
            render_notes_list(&doc_c, &state_c);
            toggle_drawer(&doc_c, true);
        }) as Box<dyn FnMut()>);
        drawer_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }
    for close_id in ["drawer-close", "drawer-backdrop"] {
        if let Some(el) = get_el(document, close_id) {
            let doc_c = document.clone();
            let cb = Closure::wrap(Box::new(move || {
                toggle_drawer(&doc_c, false);
            }) as Box<dyn FnMut()>);
            el.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
    }

    // 5. New note button
    if let Some(new_btn) = get_el(document, "new-note-btn") {
        let state_c = Rc::clone(state);
        let doc_c = document.clone();
        let cb = Closure::wrap(Box::new(move || {
            {
                let mut st = state_c.borrow_mut();
                st.create_note();
                storage::save_state(&st);
                render_active_note(&doc_c, &st);
            }
            render_notes_list(&doc_c, &state_c);
            toggle_drawer(&doc_c, false);
            if let Some(editor) = get_el(&doc_c, "note-editor").and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
                let _ = editor.focus();
            }
            show_toast(&doc_c, "Đã tạo ghi chú mới");
        }) as Box<dyn FnMut()>);
        new_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 6. Share / Copy button
    if let Some(share_btn) = get_el(document, "share-btn") {
        let state_c = Rc::clone(state);
        let doc_c = document.clone();
        let cb = Closure::wrap(Box::new(move || {
            let st = state_c.borrow();
            if let Some(note) = st.active_note() {
                let doc_feedback = doc_c.clone();
                export::share_or_copy(note, move |msg| {
                    show_toast(&doc_feedback, msg);
                });
            }
        }) as Box<dyn FnMut()>);
        share_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 7. Export menu & actions
    if let Some(export_btn) = get_el(document, "export-btn") {
        let doc_c = document.clone();
        let cb = Closure::wrap(Box::new(move |e: web_sys::MouseEvent| {
            e.stop_propagation();
            toggle_export_menu(&doc_c, None);
        }) as Box<dyn FnMut(web_sys::MouseEvent)>);
        export_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    if let Some(md_btn) = get_el(document, "export-md-btn") {
        let state_c = Rc::clone(state);
        let doc_c = document.clone();
        let cb = Closure::wrap(Box::new(move || {
            let st = state_c.borrow();
            if let Some(note) = st.active_note() {
                let _ = export::export_markdown(note);
                show_toast(&doc_c, "Đã tải xuống file .md");
            }
            toggle_export_menu(&doc_c, Some(false));
        }) as Box<dyn FnMut()>);
        md_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    if let Some(doc_btn) = get_el(document, "export-doc-btn") {
        let state_c = Rc::clone(state);
        let doc_c = document.clone();
        let cb = Closure::wrap(Box::new(move || {
            let st = state_c.borrow();
            if let Some(note) = st.active_note() {
                let _ = export::export_word_doc(note);
                show_toast(&doc_c, "Đã tải xuống file .doc");
            }
            toggle_export_menu(&doc_c, Some(false));
        }) as Box<dyn FnMut()>);
        doc_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // Close export popover when clicking outside
    let doc_c = document.clone();
    let on_doc_click = Closure::wrap(Box::new(move || {
        toggle_export_menu(&doc_c, Some(false));
    }) as Box<dyn FnMut()>);
    document.add_event_listener_with_callback("click", on_doc_click.as_ref().unchecked_ref())?;
    on_doc_click.forget();

    // 8. Model Selector (Tiny Q5_1 vs Base Q5_1)
    if let Some(model_sel) = get_el(document, "model-select") {
        let doc_c = document.clone();
        let state_c = Rc::clone(state);
        let cb = Closure::wrap(Box::new(move || {
            if let Some(sel) = get_el(&doc_c, "model-select").and_then(|e| e.dyn_into::<HtmlSelectElement>().ok()) {
                let chosen = sel.value();
                init_stt_engine(&doc_c, &state_c, Some(chosen));
            }
        }) as Box<dyn FnMut()>);
        model_sel.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 9. Audio VAD, Mic 3D Visualizer, Wake Lock & Sensitivity Controls
    let vad_processor: Rc<RefCell<Option<VadProcessor>>> = Rc::new(RefCell::new(None));
    let vad_threshold: Rc<RefCell<f32>> = Rc::new(RefCell::new(0.018));
    let was_speaking: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));

    if let Some(slider) = get_el(document, "vad-threshold-slider") {
        let vad_c = Rc::clone(&vad_processor);
        let thresh_c = Rc::clone(&vad_threshold);
        let doc_c = document.clone();
        let cb = Closure::wrap(Box::new(move || {
            if let Some(input) = get_el(&doc_c, "vad-threshold-slider")
                .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
            {
                if let Ok(val) = input.value().parse::<f32>() {
                    *thresh_c.borrow_mut() = val;
                    if let Some(ref mut vad) = *vad_c.borrow_mut() {
                        vad.set_threshold(val);
                    }
                    if let Some(label) = get_el(&doc_c, "vad-threshold-label") {
                        label.set_text_content(Some(&format!("{:.3}", val)));
                    }
                }
            }
        }) as Box<dyn FnMut()>);
        slider.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    if let Some(mic_btn) = get_el(document, "mic-btn") {
        let doc_c = document.clone();
        let vad_c = Rc::clone(&vad_processor);
        let thresh_c = Rc::clone(&vad_threshold);
        let speaking_c = Rc::clone(&was_speaking);

        let cb = Closure::wrap(Box::new(move || {
            let Some(audio) = get_voice_audio() else {
                show_toast(&doc_c, "Bộ thu âm chưa sẵn sàng");
                return;
            };

            if is_mic_recording() {
                let doc_stop = doc_c.clone();
                let vad_stop = Rc::clone(&vad_c);
                let speaking_stop = Rc::clone(&speaking_c);

                let on_flush = Closure::wrap(Box::new(move || {
                    if let Some(btn) = get_el(&doc_stop, "mic-btn") {
                        let _ = btn.class_list().remove_1("recording");
                    }
                    *speaking_stop.borrow_mut() = false;
                    let flushed = vad_stop.borrow_mut().as_mut().and_then(|v| v.flush());
                    if let Some(chunk) = flushed {
                        handle_completed_chunk(&doc_stop, chunk);
                    } else {
                        set_status_badge(&doc_stop, "offline-ready", "Sẵn sàng offline");
                    }
                }) as Box<dyn FnMut()>);

                if let Ok(stop_fn) = Reflect::get(&audio, &JsValue::from_str("stop"))
                    .and_then(|v| v.dyn_into::<Function>())
                {
                    let _ = stop_fn.call1(&audio, on_flush.as_ref().unchecked_ref());
                }
                on_flush.forget();
            } else {
                let callbacks = Object::new();

                let vad_init = Rc::clone(&vad_c);
                let thresh_init = Rc::clone(&thresh_c);
                let speaking_init = Rc::clone(&speaking_c);
                let on_init = Closure::wrap(Box::new(move |sample_rate: u32| {
                    let t = *thresh_init.borrow();
                    *vad_init.borrow_mut() = Some(VadProcessor::new(sample_rate, t));
                    *speaking_init.borrow_mut() = false;
                }) as Box<dyn FnMut(u32)>);

                let vad_frame = Rc::clone(&vad_c);
                let doc_frame = doc_c.clone();
                let speaking_frame = Rc::clone(&speaking_c);
                let on_frame = Closure::wrap(Box::new(move |frame: Float32Array| {
                    let samples = frame.to_vec();
                    let (emitted, partial, now_speaking) = {
                        let mut guard = vad_frame.borrow_mut();
                        if let Some(ref mut vad) = *guard {
                            let res = vad.process_frame(&samples);
                            let part = if res.is_none() && is_stt_idle() {
                                vad.poll_partial()
                            } else {
                                None
                            };
                            (res, part, vad.is_speaking())
                        } else {
                            (None, None, false)
                        }
                    };

                    if let Some(chunk) = emitted {
                        *speaking_frame.borrow_mut() = false;
                        handle_completed_chunk(&doc_frame, chunk);
                    } else {
                        if let Some(p_chunk) = partial {
                            send_partial_chunk(p_chunk);
                        }
                        let mut prev = speaking_frame.borrow_mut();
                        if now_speaking != *prev {
                            *prev = now_speaking;
                            if now_speaking {
                                set_status_badge(&doc_frame, "listening", "Đang nghe...");
                            } else {
                                set_status_badge(&doc_frame, "waiting", "Đang chờ giọng nói...");
                            }
                        }
                    }
                }) as Box<dyn FnMut(Float32Array)>);

                let doc_start = doc_c.clone();
                let on_started = Closure::wrap(Box::new(move || {
                    if let Some(btn) = get_el(&doc_start, "mic-btn") {
                        let _ = btn.class_list().add_1("recording");
                    }
                    set_status_badge(&doc_start, "waiting", "Đang chờ giọng nói...");
                }) as Box<dyn FnMut()>);

                let doc_err = doc_c.clone();
                let on_error = Closure::wrap(Box::new(move |msg: String| {
                    if let Some(btn) = get_el(&doc_err, "mic-btn") {
                        let _ = btn.class_list().remove_1("recording");
                    }
                    set_status_badge(&doc_err, "offline-ready", "Sẵn sàng offline");
                    show_toast(&doc_err, &msg);
                }) as Box<dyn FnMut(String)>);

                let _ = Reflect::set(&callbacks, &JsValue::from_str("onInitSampleRate"), on_init.as_ref().unchecked_ref());
                let _ = Reflect::set(&callbacks, &JsValue::from_str("onAudioFrame"), on_frame.as_ref().unchecked_ref());
                let _ = Reflect::set(&callbacks, &JsValue::from_str("onStarted"), on_started.as_ref().unchecked_ref());
                let _ = Reflect::set(&callbacks, &JsValue::from_str("onError"), on_error.as_ref().unchecked_ref());

                on_init.forget();
                on_frame.forget();
                on_started.forget();
                on_error.forget();

                if let Ok(start_fn) = Reflect::get(&audio, &JsValue::from_str("start"))
                    .and_then(|v| v.dyn_into::<Function>())
                {
                    let _ = start_fn.call1(&audio, &callbacks);
                }
            }
        }) as Box<dyn FnMut()>);
        mic_btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    Ok(())
}
