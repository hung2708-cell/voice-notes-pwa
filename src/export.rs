use crate::models::Note;
use js_sys::{Array, Object, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Blob, BlobPropertyBag, HtmlAnchorElement, Url};

/// Triggers a browser file download from string content.
fn download_blob(filename: &str, mime_type: &str, content: &str) -> Result<(), JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("No window"))?;
    let document = window.document().ok_or_else(|| JsValue::from_str("No document"))?;

    let parts = Array::new();
    parts.push(&JsValue::from_str(content));

    let bag = BlobPropertyBag::new();
    bag.set_type(mime_type);

    let blob = Blob::new_with_str_sequence_and_options(&parts, &bag)?;
    let url = Url::create_object_url_with_blob(&blob)?;

    let anchor = document
        .create_element("a")?
        .dyn_into::<HtmlAnchorElement>()?;
    anchor.set_href(&url);
    anchor.set_download(filename);
    anchor.style().set_property("display", "none")?;

    if let Some(body) = document.body() {
        body.append_child(&anchor)?;
        anchor.click();
        body.remove_child(&anchor)?;
    }

    Url::revoke_object_url(&url)?;
    Ok(())
}

fn sanitize_filename(title: &str) -> String {
    let cleaned: String = title
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            _ => c,
        })
        .collect();
    if cleaned.is_empty() {
        String::from("ghi-chu")
    } else {
        cleaned
    }
}

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Exports the note as a Markdown (`.md`) file.
pub fn export_markdown(note: &Note) -> Result<(), JsValue> {
    let title = if note.title.trim().is_empty() {
        "Ghi chú không tiêu đề"
    } else {
        note.title.trim()
    };
    let md = format!("# {}\n\n{}\n", title, note.content);
    let filename = format!("{}.md", sanitize_filename(title));
    download_blob(&filename, "text/markdown;charset=utf-8", &md)
}

/// Exports the note as a `.doc` file compatible with Microsoft Word.
pub fn export_word_doc(note: &Note) -> Result<(), JsValue> {
    let title = if note.title.trim().is_empty() {
        "Ghi chú không tiêu đề"
    } else {
        note.title.trim()
    };

    let paragraphs: String = note
        .content
        .split('\n')
        .map(|line| {
            let escaped = escape_html(line);
            if escaped.is_empty() {
                "<p>&nbsp;</p>".to_string()
            } else {
                format!("<p>{}</p>", escaped)
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    let doc_html = format!(
        "\u{FEFF}<html xmlns:o=\"urn:schemas-microsoft-com:office:office\" \
         xmlns:w=\"urn:schemas-microsoft-com:office:word\" \
         xmlns=\"http://www.w3.org/TR/REC-html40\">\
         <head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>body{{font-family:'Segoe UI',Arial,sans-serif;font-size:12pt;line-height:1.6;color:#1e293b;}}\
         h1{{font-size:18pt;margin-bottom:12pt;color:#0f172a;}}p{{margin:0 0 8pt 0;}}</style></head>\
         <body><h1>{title}</h1>{paragraphs}</body></html>",
        title = escape_html(title),
        paragraphs = paragraphs
    );

    let filename = format!("{}.doc", sanitize_filename(title));
    download_blob(&filename, "application/msword;charset=utf-8", &doc_html)
}

/// Uses Web Share API on supported mobile browsers, falling back to Clipboard copy.
pub fn share_or_copy(note: &Note, on_feedback: impl Fn(&str) + 'static) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let navigator = window.navigator();

    let title = if note.title.trim().is_empty() {
        "Ghi chú giọng nói".to_string()
    } else {
        note.title.clone()
    };
    let full_text = if note.content.trim().is_empty() {
        title.clone()
    } else {
        format!("{}\n\n{}", title, note.content)
    };

    // Check if navigator.share is available
    let share_fn = Reflect::get(&navigator, &JsValue::from_str("share")).ok();
    if let Some(func) = share_fn.filter(|v| v.is_function()) {
        let share_data = Object::new();
        let _ = Reflect::set(&share_data, &JsValue::from_str("title"), &JsValue::from_str(&title));
        let _ = Reflect::set(&share_data, &JsValue::from_str("text"), &JsValue::from_str(&full_text));

        if let Ok(fn_ref) = func.dyn_into::<js_sys::Function>() {
            if let Ok(promise_val) = fn_ref.call1(&navigator, &share_data) {
                if let Ok(promise) = promise_val.dyn_into::<js_sys::Promise>() {
                    spawn_local(async move {
                        match wasm_bindgen_futures::JsFuture::from(promise).await {
                            Ok(_) => on_feedback("Đã chia sẻ ghi chú"),
                            Err(err) => {
                                // Ignore user-cancelled share sheet; fallback on other errors
                                let err_str = format!("{:?}", err);
                                if !err_str.contains("AbortError") {
                                    copy_to_clipboard(&full_text, on_feedback);
                                }
                            }
                        }
                    });
                    return;
                }
            }
        }
    }

    copy_to_clipboard(&full_text, on_feedback);
}

fn copy_to_clipboard(text: &str, on_feedback: impl Fn(&str) + 'static) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let clipboard = window.navigator().clipboard();
    let promise = clipboard.write_text(text);
    spawn_local(async move {
        match wasm_bindgen_futures::JsFuture::from(promise).await {
            Ok(_) => on_feedback("Đã sao chép vào bộ nhớ tạm"),
            Err(_) => on_feedback("Không thể sao chép tự động"),
        }
    });
}
