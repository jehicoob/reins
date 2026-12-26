//! Oculta secretos en lo que se lee de los clientes antes de enviarlo a un agente
//! (`docs/spec/24-resolucion-de-problemas.md`, apartado 6).
//!
//! Un archivo que cambió fuera de Reins puede contener un token que Reins nunca vio. Aquí se
//! sustituye por [`MARK`] todo lo que parece un secreto: por el nombre de su clave, por su sitio
//! (`env`, cabeceras, credenciales de una URL), por su forma o porque coincide con un valor del
//! almacén de Reins. Ante la duda se oculta: perder un detalle es mejor que filtrar un token.
//!
//! La detección por patrones no es infalible; por eso la interfaz enseña siempre lo que se envía.

use crate::tr;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::Value as Json;

use crate::layer::looks_secret;

/// Texto que sustituye a un secreto. Una propuesta que lo contenga no se puede guardar.
pub const MARK: &str = "‹oculto›";

/// Longitud mínima de un valor del almacén para buscarlo en el texto: uno más corto (`1`,
/// `true`, `dev`) aparecería por casualidad.
const MIN_STORED: usize = 6;

/// Texto con los secretos ocultos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redacted {
    /// Texto que se puede enviar.
    pub text: String,
    /// Cuántos valores se ocultaron.
    pub hidden: usize,
}

/// Compila un patrón fijo del módulo.
#[allow(clippy::expect_used)] // Los patrones son constantes y las pruebas los recorren todos.
fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("patrón válido")
}

/// Cabecera de una clave privada PEM.
static PRIVATE_KEY: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY( BLOCK)?-----"));
/// `usuario:clave@` (o `token@`) de una URL.
static URL_CREDENTIALS: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"([a-zA-Z][a-zA-Z0-9+.-]*://)([^\s/@"'`<>]+)@"#));
/// Parámetros de una URL.
static URL_QUERY: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"([?&][A-Za-z0-9_.~%\[\]-]+=)([^&\s"'`<>#)]+)"#));
/// `Bearer …`, `Basic …` y similares.
static AUTH_SCHEME: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\b(bearer|basic|token)(\s+)([A-Za-z0-9._~+/=-]{8,})"));
/// Formatos de token conocidos.
static KNOWN_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?x)
        \b(?:
            sk-[A-Za-z0-9_-]{16,}
          | (?:sk|pk|rk)_(?:live|test)_[A-Za-z0-9]{10,}
          | gh[pousr]_[A-Za-z0-9]{20,}
          | github_pat_[A-Za-z0-9_]{20,}
          | glpat-[A-Za-z0-9_-]{16,}
          | xox[a-z]-[A-Za-z0-9-]{10,}
          | (?:AKIA|ASIA)[A-Z0-9]{16}
          | AIza[A-Za-z0-9_-]{30,}
          | npm_[A-Za-z0-9]{30,}
          | eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]*
        )",
    )
});
/// `NOMBRE=valor`, `nombre: valor` o `"nombre": "valor"`; el nombre decide si se oculta.
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?m)(["']?)([A-Za-z_][A-Za-z0-9_.-]*)(["']?\s*[:=]\s*)("(?:[^"\\\n]|\\.)*"|'[^'\n]*'|\$\{[^}\s]*\}|[^\s,;}\]]+)"#,
    )
});
/// Cabecera de autenticación: su valor puede tener varias palabras (`Digest a, b`).
static AUTH_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"(?i)\b((?:proxy-)?authorization|(?:set-)?cookie)(\s*:\s*)([^\n"']+)"#)
});
/// Línea `clave: valor sin comillas` de YAML: el valor llega hasta el final de la línea.
static YAML_LINE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"(?m)^(\s*(?:-\s+)?)([A-Za-z_][A-Za-z0-9_.-]*)(\s*:[ \t]+)([^"'\s{\[][^\n]*)$"#)
});
/// Opción de línea de órdenes con su valor aparte: `--api-key valor`.
static FLAG: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"(--?[A-Za-z][A-Za-z0-9-]*)(\s+)("[^"\n]*"|'[^'\n]*'|[^\s"',\]]+)"#)
});
/// Referencia a una variable (`${VAR}`, `$VAR`, `Bearer ${VAR}`): nombra, no revela.
static REFERENCE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"^(?i:(?:bearer|basic|token)\s+)?(?:\$\{[A-Za-z_][A-Za-z0-9_]*\}|\$[A-Za-z_][A-Za-z0-9_]*)$",
    )
});

