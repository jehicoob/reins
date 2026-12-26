//! Idioma de los mensajes: español o inglés.
//!
//! Cada texto lleva sus dos versiones en el sitio donde se usa: [`tr!`](crate::tr) para los que
//! tienen argumentos, [`pick`] para los fijos y [`Text`] para las tablas de constantes. Así no
//! puede faltar una traducción y se revisan juntas.
//!
//! El idioma es del proceso y se decide al arrancar ([`init`]), por este orden: la variable
//! `REINS_LANG`, el elegido en los ajustes y el del sistema. Sin iniciar es español, que es lo
//! que esperan las pruebas del núcleo. El texto que Reins genera en los archivos de los clientes
//! (contratos y delegación) sigue el de los ajustes o el del sistema ([`generated`]): al
//! cambiarlo, el plan lo muestra como cambios.
//!
//! No se traducen los identificadores, los marcadores de los archivos ni los delimitadores de
//! las peticiones a un agente.

use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::paths::Paths;
use crate::settings::Settings;

/// Variable de entorno que fija el idioma (`es` o `en`) por encima de los ajustes.
pub const LANG_VAR: &str = "REINS_LANG";

/// Idioma de los mensajes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    /// Español.
    Es,
    /// Inglés.
    En,
}

impl Lang {
    /// Idioma de una etiqueta como `es-CO`, `es_ES.UTF-8` o `en`. Los que Reins no habla
    /// (también `C` y `POSIX`) se atienden en inglés.
    pub fn from_tag(tag: &str) -> Lang {
        let language = tag.split(['-', '_', '.', '@']).next().unwrap_or_default();
        if language.eq_ignore_ascii_case("es") {
            Lang::Es
        } else {
            Lang::En
        }
    }
}

/// Idioma del proceso: 0, español; 1, inglés.
static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Idioma del texto que se escribe en los archivos de los clientes (ver [`generated`]).
static GENERATED: AtomicU8 = AtomicU8::new(0);

thread_local! {
    /// Idioma de este hilo mientras dura [`with`].
    static OVERRIDE: Cell<Option<Lang>> = const { Cell::new(None) };
}

fn read(cell: &AtomicU8) -> Lang {
    match cell.load(Ordering::Relaxed) {
        0 => Lang::Es,
        _ => Lang::En,
    }
}

/// Idioma actual.
pub fn lang() -> Lang {
    OVERRIDE.get().unwrap_or_else(|| read(&CURRENT))
}

/// Ejecuta `f` en `lang`, solo en este hilo.
pub(crate) fn with<T>(lang: Lang, f: impl FnOnce() -> T) -> T {
    let before = OVERRIDE.replace(Some(lang));
    let out = f();
    OVERRIDE.set(before);
    out
}

/// Ejecuta `f`, que genera texto para los archivos de los clientes, en el idioma de los
/// ajustes o del sistema. No depende de `REINS_LANG`: si lo hiciera, la app y el CLI
/// escribirían versiones distintas del mismo archivo y cada uno vería cambios pendientes.
pub(crate) fn generated<T>(f: impl FnOnce() -> T) -> T {
    let lang = OVERRIDE.get().unwrap_or_else(|| read(&GENERATED));
    with(lang, f)
}

/// Decide el idioma: la variable de entorno, el ajuste o el del sistema.
fn resolve(var: Option<&str>, setting: Option<Lang>, system: Option<&str>) -> Lang {
    var.filter(|v| !v.is_empty())
        .map(Lang::from_tag)
        .or(setting)
        .unwrap_or_else(|| Lang::from_tag(system.unwrap_or_default()))
}

/// Fija el idioma del proceso según el entorno, los ajustes y el sistema. Unos ajustes
/// ilegibles no impiden arrancar: su error aparece al usarlos. Sin rutas, solo cuentan el
/// entorno y el sistema.
pub fn init(paths: Option<&Paths>) {
    let var = std::env::var(LANG_VAR).ok();
    let setting = paths.and_then(|p| Settings::load(p).ok()?.language);
    let system = sys_locale::get_locale();
    let store = |cell: &AtomicU8, var: Option<&str>| {
        let lang = resolve(var, setting, system.as_deref());
        cell.store(u8::from(lang == Lang::En), Ordering::Relaxed);
    };
    store(&CURRENT, var.as_deref());
    store(&GENERATED, None);
}

