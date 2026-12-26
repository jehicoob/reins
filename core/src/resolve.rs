//! Qué valor usaría cada cliente si el perfil no fija uno: el «heredado» que la interfaz
//! muestra en lugar de un «hereda» vacío.
//!
//! Para cada ajuste del agente principal (modelo y esfuerzo) se lee el valor actual del
//! cliente. Si Reins ya gestiona esa clave, el heredado es el valor que había **antes** de
//! Reins (guardado en el estado), porque es el que volvería si el perfil dejara de fijarlo.
//! Ver `docs/spec/13-explorador-y-subagentes.md`.

use crate::i18n::pick;
use crate::tr;
use std::path::Path;

use serde::Serialize;

use crate::layer::Provider;
use crate::native::{load_json, load_toml, toml_get};
use crate::paths::Paths;
use crate::render::installed_codex_plugin;
use crate::state::{State, TargetKind, target_id};

/// Valor heredado de un ajuste y de dónde sale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Inherited {
    /// Valor, o `None` si el cliente usa su valor por defecto interno.
    pub value: Option<String>,
    /// Explicación del origen para mostrarla tal cual.
    pub source: String,
}

/// Valores heredados del agente principal de un cliente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClientDefaults {
    /// Modelo.
    pub model: Inherited,
    /// Esfuerzo.
    pub effort: Inherited,
}

/// Lo que heredaría cada cliente y lo que hace falta para delegar en Codex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NativeDefaults {
    /// Claude Code.
    pub claude: ClientDefaults,
    /// Codex.
    pub codex: ClientDefaults,
    /// Plugin oficial de Codex instalado en Claude Code (`codex@…`), si lo hay.
    pub codex_plugin: Option<String>,
}

/// Lee los valores heredados de ambos clientes.
pub fn native_defaults(paths: &Paths) -> NativeDefaults {
    let state = State::load(&paths.state_file()).unwrap_or_default();
    let claude_settings = paths.claude_dir.join("settings.json");
    let codex_config = paths.codex_dir.join("config.toml");
    let claude_json = load_json(&claude_settings).ok().flatten();
    let codex_toml = load_toml(&codex_config).ok().flatten();

    let claude_value = |key: &str| {
        claude_json
            .as_ref()
            .and_then(|doc| doc.get(key))
            .and_then(|v| v.as_str())
            .map(str::to_string)
    };
    let codex_value = |key: &str| {
        codex_toml
            .as_ref()
            .and_then(|doc| toml_get(doc, &[key.to_string()]))
            .and_then(|v| v.as_str().map(str::to_string))
    };

    let mut claude_effort = inherited(
        &state,
        TargetKind::JsonEntry,
        &claude_settings,
        "effortLevel",
        claude_value("effortLevel"),
        pick(
            "por defecto del modelo en Claude Code",
            "the model's default in Claude Code",
        ),
    );
    // La variable de entorno manda sobre settings.json (documentado por Claude Code).
    if let Ok(env) = std::env::var("CLAUDE_CODE_EFFORT_LEVEL")
        && !env.trim().is_empty()
        && env != "auto"
        && env != "unset"
    {
        claude_effort = Inherited {
            value: Some(env),
            source: pick(
                "variable de entorno CLAUDE_CODE_EFFORT_LEVEL",
                "environment variable CLAUDE_CODE_EFFORT_LEVEL",
            )
            .into(),
        };
    }

    NativeDefaults {
        claude: ClientDefaults {
            model: inherited(
                &state,
                TargetKind::JsonEntry,
                &claude_settings,
                "model",
                claude_value("model"),
                pick("por defecto de Claude Code", "the Claude Code default"),
            ),
            effort: claude_effort,
        },
        codex: ClientDefaults {
            model: inherited(
                &state,
                TargetKind::TomlEntry,
                &codex_config,
                "model",
                codex_value("model"),
                pick("por defecto de Codex", "the Codex default"),
            ),
            effort: inherited(
                &state,
                TargetKind::TomlEntry,
                &codex_config,
                "model_reasoning_effort",
                codex_value("model_reasoning_effort"),
                pick(
                    "por defecto del modelo en Codex",
                    "the model's default in Codex",
                ),
            ),
        },
        codex_plugin: installed_codex_plugin(paths),
    }
}

/// Valor heredado de una clave: el previo a Reins si la gestiona, si no el actual.
fn inherited(
    state: &State,
    kind: TargetKind,
    file: &Path,
    key: &str,
    current: Option<String>,
    fallback: &str,
) -> Inherited {
    let shown = short(file);
    if let Some(entry) = state
        .entries
        .get(&target_id(kind, file, &[key.to_string()]))
    {
        let previous = entry
            .previous
            .as_ref()
            .and_then(|v| v.as_str())
            .map(str::to_string);
        return Inherited {
            source: match &previous {
                Some(_) => tr!(
                    "{shown}, antes de que Reins lo gestionara",
                    "{shown}, before Reins managed it"
                ),
                None => fallback.to_string(),
            },
            value: previous,
        };
    }
    match current {
        Some(value) => Inherited {
            value: Some(value),
            source: shown,
        },
        None => Inherited {
            value: None,
            source: fallback.to_string(),
        },
    }
}

