use crate::kana::normalize_key;
use lindera_dictionary::builder::DictionaryBuilder;
use lindera_dictionary::dictionary::metadata::Metadata;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DictionaryBuildStats {
    pub files: usize,
    pub entries: usize,
}

pub fn build_kana_dictionary(
    source_dir: &Path,
    output_dir: &Path,
) -> Result<DictionaryBuildStats, String> {
    for required in ["matrix.def", "char.def", "unk.def"] {
        let path = source_dir.join(required);
        if !path.is_file() {
            return Err(format!(
                "missing required dictionary file: {}",
                path.display()
            ));
        }
    }

    if output_dir.exists() {
        let mut entries = fs::read_dir(output_dir)
            .map_err(|e| format!("failed to read output dir {}: {e}", output_dir.display()))?;
        if entries.next().is_some() {
            return Err(format!(
                "output directory is not empty: {}",
                output_dir.display()
            ));
        }
    } else {
        fs::create_dir_all(output_dir)
            .map_err(|e| format!("failed to create output dir {}: {e}", output_dir.display()))?;
    }

    let tmp = tempdir().map_err(|e| format!("failed to create temp dir: {e}"))?;
    let tmp_input = tmp.path();

    for def in ["matrix.def", "char.def", "unk.def"] {
        fs::copy(source_dir.join(def), tmp_input.join(def))
            .map_err(|e| format!("failed to copy {def}: {e}"))?;
    }

    let mut csv_paths: Vec<PathBuf> = fs::read_dir(source_dir)
        .map_err(|e| format!("failed to read source dir {}: {e}", source_dir.display()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("csv"))
        .collect();
    csv_paths.sort();

    if csv_paths.is_empty() {
        return Err(format!(
            "no .csv lexicon files found in {}",
            source_dir.display()
        ));
    }

    let mut entries = 0usize;
    for path in &csv_paths {
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("lexicon.csv");
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_path(path)
            .map_err(|e| format!("failed to open {}: {e}", path.display()))?;
        let mut writer = csv::WriterBuilder::new()
            .from_path(tmp_input.join(file_name))
            .map_err(|e| format!("failed to create transformed {}: {e}", file_name))?;

        for record in reader.records() {
            let record = record.map_err(|e| format!("failed to parse {}: {e}", path.display()))?;
            if record.is_empty() {
                continue;
            }
            if record.len() < 13 {
                return Err(format!(
                    "{}: expected at least 13 CSV fields, got {}",
                    path.display(),
                    record.len()
                ));
            }

            let original_surface = record.get(0).unwrap_or_default();
            let reading = record.get(11).unwrap_or_default();
            let key = if reading.is_empty() {
                normalize_key(original_surface)
            } else {
                normalize_key(reading)
            };
            if key.is_empty() {
                continue;
            }

            let mut out_row = Vec::with_capacity(record.len() + 1);
            out_row.push(key);
            for field in record.iter().skip(1) {
                out_row.push(field.to_string());
            }
            out_row.push(original_surface.to_string());

            writer
                .write_record(&out_row)
                .map_err(|e| format!("failed to write transformed {}: {e}", file_name))?;
            entries += 1;
        }
        writer
            .flush()
            .map_err(|e| format!("failed to flush transformed {}: {e}", file_name))?;
    }

    let metadata: Metadata = serde_json::from_str(include_str!("../assets/ipadic-metadata.json"))
        .map_err(|e| format!("failed to parse embedded metadata: {e}"))?;
    DictionaryBuilder::new(metadata)
        .build_dictionary(tmp_input, output_dir)
        .map_err(|e| format!("failed to build kana-keyed dictionary: {e}"))?;

    Ok(DictionaryBuildStats {
        files: csv_paths.len(),
        entries,
    })
}