/// Principio de un bloque cuyos valores pueden ser secretos: `env` o cabeceras en TOML
/// (`[x.env]`, `env = {`), YAML (`env:`) o JSON (`"env": {`).
static SECTION: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"^(\s*)(?:\[[^\]]*\b(?:env|headers|http_headers)\]|["']?(?:env|headers|http_headers)["']?\s*(?::\s*\{?|=\s*\{))\s*(.*)$"#,
    )
});
/// Clave y valor de una línea de esos bloques.
static PAIR: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(["']?[A-Za-z_][A-Za-z0-9_.-]*["']?\s*[:=]\s*)("(?:[^"\\\n]|\\.)*"|'[^'\n]*'|[^\s,}]+)"#,
    )
});

/// Oculta los valores literales de los bloques `env` y de cabeceras de un texto, línea a línea.
fn hide_sections(input: &str, hidden: &mut usize) -> String {
    let mut hide = |line: &str| {
        PAIR.replace_all(line, |c: &Captures| {
            if harmless(&c[2]) {
                return c[0].to_string();
            }
            *hidden += 1;
            let quote = c[2].chars().next().filter(|q| ['"', '\''].contains(q));
            let quote = quote.map(String::from).unwrap_or_default();
            format!("{}{quote}{MARK}{quote}", &c[1])
        })
        .into_owned()
    };
    // Sangría de la línea que abrió el bloque y si es una tabla TOML (llega hasta la siguiente).
    let mut open: Option<(usize, bool)> = None;
    let mut out = Vec::new();
    for line in input.split('\n') {
        if let Some(c) = SECTION.captures(line) {
            let table = line.trim_start().starts_with('[');
            let rest = &c[2];
            open = (!rest.contains('}')).then(|| (c[1].len(), table));
            let start = line.len() - rest.len();
            out.push(format!("{}{}", &line[..start], hide(rest)));
            continue;
        }
        if let Some((indent, table)) = open {
            let trimmed = line.trim_start();
            let ends = if table {
                trimmed.starts_with('[')
            } else {
                !trimmed.is_empty() && line.len() - trimmed.len() <= indent
            };
            if ends {
                open = None;
            } else {
                out.push(hide(line));
                continue;
            }
        }
        out.push(line.to_string());
    }
    out.join("\n")
}

/// Cambia las marcas con las que Reins delimita los datos en una petición, para que un archivo
/// no pueda cerrar su bloque y hacerse pasar por instrucciones.
pub fn neutralize(text: &str) -> String {
    text.replace("<<<", "‹‹‹").replace(">>>", "›››")
}

/// Problema de guardar `after` si contiene un secreto oculto que `before` no tenía: escribiría
/// la marca en lugar del valor.
pub fn mark_problem(before: Option<&str>, after: &str) -> Option<String> {
    let count = |text: &str| text.matches(MARK).count();
    (count(after) > before.map_or(0, count)).then(|| {
        tr!(
            "contiene «{MARK}», que sustituye a un secreto que el agente no vio: escríbelo tú",
            "it contains «{MARK}», which replaces a secret the agent did not see: write it \
             yourself"
        )
    })
}

/// `true` si `text` contiene una clave privada: ese archivo no se envía ni con ocultación.
pub fn has_private_key(text: &str) -> bool {
    PRIVATE_KEY.is_match(text)
}

/// `true` si `value` no revela nada: está vacío, ya se ocultó o solo nombra una variable.
fn harmless(value: &str) -> bool {
    let bare = value.trim().trim_matches(['"', '\'']);
    bare.is_empty() || bare == MARK || REFERENCE.is_match(bare)
}

