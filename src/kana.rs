use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Copy)]
struct CharMap {
    norm_start: usize,
    norm_end: usize,
    orig_start: usize,
    orig_end: usize,
}

/// Lookup-normalized text alongside a mapping back to the original body bytes.
#[derive(Debug, Clone)]
pub struct NormalizedText {
    pub text: String,
    maps: Vec<CharMap>,
}

impl NormalizedText {
    pub fn new(input: &str) -> Self {
        let mut text = String::with_capacity(input.len());
        let mut maps = Vec::new();
        let mut chars = input.char_indices().peekable();

        while let Some((orig_start, ch)) = chars.next() {
            let mut orig_end = orig_start + ch.len_utf8();
            let normalized_chunk: String;

            if is_halfwidth_katakana(ch) {
                let mut chunk = String::new();
                chunk.push(ch);
                if let Some(&(_, next)) = chars.peek() {
                    if is_halfwidth_mark(next) {
                        let (next_start, next_ch) = chars.next().expect("peeked char");
                        orig_end = next_start + next_ch.len_utf8();
                        chunk.push(next_ch);
                    }
                }
                normalized_chunk = chunk.nfkc().collect();
            } else {
                normalized_chunk = ch.to_string();
            }

            for c in normalized_chunk.chars() {
                let folded = fold_katakana(c);
                let norm_start = text.len();
                text.push(folded);
                let norm_end = text.len();
                maps.push(CharMap {
                    norm_start,
                    norm_end,
                    orig_start,
                    orig_end,
                });
            }
        }

        Self { text, maps }
    }

    /// Map a normalized byte range to the original body byte range.
    pub fn original_range(
        &self,
        body_len: usize,
        norm_start: usize,
        norm_end: usize,
    ) -> (usize, usize) {
        let start = self.original_start(norm_start).unwrap_or(body_len);
        let end = if norm_end >= self.text.len() {
            body_len
        } else {
            self.original_end(norm_end).unwrap_or(start)
        };
        if end < start {
            (start, start)
        } else {
            (start, end)
        }
    }

    fn original_start(&self, byte: usize) -> Option<usize> {
        let idx = self.maps.partition_point(|m| m.norm_end <= byte);
        let m = self.maps.get(idx)?;
        if m.norm_start <= byte && byte < m.norm_end {
            Some(m.orig_start)
        } else {
            None
        }
    }

    fn original_end(&self, byte: usize) -> Option<usize> {
        if byte == 0 {
            return self.maps.first().map(|m| m.orig_start);
        }
        let idx = self.maps.partition_point(|m| m.norm_start < byte);
        if idx == 0 {
            None
        } else {
            Some(self.maps[idx - 1].orig_end)
        }
    }
}

fn is_halfwidth_katakana(c: char) -> bool {
    ('\u{FF66}'..='\u{FF9D}').contains(&c)
}

fn is_halfwidth_mark(c: char) -> bool {
    c == '\u{FF9E}' || c == '\u{FF9F}'
}

fn fold_katakana(c: char) -> char {
    let cp = c as u32;
    if (0x30A1..=0x30F6).contains(&cp) || (0x30FD..=0x30FE).contains(&cp) {
        char::from_u32(cp - 0x60).unwrap_or(c)
    } else {
        c
    }
}

/// Normalize a dictionary reading key to lookup form.
pub fn normalize_key(s: &str) -> String {
    NormalizedText::new(s).text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_fullwidth_katakana_to_hiragana() {
        let n = NormalizedText::new("カキ");
        assert_eq!(n.text, "かき");
    }

    #[test]
    fn normalizes_halfwidth_katakana_with_mark() {
        let n = NormalizedText::new("ｶｷ");
        assert_eq!(n.text, "かき");
        let n = NormalizedText::new("ﾊﾞ");
        assert_eq!(n.text, "ば");
    }

    #[test]
    fn preserves_non_kana_characters() {
        let body = "かきABC！";
        let n = NormalizedText::new(body);
        assert_eq!(n.text, "かきABC！");
        assert_eq!(
            n.original_range(body.len(), n.text.len(), n.text.len()),
            (body.len(), body.len())
        );
    }

    #[test]
    fn maps_spans_back_to_original_bytes() {
        let body = "カキ";
        let n = NormalizedText::new(body);
        let range = n.original_range(body.len(), 0, n.text.len());
        assert_eq!(&body[range.0..range.1], "カキ");
    }
}
