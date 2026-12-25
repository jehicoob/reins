//! Licencia de lo que se importa (`docs/spec/23-importacion-segura.md`, apartado 6).
//!
//! Reconoce las licencias habituales por su texto. Es informativo: no decide si algo se puede
//! usar ni sustituye leer la licencia.

use std::path::{Path, PathBuf};

/// Licencia de la carpeta `dir`, que está dentro de `root`.
///
/// Orden: el archivo de licencia más cercano (de `dir` hacia `root`) si se reconoce; si no, la
/// declarada (`declared`: la cabecera de la skill o el manifiesto del plugin) cuando es un
/// identificador corto; si solo hay un archivo no reconocido, `otra (<archivo>)`.
pub fn detect(dir: &Path, root: &Path, declared: Option<&str>) -> Option<String> {
    let file = nearest_file(dir, root);
    let recognized = file
        .as_ref()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|text| identify(&text));
    if let Some(id) = recognized {
        return Some(id.into());
    }
    let declared = declared.map(str::trim).filter(|d| {
        !d.is_empty() && d.chars().count() <= 30 && !d.to_lowercase().contains("licen")
    });
    if let Some(declared) = declared {
        return Some(declared.into());
    }
    file.and_then(|f| {
        f.file_name()
            .map(|name| format!("otra ({})", name.to_string_lossy()))
    })
}

/// `true` si el nombre es el de un archivo de licencia (`LICENSE`, `LICENCE.md`, `COPYING`…).
pub fn is_license_file(name: &str) -> bool {
    let name = name.to_lowercase();
    let stem = name.split('.').next().unwrap_or("");
    matches!(stem, "license" | "licence" | "copying" | "unlicense")
        || stem.starts_with("license-")
        || stem.starts_with("licence-")
}

/// Archivo de licencia de `dir` o de la carpeta superior más cercana, sin salir de `root`.
fn nearest_file(dir: &Path, root: &Path) -> Option<PathBuf> {
    for folder in dir.ancestors().take_while(|a| a.starts_with(root)) {
        let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| is_license_file(&n.to_string_lossy()))
            })
            .collect();
        files.sort();
        if let Some(first) = files.into_iter().next() {
            return Some(first);
        }
    }
    None
}

/// Identificador SPDX del texto de una licencia, si es una de las habituales.
///
/// El título decide primero: el cuerpo de una licencia puede nombrar otras (la GPL cita la
/// AGPL).
pub fn identify(text: &str) -> Option<&'static str> {
    let text = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let title: String = text.chars().take(400).collect();
    let has = |needle: &str| title.contains(needle);
    if has("apache license") && has("version 2.0") {
        return Some("Apache-2.0");
    }
    if has("gnu affero general public license") {
        return Some("AGPL-3.0");
    }
    if has("gnu lesser general public license") {
        return Some(if has("version 2.1") {
            "LGPL-2.1"
        } else {
            "LGPL-3.0"
        });
    }
    if has("gnu general public license") {
        return Some(if has("version 2") {
            "GPL-2.0"
        } else {
            "GPL-3.0"
        });
    }
    if has("mozilla public license") {
        return Some("MPL-2.0");
    }
    if has("cc0 1.0") {
        return Some("CC0-1.0");
    }
    if has("attribution-noncommercial-sharealike 4.0") {
        return Some("CC-BY-NC-SA-4.0");
    }
    if has("attribution-noncommercial 4.0") {
        return Some("CC-BY-NC-4.0");
    }
    if has("attribution-sharealike 4.0") {
        return Some("CC-BY-SA-4.0");
    }
    if has("attribution 4.0") {
        return Some("CC-BY-4.0");
    }
    if text.contains("free and unencumbered software") {
        return Some("Unlicense");
    }
    if text.contains("permission is hereby granted, free of charge") {
        return Some("MIT");
    }
    if text.contains("permission to use, copy, modify, and/or distribute") {
        return Some("ISC");
    }
    if text.contains("redistribution and use in source and binary forms") {
        return Some(if text.contains("neither the name") {
            "BSD-3-Clause"
        } else {
            "BSD-2-Clause"
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_common_licenses_by_title_or_grant() {
        for (text, id) in [
            ("Apache License\n  Version 2.0, January 2004", "Apache-2.0"),
            ("GNU AFFERO GENERAL PUBLIC LICENSE Version 3", "AGPL-3.0"),
            ("GNU LESSER GENERAL PUBLIC LICENSE Version 2.1", "LGPL-2.1"),
            ("GNU LESSER GENERAL PUBLIC LICENSE Version 3", "LGPL-3.0"),
            ("GNU GENERAL PUBLIC LICENSE Version 2", "GPL-2.0"),
            ("GNU GENERAL PUBLIC LICENSE Version 3", "GPL-3.0"),
            ("Mozilla Public License Version 2.0", "MPL-2.0"),
            ("CC0 1.0 Universal", "CC0-1.0"),
            (
                "Attribution-NonCommercial-ShareAlike 4.0",
                "CC-BY-NC-SA-4.0",
            ),
            ("Attribution-NonCommercial 4.0", "CC-BY-NC-4.0"),
            ("Attribution-ShareAlike 4.0 International", "CC-BY-SA-4.0"),
            ("Attribution 4.0 International", "CC-BY-4.0"),
            ("This is free and unencumbered software", "Unlicense"),
            (
                "Permission is hereby granted, free of\ncharge, to any",
                "MIT",
            ),
            ("Permission to use, copy, modify, and/or distribute", "ISC"),
            (
                "Redistribution and use in source and binary forms",
                "BSD-2-Clause",
            ),
            (
                "Redistribution and use in source and binary forms. Neither the name of",
                "BSD-3-Clause",
            ),
        ] {
            assert_eq!(identify(text), Some(id), "{text}");
        }
        assert_eq!(identify("Todos los derechos reservados"), None);
    }

    #[test]
    fn nearest_file_wins_over_the_declared_one_and_never_leaves_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let skill = root.join("skills/a");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(
            dir.path().join("LICENSE"),
            "Permission is hereby granted, free of charge",
        )
        .unwrap();
        assert_eq!(detect(&skill, &root, None), None);
        assert_eq!(detect(&skill, &root, Some("MIT")).as_deref(), Some("MIT"));
        let long = Some("Complete terms in LICENSE.txt");
        assert_eq!(detect(&skill, &root, long), None);
        std::fs::write(root.join("LICENSE.md"), "Mozilla Public License 2.0").unwrap();
        assert_eq!(
            detect(&skill, &root, Some("MIT")).as_deref(),
            Some("MPL-2.0")
        );
        std::fs::write(skill.join("COPYING"), "Pregunta antes").unwrap();
        assert_eq!(
            detect(&skill, &root, long).as_deref(),
            Some("otra (COPYING)")
        );
        assert_eq!(detect(&skill, &root, Some("MIT")).as_deref(), Some("MIT"));
        assert!(is_license_file("LICENSE-APACHE") && !is_license_file("licensing.md"));
    }
}