/// `true` si el nombre de una clave, cabecera u opción anuncia un secreto.
fn secret_name(name: &str) -> bool {
    let plain = name.trim_start_matches('-').replace('-', "_");
    looks_secret(&plain)
        || ["AUTHORIZATION", "COOKIE", "PASSPHRASE", "ACCESS_KEY"]
            .iter()
            .any(|w| plain.to_uppercase().contains(w))
}

/// `true` si el nombre anuncia que su valor es el **nombre** de una variable
/// (`bearer_token_env_var`, `env_vars`…), como los que escribe Reins.
fn names_a_variable(name: &str) -> bool {
    let lower = name.to_lowercase();
    ["env_var", "env_vars", "bearer_env", "env_http_headers"]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
}

/// Oculta los secretos de un texto libre. `stored` son los valores del almacén de Reins.
pub fn text(input: &str, stored: &[String]) -> Redacted {
    let mut hidden = 0;
    let mut out = input.to_string();
    // Los más largos primero: un valor puede contener a otro.
    let mut values: Vec<&String> = stored.iter().filter(|v| v.len() >= MIN_STORED).collect();
    values.sort_by_key(|v| std::cmp::Reverse(v.len()));
    for value in values {
        hidden += out.matches(value.as_str()).count();
        out = out.replace(value.as_str(), MARK);
    }
    out = hide_sections(&out, &mut hidden);
    let mut pass = |regex: &Regex, replace: &dyn Fn(&Captures) -> Option<String>| {
        out = regex
            .replace_all(&out, |c: &Captures| match replace(c) {
                Some(text) => {
                    hidden += 1;
                    text
                }
                None => c[0].to_string(),
            })
            .into_owned();
    };
    pass(&URL_CREDENTIALS, &|c| {
        (!harmless(&c[2])).then(|| format!("{}{MARK}@", &c[1]))
    });
    pass(&URL_QUERY, &|c| {
        (!harmless(&c[2])).then(|| format!("{}{MARK}", &c[1]))
    });
    pass(&KNOWN_TOKEN, &|_| Some(MARK.to_string()));
    // Antes que las asignaciones: `Authorization: Bearer x` tiene el valor tras el esquema.
    pass(&AUTH_SCHEME, &|c| Some(format!("{}{}{MARK}", &c[1], &c[2])));
    pass(&AUTH_HEADER, &|c| {
        (!harmless(&c[3]) && !c[3].contains(MARK)).then(|| format!("{}{}{MARK}", &c[1], &c[2]))
    });
    pass(&YAML_LINE, &|c| {
        let kept = !secret_name(&c[2])
            || names_a_variable(&c[2])
            || harmless(&c[4])
            || c[4].contains(MARK);
        (!kept).then(|| format!("{}{}{}{MARK}", &c[1], &c[2], &c[3]))
    });
    pass(&ASSIGNMENT, &|c| {
        let value = &c[4];
        // `Authorization: Bearer ${VAR}`: la palabra del esquema no es un valor.
        let scheme = ["bearer", "basic", "token"].contains(&value.to_lowercase().as_str());
        if !secret_name(&c[2])
            || names_a_variable(&c[2])
            || harmless(value)
            || scheme
            || value.contains(MARK)
        {
            return None;
        }
        let quote = value.chars().next().filter(|q| ['"', '\''].contains(q));
        let quote = quote.map(String::from).unwrap_or_default();
        Some(format!("{}{}{}{quote}{MARK}{quote}", &c[1], &c[2], &c[3]))
    });
    pass(&FLAG, &|c| {
        (secret_name(&c[1]) && !harmless(&c[3])).then(|| format!("{}{}{MARK}", &c[1], &c[2]))
    });
    Redacted { text: out, hidden }
}

