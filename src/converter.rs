use crate::kana::NormalizedText;
use lindera::analysis::tokenizer::Tokenizer;
use lindera::dictionary::Dictionary;
use lindera::dictionary::load_dictionary;
use lindera::mode::Mode;
use lindera::segmenter::Segmenter;
use lindera::token::Token;
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;

const MAX_ENGINE_PATHS: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Candidate {
    pub text: String,
    pub score: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone)]
pub struct KanaConverter {
    dictionary: Dictionary,
}

impl KanaConverter {
    pub fn from_directory(path: &Path) -> Result<Self, String> {
        let dictionary = load_dictionary(&path.to_string_lossy())
            .map_err(|e| format!("failed to load dictionary {}: {e}", path.display()))?;
        Ok(Self { dictionary })
    }

    pub fn transform_body(&self, body: &str) -> String {
        normalize_for_lookup(body)
    }

    /// Convert `body` and return up to `need` unique candidates ordered best-first.
    pub fn convert(&self, body: &str, need: usize) -> Result<Vec<Candidate>, String> {
        if need == 0 {
            return Ok(Vec::new());
        }

        let normalized = NormalizedText::new(body);
        let segmenter =
            Segmenter::new(Mode::Normal, self.dictionary.clone(), None).skip_whitespace(false);
        let tokenizer = Tokenizer::new(segmenter);

        let mut request_n = need.max(1);
        let mut seen = HashSet::new();
        let mut candidates = Vec::with_capacity(need.min(1000));

        loop {
            let results = tokenizer
                .tokenize_nbest(&normalized.text, request_n, false, None)
                .map_err(|e| format!("lindera failed to convert input: {e}"))?;
            let returned = results.len();

            for (mut tokens, cost) in results {
                let text = render_tokens(body, &normalized, &mut tokens);
                if seen.insert(text.clone()) {
                    candidates.push(Candidate {
                        text,
                        score: cost,
                        description: None,
                    });
                    if candidates.len() >= need {
                        break;
                    }
                }
            }

            if candidates.len() >= need || returned < request_n || request_n >= MAX_ENGINE_PATHS {
                break;
            }
            request_n = (request_n * 2).min(MAX_ENGINE_PATHS);
        }

        Ok(candidates)
    }
}

/// Normalize only lookup keys: fold katakana and half-width katakana to hiragana.
pub fn normalize_for_lookup(body: &str) -> String {
    NormalizedText::new(body).text
}

fn render_tokens<'a>(body: &str, normalized: &NormalizedText, tokens: &mut [Token<'a>]) -> String {
    let norm_len = normalized.text.len();
    let mut out = String::with_capacity(body.len());
    let mut cursor = 0usize;

    for token in tokens.iter_mut() {
        let token_start = token.byte_start.min(norm_len);
        let token_end = token.byte_end.min(norm_len);

        if token_start > cursor {
            push_pass_through(body, normalized, cursor, token_start, &mut out);
        }

        let start = token_start.max(cursor);
        if start <= token_end {
            let original_surface = token.get("original_surface").map(str::to_string);
            let use_original = match original_surface.as_deref() {
                Some(surface) if !surface.is_empty() && surface != "*" => Some(surface),
                _ => None,
            };
            if let Some(surface) = use_original {
                out.push_str(surface);
            } else {
                push_pass_through(body, normalized, start, token_end, &mut out);
            }
        }

        if token_end > cursor {
            cursor = token_end;
        }
    }

    if cursor < norm_len {
        push_pass_through(body, normalized, cursor, norm_len, &mut out);
    }

    out
}

fn push_pass_through(
    body: &str,
    normalized: &NormalizedText,
    norm_start: usize,
    norm_end: usize,
    out: &mut String,
) {
    let (orig_start, orig_end) = normalized.original_range(body.len(), norm_start, norm_end);
    if orig_start <= orig_end && orig_end <= body.len() {
        if let Some(slice) = body.get(orig_start..orig_end) {
            out.push_str(slice);
        }
    }
}
