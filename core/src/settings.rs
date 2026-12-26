//! Ajustes globales del usuario (`settings.toml`) y seguridad efectiva.
//!
//! Los ajustes de seguridad del usuario se combinan con los de la política corporativa:
//! cada campo que define la política gana y queda bloqueado para el usuario.

use crate::tr;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil::{read_optional, write_atomic};
use crate::layer::{Layer, Provider, SecurityLevel, SecurityPolicy};
use crate::paths::Paths;

/// Contenido de `settings.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Perfil que actúa como capa personal.
    pub active_profile: Option<String>,
    /// Perfil corporativo activo (`corporate/<id>/`); ausente, ninguno.
    pub active_corporate: Option<String>,
    /// Último agente elegido para el asistente y las revisiones.
    pub last_agent: Option<Provider>,
    /// Archivo donde se guardan los valores de las variables de entorno (por defecto,
    /// `$REINS_HOME/env`). Puede ser un `.env` que ya cargue tu shell.
    pub env_file: Option<std::path::PathBuf>,
    /// Idioma de los mensajes; ausente, el del sistema.
    pub language: Option<crate::i18n::Lang>,
    /// Ajustes de seguridad del usuario.
    #[serde(default, skip_serializing_if = "SecurityPolicy::is_empty")]
    pub security: SecurityPolicy,
}

impl Settings {
    /// Lee los ajustes; si no existen devuelve los predeterminados.
    ///
    /// # Errors
    /// Devuelve error si el archivo existe pero no es válido.
    pub fn load(paths: &Paths) -> Result<Settings> {
        let path = paths.settings_file();
        match read_optional(&path)? {
            Some(text) => toml::from_str(&text).map_err(|e| Error::parse(&path, e.to_string())),
            None => Ok(Settings::default()),
        }
    }

    /// Guarda los ajustes de forma atómica.
    ///
    /// # Errors
    /// Devuelve error si no se puede escribir.
    pub fn save(&self, paths: &Paths) -> Result<()> {
        let path = paths.settings_file();
        let text = toml::to_string_pretty(self).map_err(|e| Error::parse(&path, e.to_string()))?;
        write_atomic(&path, text.as_bytes())
    }
}

/// Seguridad que se aplica de verdad, con los campos que bloquea la política.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EffectiveSecurity {
    /// Nivel de exigencia.
    pub level: SecurityLevel,
    /// Scripts sin revisión.
    pub allow_scripts: bool,
    /// Llamadas de red sin revisión.
    pub allow_network: bool,
    /// Dominios permitidos.
    pub allowed_domains: Vec<String>,
    /// Revisión con agente.
    pub agent_review: bool,
    /// Agente que revisa.
    pub reviewer: Option<Provider>,
    /// Campos fijados por la política corporativa.
    pub locked: Vec<String>,
}

impl Default for EffectiveSecurity {
    fn default() -> Self {
        EffectiveSecurity {
            level: SecurityLevel::Standard,
            allow_scripts: false,
            allow_network: false,
            allowed_domains: Vec::new(),
            agent_review: false,
            reviewer: None,
            locked: Vec::new(),
        }
    }
}

/// Combina los ajustes del usuario con los de la política corporativa.
pub fn effective_security(user: &SecurityPolicy, corporate: Option<&Layer>) -> EffectiveSecurity {
    let empty = SecurityPolicy::default();
    let corp = corporate.map(|c| &c.security).unwrap_or(&empty);
    let mut locked = Vec::new();
    let mut take = |name: &str, is_set: bool| {
        if is_set {
            locked.push(name.to_string());
        }
    };
    take("level", corp.level.is_some());
    take("allow_scripts", corp.allow_scripts.is_some());
    take("allow_network", corp.allow_network.is_some());
    take("allowed_domains", corp.allowed_domains.is_some());
    take("agent_review", corp.agent_review.is_some());
    take("reviewer", corp.reviewer.is_some());

    let defaults = EffectiveSecurity::default();
    EffectiveSecurity {
        level: corp.level.or(user.level).unwrap_or(defaults.level),
        allow_scripts: corp
            .allow_scripts
            .or(user.allow_scripts)
            .unwrap_or(defaults.allow_scripts),
        allow_network: corp
            .allow_network
            .or(user.allow_network)
            .unwrap_or(defaults.allow_network),
        allowed_domains: corp
            .allowed_domains
            .clone()
            .or_else(|| user.allowed_domains.clone())
            .unwrap_or_default(),
        agent_review: corp
            .agent_review
            .or(user.agent_review)
            .unwrap_or(defaults.agent_review),
        reviewer: corp.reviewer.or(user.reviewer),
        locked,
    }
}

