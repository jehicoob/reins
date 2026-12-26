//! Análisis determinista de una propuesta de perfil (`docs/spec/09-asistente.md`,
//! sección «Análisis de cada propuesta»): qué archivos cambiarían, qué conflictos
//! resuelve, introduce o mantiene y qué dice el análisis de seguridad de las skills que
//! declara.
//!
//! Este módulo contiene los tipos y las comparaciones puras; quien reúne los datos (capas,
//! planes, biblioteca) es [`crate::analyze_proposal`]. Nada se escribe.

use crate::tr;
use std::path::PathBuf;

use serde::Serialize;

use crate::conflicts::Conflict;
use crate::layer::{AssistantRule, Provider};
use crate::merge::{Override, Sourced};
use crate::plan::{Op, OpKind};
use crate::scan::ScanFinding;

/// Un archivo que cambiaría si se guardara la propuesta y se aplicara.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileImpact {
    /// Identificador del destino en el plan.
    pub id: String,
    /// Cliente.
    pub provider: Provider,
    /// Descripción legible.
    pub label: String,
    /// Archivo afectado.
    pub path: PathBuf,
    /// Qué se haría con la propuesta (`remove` también cubre «ya no se escribiría»).
    pub op: OpKind,
    /// Contenido con la propuesta, si lo hay.
    pub preview: Option<String>,
    /// Contenido con el perfil guardado, si lo hay (para mostrar la diferencia).
    pub before: Option<String>,
}

/// Seguridad de una skill que la propuesta añade o cambia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillSecurity {
    /// Nombre de la skill.
    pub name: String,
    /// Dónde está: «en cuarentena», «en la biblioteca personal», «carpeta externa» o
    /// «sin analizar: impórtala primero».
    pub state: String,
    /// Hallazgos de las reglas automáticas (vacío si no se pudo analizar).
    pub findings: Vec<ScanFinding>,
    /// `true` si hay algo que la persona debe decidir antes de guardar (red, scripts…).
    pub needs_decision: bool,
}

/// Resultado del análisis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProposalAnalysis {
    /// `true` si la propuesta es de un perfil que no está activo: el análisis supone que
    /// se activaría.
    pub hypothetical: bool,
    /// Archivos que cambiarían respecto al perfil guardado.
    pub files: Vec<FileImpact>,
    /// Conflictos que la propuesta resuelve.
    pub resolved: Vec<Conflict>,
    /// Conflictos que la propuesta introduce.
    pub introduced: Vec<Conflict>,
    /// Conflictos que siguen igual.
    pub remaining: Vec<Conflict>,
    /// Seguridad de las skills nuevas o cambiadas.
    pub security: Vec<SkillSecurity>,
    /// Valores de la propuesta que la política anula (no tendrán efecto).
    pub overridden: Vec<Override>,
    /// Reglas del asistente activas en esta conversación.
    pub rules: Vec<Sourced<AssistantRule>>,
}

impl ProposalAnalysis {
    /// `true` si la persona debe decidir algo de seguridad antes de guardar.
    pub fn needs_decision(&self) -> bool {
        self.security.iter().any(|s| s.needs_decision)
    }
}