/// Ruta con `~` para mostrarla.
fn short(path: &Path) -> String {
    match crate::paths::process_home() {
        Some(home) => crate::paths::with_tilde(&home, path),
        None => path.display().to_string(),
    }
}

/// Nombre del cliente para los textos.
pub fn client_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "Claude Code",
        Provider::Codex => "Codex",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_current_values_and_previous_when_managed() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        std::fs::create_dir_all(&paths.claude_dir).unwrap();
        std::fs::create_dir_all(&paths.codex_dir).unwrap();
        std::fs::write(
            paths.claude_dir.join("settings.json"),
            "{\"model\": \"opus\"}",
        )
        .unwrap();
        std::fs::write(
            paths.codex_dir.join("config.toml"),
            "model = \"gpt-x\"\nmodel_reasoning_effort = \"high\"\n",
        )
        .unwrap();
        let defaults = native_defaults(&paths);
        assert_eq!(defaults.claude.model.value.as_deref(), Some("opus"));
        assert_eq!(defaults.codex.effort.value.as_deref(), Some("high"));
        // Sin variable de entorno (o con «auto»/«unset»), no hay esfuerzo heredado.
        let from_env = std::env::var("CLAUDE_CODE_EFFORT_LEVEL")
            .is_ok_and(|v| !v.trim().is_empty() && v != "auto" && v != "unset");
        assert_eq!(defaults.claude.effort.value.is_some(), from_env);

        // Si Reins gestiona el modelo de Codex, lo heredado es el valor anterior.
        let mut state = State::default();
        let file = paths.codex_dir.join("config.toml");
        state.entries.insert(
            target_id(TargetKind::TomlEntry, &file, &["model".to_string()]),
            crate::state::Entry {
                provider: Provider::Codex,
                kind: TargetKind::TomlEntry,
                path: file,
                key: vec!["model".into()],
                hash: String::new(),
                previous: Some(serde_json::json!("gpt-antes")),
                label: "modelo".into(),
            },
        );
        std::fs::create_dir_all(paths.reins_home.clone()).unwrap();
        state.save(&paths.state_file()).unwrap();
        let defaults = native_defaults(&paths);
        assert_eq!(defaults.codex.model.value.as_deref(), Some("gpt-antes"));
        assert!(defaults.codex.model.source.contains("antes de que Reins"));
    }

    #[test]
    fn managed_key_without_previous_value_uses_the_client_default() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        let file = paths.claude_dir.join("settings.json");
        let mut state = State::default();
        state.entries.insert(
            target_id(TargetKind::JsonEntry, &file, &["model".to_string()]),
            crate::state::Entry {
                provider: Provider::Claude,
                kind: TargetKind::JsonEntry,
                path: file.clone(),
                key: vec!["model".into()],
                hash: String::new(),
                previous: None,
                label: "modelo".into(),
            },
        );
        let found = inherited(
            &state,
            TargetKind::JsonEntry,
            &file,
            "model",
            Some("actual".into()),
            "por defecto",
        );
        assert_eq!(found.value, None);
        assert_eq!(found.source, "por defecto");
        let found = inherited(&state, TargetKind::JsonEntry, &file, "otra", None, "x");
        assert_eq!((found.value, found.source.as_str()), (None, "x"));
        assert_eq!(client_name(Provider::Codex), "Codex");
    }

    #[test]
    fn paths_under_home_are_shown_with_a_tilde() {
        // Solo transforma texto: no lee ni escribe en la carpeta personal.
        let home = crate::paths::process_home().unwrap();
        assert_eq!(
            short(&home.join(".claude/settings.json")),
            "~/.claude/settings.json"
        );
        assert_eq!(short(Path::new("/otra/ruta")), "/otra/ruta");
    }

    /// Variable que convierte la prueba siguiente en el proceso hijo que comprueba el valor.
    const CHILD: &str = "REINS_TEST_EFFORT_CHILD";

    /// `CLAUDE_CODE_EFFORT_LEVEL` manda sobre `settings.json`, salvo `auto`/`unset`. Cambiar
    /// el entorno del propio proceso exigiría `unsafe`, así que la prueba se relanza a sí
    /// misma (el binario de pruebas, nunca un cliente real) con la variable fijada.
    #[test]
    fn effort_variable_wins_over_settings() {
        if let Some(expected) = std::env::var_os(CHILD) {
            let dir = tempfile::tempdir().unwrap();
            let paths = Paths::for_home(dir.path());
            std::fs::create_dir_all(&paths.claude_dir).unwrap();
            std::fs::write(
                paths.claude_dir.join("settings.json"),
                "{\"effortLevel\": \"low\"}",
            )
            .unwrap();
            let effort = native_defaults(&paths).claude.effort;
            assert_eq!(effort.value.as_deref(), expected.to_str());
            let from_env = effort.source.contains("CLAUDE_CODE_EFFORT_LEVEL");
            assert_eq!(from_env, expected != "low", "{}", effort.source);
            return;
        }
        for (variable, expected) in [("xhigh", "xhigh"), ("auto", "low"), ("unset", "low")] {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "resolve::tests::effort_variable_wins_over_settings",
                    "--test-threads=1",
                ])
                .env(CHILD, expected)
                .env("CLAUDE_CODE_EFFORT_LEVEL", variable)
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success(), "{variable}: {stdout}");
            assert!(stdout.contains("1 passed"), "{variable}: {stdout}");
        }
    }
}