/// Idioma elegido y el que se usa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Choice {
    /// El de los ajustes; `None` es el del sistema.
    pub setting: Option<Lang>,
    /// El que se usa ahora.
    pub effective: Lang,
}

/// Idioma elegido en los ajustes y el efectivo.
///
/// # Errors
/// Devuelve error si los ajustes no se pueden leer.
pub fn choice(paths: &Paths) -> Result<Choice> {
    Ok(Choice {
        setting: Settings::load(paths)?.language,
        effective: lang(),
    })
}

/// Guarda el idioma elegido (`None`, el del sistema) y lo aplica al proceso.
///
/// # Errors
/// Devuelve error si los ajustes no se pueden leer o escribir.
pub fn choose(paths: &Paths, language: Option<Lang>) -> Result<Choice> {
    let mut settings = Settings::load(paths)?;
    if settings.language != language {
        settings.language = language;
        settings.save(paths)?;
    }
    init(Some(paths));
    choice(paths)
}

/// El texto en el idioma actual.
pub fn pick<'a>(es: &'a str, en: &'a str) -> &'a str {
    match lang() {
        Lang::Es => es,
        Lang::En => en,
    }
}

/// Texto en los dos idiomas, para tablas de constantes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text {
    es: &'static str,
    en: &'static str,
}

impl Text {
    /// Las dos versiones de un texto.
    pub const fn new(es: &'static str, en: &'static str) -> Text {
        Text { es, en }
    }

    /// La versión del idioma actual.
    pub fn get(self) -> &'static str {
        pick(self.es, self.en)
    }

    /// `text` sin esta terminación, en cualquiera de los dos idiomas.
    pub(crate) fn strip_from(self, text: &str) -> &str {
        text.strip_suffix(self.es)
            .or_else(|| text.strip_suffix(self.en))
            .unwrap_or(text)
    }

    /// `true` si `text` es una de las dos versiones.
    pub fn is(self, text: &str) -> bool {
        text == self.es || text == self.en
    }
}

/// `format!` con las dos versiones del texto: `tr!("falta {}", "{} is missing", name)`.
#[macro_export]
macro_rules! tr {
    ($es:literal, $en:literal $(, $($arg:tt)*)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::Es => ::std::format!($es $(, $($arg)*)?),
            $crate::i18n::Lang::En => ::std::format!($en $(, $($arg)*)?),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_map_to_a_language() {
        for tag in ["es", "es-CO", "es_ES.UTF-8", "ES"] {
            assert_eq!(Lang::from_tag(tag), Lang::Es, "{tag}");
        }
        for tag in ["en-US", "fr_FR", "C", "C.UTF-8", "", "est"] {
            assert_eq!(Lang::from_tag(tag), Lang::En, "{tag}");
        }
    }

    #[test]
    fn the_variable_wins_over_the_setting_and_the_system() {
        let es = Some(Lang::Es);
        assert_eq!(resolve(Some("en"), es, Some("es")), Lang::En);
        assert_eq!(resolve(Some(""), es, Some("en")), Lang::Es);
        assert_eq!(resolve(None, None, Some("es-MX")), Lang::Es);
        assert_eq!(resolve(None, None, None), Lang::En);
    }

    #[test]
    fn texts_follow_the_language() {
        const TEXT: Text = Text::new("hola", "hello");
        let both = || (tr!("falta {}", "{} is missing", 1), TEXT.get());
        assert_eq!(both(), ("falta 1".to_string(), "hola"));
        assert_eq!(with(Lang::En, both), ("1 is missing".to_string(), "hello"));
        assert_eq!(lang(), Lang::Es);
        assert!(TEXT.is("hello") && TEXT.is("hola") && !TEXT.is("adiós"));
    }
}
