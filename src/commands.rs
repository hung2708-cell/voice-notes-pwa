/// Post-processes raw Whisper Vietnamese transcription:
/// 1. Filters common Whisper silence hallucinations.
/// 2. Converts spoken Vietnamese formatting commands into punctuation/newlines.
/// 3. Cleans spacing around punctuation and auto-capitalizes sentence starts.
pub fn process_transcript(raw: &str, preceding_text: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || is_hallucination(trimmed) {
        return String::new();
    }

    // Replace Vietnamese voice commands (ordered longest-first to avoid partial matches)
    let mut text = replace_case_insensitive(trimmed, "dấu chấm hỏi", "?");
    text = replace_case_insensitive(&text, "dấu chấm than", "!");
    text = replace_case_insensitive(&text, "gạch đầu dòng", "\n- ");
    text = replace_case_insensitive(&text, "xuống dòng", "\n");
    text = replace_case_insensitive(&text, "xuống hàng", "\n");
    text = replace_case_insensitive(&text, "đoạn mới", "\n\n");
    text = replace_case_insensitive(&text, "dấu chấm", ".");
    text = replace_case_insensitive(&text, "dấu phẩy", ",");

    text = clean_punctuation_spacing(&text);
    if text.trim().is_empty() {
        return String::new();
    }

    let should_cap_start = should_capitalize_after(preceding_text);
    let capitalized = auto_capitalize(&text, should_cap_start);

    // Add leading space if preceding text doesn't end with whitespace and chunk doesn't start with punctuation/newline
    let needs_space = !preceding_text.is_empty()
        && !preceding_text.ends_with(|c: char| c.is_whitespace() || c == '(' || c == '"')
        && !capitalized.starts_with(['.', ',', '?', '!', '\n', ':', ';']);

    if needs_space {
        format!(" {}", capitalized)
    } else {
        capitalized
    }
}

fn is_hallucination(text: &str) -> bool {
    let lower = text.to_lowercase();
    let lower_trimmed = lower.trim();

    // Entire output is bracketed sound effect, e.g. "[âm nhạc]", "(vỗ tay)", "*music*"
    if (lower_trimmed.starts_with('[') && lower_trimmed.ends_with(']'))
        || (lower_trimmed.starts_with('(') && lower_trimmed.ends_with(')'))
        || (lower_trimmed.starts_with('*') && lower_trimmed.ends_with('*'))
    {
        return true;
    }

    if lower_trimmed.contains('♪') {
        return true;
    }

    const PATTERNS: &[&str] = &[
        "[âm nhạc]",
        "(âm nhạc)",
        "[vỗ tay]",
        "(vỗ tay)",
        "[music]",
        "(music)",
        "[applause]",
        "(applause)",
        "[silence]",
        "(silence)",
        "thank you for watching",
        "thanks for watching",
        "subtitles by",
        "amara.org",
        "cảm ơn các bạn đã xem",
        "hãy đăng ký kênh",
        "subscribe",
    ];

    if PATTERNS.iter().any(|p| lower_trimmed.contains(p)) {
        return true;
    }

    matches!(
        lower_trimmed.trim_end_matches(['.', '!', ' ']),
        "thank you" | "thanks" | "you" | "bye" | "cảm ơn"
    )
}

fn replace_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    let haystack_lower = haystack.to_lowercase();
    let needle_lower = needle.to_lowercase();

    // Note: Vietnamese UTF-8 lowercase can occasionally change byte lengths for rare chars,
    // though for these exact phrases byte indices match. Guard with char-boundary check for safety.
    if haystack_lower.len() != haystack.len() {
        return simple_char_replace_ci(haystack, &needle_lower, replacement);
    }

    let mut result = String::with_capacity(haystack.len());
    let mut last_idx = 0;

    while let Some(pos) = haystack_lower[last_idx..].find(&needle_lower) {
        let start = last_idx + pos;
        let end = start + needle_lower.len();
        if haystack.is_char_boundary(start) && haystack.is_char_boundary(end) {
            result.push_str(&haystack[last_idx..start]);
            result.push_str(replacement);
            last_idx = end;
        } else {
            break;
        }
    }
    result.push_str(&haystack[last_idx..]);
    result
}

fn simple_char_replace_ci(haystack: &str, needle_lower: &str, replacement: &str) -> String {
    let h_chars: Vec<char> = haystack.chars().collect();
    let n_chars: Vec<char> = needle_lower.chars().collect();
    if n_chars.is_empty() || h_chars.len() < n_chars.len() {
        return haystack.to_string();
    }

    let mut out = String::with_capacity(haystack.len());
    let mut i = 0;
    while i < h_chars.len() {
        if i + n_chars.len() <= h_chars.len() {
            let slice_matches = h_chars[i..i + n_chars.len()]
                .iter()
                .zip(n_chars.iter())
                .all(|(hc, nc)| hc.to_lowercase().next() == Some(*nc));
            if slice_matches {
                out.push_str(replacement);
                i += n_chars.len();
                continue;
            }
        }
        out.push(h_chars[i]);
        i += 1;
    }
    out
}

fn clean_punctuation_spacing(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = false;

    for ch in input.chars() {
        if ch == ' ' || ch == '\t' {
            if !out.is_empty() && !out.ends_with('\n') && !prev_space {
                out.push(' ');
                prev_space = true;
            }
            continue;
        }

        if matches!(ch, '.' | ',' | '?' | '!') {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push(ch);
            prev_space = false;
            continue;
        }

        if ch == '\n' {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push('\n');
            prev_space = false;
            continue;
        }

        // Ensure a space after punctuation if followed directly by a word character
        if (out.ends_with('.') || out.ends_with(',') || out.ends_with('?') || out.ends_with('!'))
            && ch.is_alphanumeric()
        {
            out.push(' ');
        }

        out.push(ch);
        prev_space = false;
    }

    out.trim_matches(' ').to_string()
}

fn should_capitalize_after(preceding: &str) -> bool {
    let trimmed = preceding.trim_end_matches(' ');
    if trimmed.is_empty() {
        return true;
    }
    trimmed.ends_with(['.', '?', '!', '\n'])
}

fn auto_capitalize(input: &str, capitalize_first: bool) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cap_next = capitalize_first;

    for ch in input.chars() {
        if cap_next && ch.is_alphabetic() {
            for uc in ch.to_uppercase() {
                out.push(uc);
            }
            cap_next = false;
        } else {
            out.push(ch);
            if matches!(ch, '.' | '?' | '!' | '\n') {
                cap_next = true;
            } else if !ch.is_whitespace() && ch != '-' {
                cap_next = false;
            }
        }
    }

    out
}