/// Cambia los ajustes de seguridad del usuario, rechazando los campos bloqueados.
///
/// # Errors
/// Se niega si se intenta cambiar un campo que fija la política corporativa.
pub fn update_security(
    paths: &Paths,
    new: SecurityPolicy,
    corporate: Option<&Layer>,
) -> Result<()> {
    let current = effective_security(&new, corporate);
    let mut settings = Settings::load(paths)?;
    let previous = &settings.security;
    let changed_locked: Vec<&String> = current
        .locked
        .iter()
        .filter(|field| field_differs(field, previous, &new))
        .collect();
    if !changed_locked.is_empty() {
        return Err(Error::Refused(tr!(
            "la política corporativa fija estos ajustes: {}",
            "the corporate policy sets these settings: {}",
            changed_locked
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    settings.security = new;
    settings.save(paths)
}

/// `true` si el campo cambia entre dos versiones de los ajustes del usuario.
fn field_differs(field: &str, a: &SecurityPolicy, b: &SecurityPolicy) -> bool {
    match field {
        "level" => a.level != b.level,
        "allow_scripts" => a.allow_scripts != b.allow_scripts,
        "allow_network" => a.allow_network != b.allow_network,
        "allowed_domains" => a.allowed_domains != b.allowed_domains,
        "agent_review" => a.agent_review != b.agent_review,
        "reviewer" => a.reviewer != b.reviewer,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corporate_fields_win_and_are_locked() {
        let user = SecurityPolicy {
            level: Some(SecurityLevel::Permissive),
            allow_scripts: Some(true),
            ..Default::default()
        };
        let corporate = Layer {
            schema: 1,
            security: SecurityPolicy {
                level: Some(SecurityLevel::Strict),
                ..Default::default()
            },
            ..Default::default()
        };
        let eff = effective_security(&user, Some(&corporate));
        assert_eq!(eff.level, SecurityLevel::Strict);
        assert!(eff.allow_scripts);
        assert_eq!(eff.locked, vec!["level".to_string()]);
    }

    #[test]
    fn refuses_to_change_locked_fields() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        let corporate = Layer {
            schema: 1,
            security: SecurityPolicy {
                allow_network: Some(false),
                ..Default::default()
            },
            ..Default::default()
        };
        let attempt = SecurityPolicy {
            allow_network: Some(true),
            ..Default::default()
        };
        assert!(update_security(&paths, attempt, Some(&corporate)).is_err());
        let allowed = SecurityPolicy {
            agent_review: Some(true),
            ..Default::default()
        };
        update_security(&paths, allowed, Some(&corporate)).unwrap();
        assert_eq!(
            Settings::load(&paths).unwrap().security.agent_review,
            Some(true)
        );
    }

    #[test]
    fn every_locked_field_is_compared() {
        let base = SecurityPolicy::default();
        let changed = SecurityPolicy {
            level: Some(SecurityLevel::Strict),
            allow_scripts: Some(true),
            allow_network: Some(true),
            allowed_domains: Some(vec!["example.com".into()]),
            agent_review: Some(true),
            reviewer: Some(Provider::Codex),
        };
        for field in [
            "level",
            "allow_scripts",
            "allow_network",
            "allowed_domains",
            "agent_review",
            "reviewer",
        ] {
            assert!(field_differs(field, &base, &changed), "{field}");
            assert!(!field_differs(field, &changed, &changed), "{field}");
        }
        assert!(!field_differs("desconocido", &base, &changed));
        // Con todo fijado por la política, el efectivo es el corporativo y no se cambia nada.
        let corporate = Layer {
            schema: 1,
            security: changed.clone(),
            ..Default::default()
        };
        let eff = effective_security(&base, Some(&corporate));
        assert_eq!(eff.locked.len(), 6);
        assert_eq!(eff.reviewer, Some(Provider::Codex));
        assert_eq!(eff.allowed_domains, vec!["example.com".to_string()]);
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        let err = update_security(&paths, changed, Some(&corporate))
            .unwrap_err()
            .to_string();
        assert!(err.contains("level") && err.contains("reviewer"), "{err}");
        assert!(!paths.settings_file().exists());
    }

    #[test]
    fn invalid_settings_file_is_an_error() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        std::fs::create_dir_all(&paths.reins_home).unwrap();
        std::fs::write(paths.settings_file(), "campo_desconocido = 1\n").unwrap();
        assert!(Settings::load(&paths).is_err());
    }
}
