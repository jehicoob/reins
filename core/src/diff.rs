//! Diferencia línea a línea entre dos textos, para mostrar propuestas antes de aceptarlas.

use serde::{Deserialize, Serialize};

/// Tipo de línea en una diferencia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineKind {
    /// Igual en ambos textos.
    Same,
    /// Solo en el texto nuevo.
    Added,
    /// Solo en el texto anterior.
    Removed,
}

/// Una línea de la diferencia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    /// Tipo.
    pub kind: LineKind,
    /// Texto de la línea, sin salto final.
    pub text: String,
}

/// Calcula la diferencia mediante la subsecuencia común más larga.
///
/// Es cuadrática en el número de líneas; suficiente para perfiles y archivos de skills.
pub fn diff_lines(old: &str, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    // lcs[i][j] = longitud de la subsecuencia común de a[i..] y b[j..].
    let mut lcs = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let line = |kind, text: &str| DiffLine {
        kind,
        text: text.to_string(),
    };
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push(line(LineKind::Same, a[i]));
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            out.push(line(LineKind::Removed, a[i]));
            i += 1;
        } else {
            out.push(line(LineKind::Added, b[j]));
            j += 1;
        }
    }
    out.extend(a[i..].iter().map(|t| line(LineKind::Removed, t)));
    out.extend(b[j..].iter().map(|t| line(LineKind::Added, t)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_added_and_removed_lines() {
        let d = diff_lines("a\nb\nc\n", "a\nx\nc\n");
        let kinds: Vec<_> = d.iter().map(|l| (l.kind, l.text.as_str())).collect();
        assert_eq!(
            kinds,
            vec![
                (LineKind::Same, "a"),
                (LineKind::Removed, "b"),
                (LineKind::Added, "x"),
                (LineKind::Same, "c")
            ]
        );
    }
}