/// Archivos que cambian entre el plan del perfil guardado (`current`) y el de la
/// propuesta (`proposed`). Solo cuentan los destinos cuyo resultado sería distinto.
pub fn file_impacts(current: &[Op], proposed: &[Op]) -> Vec<FileImpact> {
    let writes = |op: &Op| matches!(op.op, OpKind::Create | OpKind::Update | OpKind::Remove);
    let mut out = Vec::new();
    for after in proposed {
        let before = current.iter().find(|o| o.id == after.id);
        let same = before.is_some_and(|b| b.op == after.op && b.preview == after.preview);
        if same || (before.is_none() && !writes(after)) {
            continue;
        }
        out.push(FileImpact {
            id: after.id.clone(),
            provider: after.provider,
            label: after.label.clone(),
            path: after.path.clone(),
            op: after.op,
            preview: after.preview.clone(),
            before: before.and_then(|b| b.preview.clone()),
        });
    }
    // Lo que el perfil guardado escribiría y la propuesta ya no.
    for before in current
        .iter()
        .filter(|o| writes(o) && o.op != OpKind::Remove)
    {
        if !proposed.iter().any(|o| o.id == before.id) {
            out.push(FileImpact {
                id: before.id.clone(),
                provider: before.provider,
                label: tr!(
                    "{} (ya no se escribiría)",
                    "{} (would no longer be written)",
                    before.label
                ),
                path: before.path.clone(),
                op: OpKind::Remove,
                preview: None,
                before: before.preview.clone(),
            });
        }
    }
    out
}

/// Separa los conflictos en resueltos, introducidos y que siguen.
pub fn compare_conflicts(
    current: &[Conflict],
    proposed: &[Conflict],
) -> (Vec<Conflict>, Vec<Conflict>, Vec<Conflict>) {
    let key = |c: &Conflict| (c.kind, c.subjects.clone(), c.providers.clone());
    let resolved = current
        .iter()
        .filter(|c| !proposed.iter().any(|p| key(p) == key(c)))
        .cloned()
        .collect();
    let introduced = proposed
        .iter()
        .filter(|p| !current.iter().any(|c| key(c) == key(p)))
        .cloned()
        .collect();
    let remaining = proposed
        .iter()
        .filter(|p| current.iter().any(|c| key(c) == key(p)))
        .cloned()
        .collect();
    (resolved, introduced, remaining)
}

/// `true` si algún hallazgo exige una decisión (bloqueo o revisión).
pub fn needs_decision(findings: &[ScanFinding]) -> bool {
    findings
        .iter()
        .any(|f| f.severity != crate::scan::Severity::Info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conflicts::Kind;

    fn op(id: &str, kind: OpKind, preview: Option<&str>) -> Op {
        Op {
            id: id.into(),
            provider: Provider::Claude,
            label: id.into(),
            path: PathBuf::from(format!("/tmp/{id}")),
            op: kind,
            reason: None,
            preview: preview.map(String::from),
            cause: None,
            current_sha256: None,
            action: crate::plan::Action::Nothing,
            claim: None,
        }
    }

    fn conflict(subject: &str) -> Conflict {
        Conflict {
            kind: Kind::Overlap,
            subjects: vec![subject.into()],
            providers: vec![Provider::Claude],
            message: String::new(),
            hint: String::new(),
            detail: Vec::new(),
        }
    }

    #[test]
    fn only_changed_destinations_count() {
        let current = vec![
            op("same", OpKind::Update, Some("a")),
            op("changes", OpKind::Update, Some("old")),
            op("dropped", OpKind::Create, Some("x")),
        ];
        let proposed = vec![
            op("same", OpKind::Update, Some("a")),
            op("changes", OpKind::Update, Some("new")),
            op("new", OpKind::Create, Some("n")),
            op("quiet", OpKind::Unchanged, None),
        ];
        let impacts = file_impacts(&current, &proposed);
        let ids: Vec<&str> = impacts.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["changes", "new", "dropped"]);
        assert_eq!(impacts[0].before.as_deref(), Some("old"));
        assert_eq!(impacts[2].op, OpKind::Remove);
    }

    #[test]
    fn conflicts_split_into_resolved_introduced_and_remaining() {
        let current = vec![conflict("a"), conflict("b")];
        let proposed = vec![conflict("b"), conflict("c")];
        let (resolved, introduced, remaining) = compare_conflicts(&current, &proposed);
        assert_eq!(resolved[0].subjects, vec!["a"]);
        assert_eq!(introduced[0].subjects, vec!["c"]);
        assert_eq!(remaining[0].subjects, vec!["b"]);
    }
}