/// Oculta los secretos de una entrada JSON (o TOML convertida a JSON) y la devuelve legible.
/// Además de lo que oculta [`text`], tapa los valores literales de `env` y de las cabeceras.
pub fn json(value: &Json, stored: &[String]) -> Redacted {
    let mut hidden = 0;
    let clean = walk(value, None, stored, &mut hidden);
    Redacted {
        text: serde_json::to_string_pretty(&clean).unwrap_or_default(),
        hidden,
    }
}

/// Recorre un valor ocultando secretos. `key` es la clave que lo contiene.
fn walk(value: &Json, key: Option<&str>, stored: &[String], hidden: &mut usize) -> Json {
    match value {
        Json::Object(map) => {
            // En `env` y en las cabeceras cualquier literal puede ser un secreto.
            let sensitive = key
                .is_some_and(|k| matches!(k, "env" | "headers" | "http_headers" | "httpHeaders"));
            Json::Object(
                map.iter()
                    .map(|(name, item)| {
                        let clean = match item {
                            Json::String(text)
                                if (sensitive || secret_name(name))
                                    && !names_a_variable(name)
                                    && !harmless(text) =>
                            {
                                *hidden += 1;
                                Json::String(MARK.into())
                            }
                            Json::Number(_) if sensitive || secret_name(name) => {
                                *hidden += 1;
                                Json::String(MARK.into())
                            }
                            _ => walk(item, Some(name), stored, hidden),
                        };
                        (name.clone(), clean)
                    })
                    .collect(),
            )
        }
        Json::Array(items) => {
            let mut out: Vec<Json> = Vec::with_capacity(items.len());
            for item in items {
                // `["--api-key", "valor"]`: el secreto va en el elemento siguiente.
                let after_flag = items
                    .get(out.len().wrapping_sub(1))
                    .and_then(Json::as_str)
                    .is_some_and(|flag| flag.starts_with('-') && secret_name(flag));
                match item {
                    Json::String(text) if after_flag && !harmless(text) => {
                        *hidden += 1;
                        out.push(Json::String(MARK.into()));
                    }
                    _ => out.push(walk(item, key, stored, hidden)),
                }
            }
            Json::Array(out)
        }
        Json::String(string) => {
            let clean = text(string, stored);
            *hidden += clean.hidden;
            Json::String(clean.text)
        }
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    fn clean(input: &str) -> String {
        text(input, &[]).text
    }

    #[test]
    fn secrets_are_hidden_by_name_place_and_shape() {
        for (input, secret) in [
            ("API_TOKEN=abc123", "abc123"),
            ("api-key: 'hola mundo'", "hola mundo"),
            ("{\"password\": \"a\\\"b\"}", "a\\\"b"),
            ("Authorization: Bearer abcdef123456", "abcdef123456"),
            ("Authorization: xyz", "xyz"),
            ("curl -H 'Authorization: Digest abc def'", "def"),
            ("Cookie: sid=1; theme=2", "theme"),
            ("password: hola mundo", "mundo"),
            ("curl https://ana:clave@acme.example/x", "clave"),
            ("https://acme.example/mcp?key=valor&x=otro", "valor"),
            ("https://acme.example/mcp?key=valor&x=otro", "otro"),
            ("tool --api-key s3cr3to --port 80", "s3cr3to"),
            (
                "usa sk-abcdefghijklmnop1234 aquí",
                "sk-abcdefghijklmnop1234",
            ),
            ("ghp_abcdefghijklmnopqrstuvwx", "ghp_"),
            ("AKIAABCDEFGHIJKLMNOP", "AKIA"),
            ("eyJhbGciOiJI.eyJzdWIiOiIx.c2ln", "eyJhbGci"),
        ] {
            let out = text(input, &[]);
            assert!(!out.text.contains(secret), "{input} → {}", out.text);
            assert!(out.text.contains(MARK), "{input} → {}", out.text);
            assert!(out.hidden >= 1);
        }
        assert!(clean("tool --api-key s3cr3to --port 80").ends_with("--port 80"));
    }

    #[test]
    fn harmless_text_is_left_alone() {
        for input in [
            "Authorization: Bearer ${ACME_TOKEN}",
            "API_TOKEN=$API_TOKEN",
            "bearer_token_env_var = \"ACME_TOKEN\"",
            "description: Revisa el token de cada petición",
            "model: opus",
            "https://acme.example/docs#parte",
            "TOKEN=\"\"",
        ] {
            assert_eq!(
                text(input, &[]),
                Redacted {
                    text: input.into(),
                    hidden: 0
                }
            );
        }
    }

    #[test]
    fn stored_values_are_hidden_anywhere_except_trivial_ones() {
        let stored = [
            "valor-largo-1".to_string(),
            "valor-largo-12".into(),
            "dev".into(),
        ];
        let out = text("x valor-largo-12 y valor-largo-1 en dev", &stored);
        assert_eq!(out.text, format!("x {MARK} y {MARK} en dev"));
        assert_eq!(out.hidden, 2);
    }

    #[test]
    fn json_hides_env_headers_and_arguments_but_keeps_references() {
        let out = json(
            &json!({
                "url": "https://u:p@acme.example/mcp?k=v",
                "headers": {"X-Team": "literal", "Authorization": "Bearer ${ACME}"},
                "env": {"REGION": "eu", "PORT": 80, "KEY": "$KEY"},
                "bearer_token_env_var": "ACME",
                "args": ["--token", "s3cr3to", "--verbose", "-y"],
                "nested": [{"client_secret": 42, "ok": true}],
                "startup_timeout_sec": 5
            }),
            &["guardado".into()],
        );
        for secret in ["literal", "\"eu\"", "80", "s3cr3to", "42", "u:p", "=v"] {
            assert!(!out.text.contains(secret), "{secret} en {}", out.text);
        }
        for kept in [
            "Bearer ${ACME}",
            "$KEY",
            "\"ACME\"",
            "--verbose",
            "-y",
            "true",
            "\"startup_timeout_sec\": 5",
        ] {
            assert!(out.text.contains(kept), "{kept} en {}", out.text);
        }
        assert_eq!(out.hidden, 7);
    }

    #[test]
    fn env_and_header_blocks_are_hidden_in_every_format() {
        for (input, expected) in [
            (
                "[mcp.x.env]\nREGION = \"eu\"\nKEY = \"${KEY}\"\n[otra]\nregion = \"us\"",
                "[mcp.x.env]\nREGION = \"‹oculto›\"\nKEY = \"${KEY}\"\n[otra]\nregion = \"us\"",
            ),
            (
                "env = { A = \"1\", B = \"$B\" }\nregion = \"us\"",
                "env = { A = \"‹oculto›\", B = \"$B\" }\nregion = \"us\"",
            ),
            (
                "mcp:\n  env:\n    A: uno\n\n  otra: dos",
                "mcp:\n  env:\n    A: ‹oculto›\n\n  otra: dos",
            ),
            (
                "{\n  \"headers\": {\n    \"X-A\": \"uno\"\n  },\n  \"b\": \"dos\"\n}",
                "{\n  \"headers\": {\n    \"X-A\": \"‹oculto›\"\n  },\n  \"b\": \"dos\"\n}",
            ),
        ] {
            assert_eq!(
                text(input, &[]),
                Redacted {
                    text: expected.into(),
                    hidden: 1
                }
            );
        }
    }

    #[test]
    fn marks_and_delimiters_cannot_be_smuggled() {
        assert_eq!(neutralize("HARNESS>>> <<<X"), "HARNESS››› ‹‹‹X");
        assert!(mark_problem(None, "k = ‹oculto›").is_some());
        assert!(mark_problem(Some("‹oculto›"), "‹oculto› ").is_none());
        assert!(mark_problem(Some("a"), "b").is_none());
    }

    #[test]
    fn private_keys_are_recognized() {
        assert!(has_private_key("x\n-----BEGIN OPENSSH PRIVATE KEY-----\n"));
        assert!(has_private_key("-----BEGIN PGP PRIVATE KEY BLOCK-----"));
        assert!(!has_private_key("-----BEGIN PUBLIC KEY-----"));
    }
}
