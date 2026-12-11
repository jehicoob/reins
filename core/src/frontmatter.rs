//! Lector mínimo del frontmatter YAML de `SKILL.md` y de los subagentes de Claude Code.
//!
//! No es un analizador YAML completo: cubre lo que usan esos archivos (pares de primer
//! nivel, escalares en varias líneas, listas y booleanos/enteros) y marca como
//! [`Value::Nested`] cualquier otra estructura, para que quien lo use decida si puede
//! continuar. Ver `docs/spec/13-explorador-y-subagentes.md`.

/// Valor de una clave de primer nivel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// Texto (escalar plano, entre comillas o en bloque `|` / `>`).
    Text(String),
    /// `true` o `false` sin comillas.
    Bool(bool),
    /// Entero sin comillas.
    Int(i64),
    /// Lista en bloque (`- x`) o en línea (`[a, b]`) de escalares.
    List(Vec<String>),
    /// Mapa anidado u otra estructura que este lector no interpreta.
    Nested,
}

impl Value {
    /// Representación textual para mostrar o comparar (`Nested` queda vacío).
    pub fn display(&self) -> String {
        match self {
            Value::Text(text) => text.clone(),
            Value::Bool(value) => value.to_string(),
            Value::Int(value) => value.to_string(),
            Value::List(items) => items.join(", "),
            Value::Nested => String::new(),
        }
    }
}

/// Frontmatter leído y cuerpo del documento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frontmatter {
    /// Claves de primer nivel en el orden del archivo.
    pub entries: Vec<(String, Value)>,
    /// Texto que sigue al cierre `---`.
    pub body: String,
}

impl Frontmatter {
    /// Valor de una clave, si existe.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

/// Estado de la clave que se está leyendo.
enum Pending {
    /// Escalar que puede continuar en las líneas siguientes.
    Scalar(String),
    /// Bloque `|` (literal) o `>` (plegado).
    Block { literal: bool, lines: Vec<String> },
    /// Clave sin valor en su línea: lista, mapa o vacío.
    Empty,
    /// Lista en bloque.
    List(Vec<String>),
    /// Estructura no interpretada.
    Nested,
}

/// Lee el frontmatter. Devuelve `None` si el texto no empieza por `---` o no lo cierra.
pub fn parse(text: &str) -> Option<Frontmatter> {
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return None;
    }
    let mut header = Vec::new();
    let mut closed = false;
    for line in lines.by_ref() {
        if line.trim_end() == "---" {
            closed = true;
            break;
        }
        header.push(line);
    }
    if !closed {
        return None;
    }
    let body = lines.collect::<Vec<_>>().join("\n");
    let body = body.trim_start_matches('\n').to_string();

    let mut entries = Vec::new();
    let mut current: Option<(String, Pending)> = None;
    for line in header {
        let top_level = !line.starts_with(' ') && !line.starts_with('\t');
        let trimmed = line.trim();
        if top_level && trimmed.starts_with('#') {
            continue;
        }
        if top_level && !trimmed.is_empty() {
            // Las listas pueden ir al mismo nivel que su clave (`skills:\n- x`).
            if let Some(item) = list_item(trimmed)
                && let Some((_, pending)) = current.as_mut()
                && matches!(pending, Pending::Empty | Pending::List(_))
            {
                push_item(pending, item);
                continue;
            }
            if let Some((key, pending)) = current.take() {
                entries.push((key, finish(pending)));
            }
            current = trimmed.split_once(':').map(|(key, raw)| {
                let key = key.trim().to_string();
                (key, start(raw.trim()))
            });
            continue;
        }
        let Some((_, pending)) = current.as_mut() else {
            continue;
        };
        match pending {
            Pending::Scalar(text) => {
                if !trimmed.is_empty() {
                    text.push(' ');
                    text.push_str(trimmed);
                }
            }
            Pending::Block { lines, .. } => lines.push(line.to_string()),
            Pending::Empty | Pending::List(_) => match list_item(trimmed) {
                Some(item) => push_item(pending, item),
                None if trimmed.is_empty() => {}
                None => *pending = Pending::Nested,
            },
            Pending::Nested => {}
        }
    }
    if let Some((key, pending)) = current {
        entries.push((key, finish(pending)));
    }
    Some(Frontmatter { entries, body })
}

/// Contenido de un elemento `- x`, si la línea lo es.
fn list_item(trimmed: &str) -> Option<&str> {
    if trimmed == "-" {
        return Some("");
    }
    trimmed.strip_prefix("- ")
}

fn push_item(pending: &mut Pending, item: &str) {
    let value = unquote(item.trim());
    match pending {
        Pending::List(items) => items.push(value),
        _ => *pending = Pending::List(vec![value]),
    }
}

fn start(raw: &str) -> Pending {
    match raw {
        "" => Pending::Empty,
        "|" | "|-" | "|+" => Pending::Block {
            literal: true,
            lines: Vec::new(),
        },
        ">" | ">-" | ">+" => Pending::Block {
            literal: false,
            lines: Vec::new(),
        },
        _ => Pending::Scalar(raw.to_string()),
    }
}

fn finish(pending: Pending) -> Value {
    match pending {
        Pending::Empty => Value::Text(String::new()),
        Pending::List(items) => Value::List(items),
        Pending::Nested => Value::Nested,
        Pending::Block { literal, lines } => Value::Text(block(literal, &lines)),
        Pending::Scalar(raw) => scalar(&raw),
    }
}

/// Une un bloque quitando la sangría común; `>` pliega las líneas en espacios.
fn block(literal: bool, lines: &[String]) -> String {
    let indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let cut: Vec<&str> = lines
        .iter()
        .map(|l| l.get(indent..).unwrap_or("").trim_end())
        .collect();
    let text = if literal {
        cut.join("\n")
    } else {
        // Plegado: líneas seguidas se unen con espacio; una línea vacía es un salto.
        let mut out = String::new();
        for line in cut {
            if line.is_empty() {
                out.push('\n');
            } else {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push(' ');
                }
                out.push_str(line);
            }
        }
        out
    };
    text.trim_end().to_string()
}

fn scalar(raw: &str) -> Value {
    let raw = raw.trim();
    if raw.starts_with('[') && raw.ends_with(']') {
        let inner = &raw[1..raw.len() - 1];
        let items = split_flow(inner)
            .into_iter()
            .map(|s| unquote(s.trim()))
            .filter(|s| !s.is_empty())
            .collect();
        return Value::List(items);
    }
    if raw.starts_with('{') {
        return Value::Nested;
    }
    match raw {
        "true" => return Value::Bool(true),
        "false" => return Value::Bool(false),
        _ => {}
    }
    if let Ok(number) = raw.parse::<i64>() {
        return Value::Int(number);
    }
    Value::Text(unquote(raw))
}

/// Parte el interior de una lista en línea por las comas que no están entre comillas.
fn split_flow(inner: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, c) in inner.char_indices() {
        match (quote, c) {
            (Some('"'), _) if escaped => escaped = false,
            (Some('"'), '\\') => escaped = true,
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, ',') => {
                out.push(&inner[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&inner[start..]);
    out
}

/// Quita comillas: las dobles con escapes JSON, las simples con `''` como comilla.
fn unquote(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        return serde_json::from_str::<String>(raw)
            .unwrap_or_else(|_| raw[1..raw.len() - 1].to_string());
    }
    if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        return raw[1..raw.len() - 1].replace("''", "'");
    }
    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str, key: &str) -> Value {
        parse(text).unwrap().get(key).cloned().unwrap()
    }

    #[test]
    fn multiline_plain_scalar_is_folded() {
        let text = "---\nname: demo\ndescription: Primera parte,\n  segunda parte.\nmodel: inherit\n---\nCuerpo\n";
        assert_eq!(
            value(text, "description"),
            Value::Text("Primera parte, segunda parte.".into())
        );
        assert_eq!(value(text, "model"), Value::Text("inherit".into()));
        assert_eq!(parse(text).unwrap().body, "Cuerpo");
    }

    #[test]
    fn lists_blocks_and_scalars() {
        let text = "---\nskills:\n- uno\n- \"dos\"\ntools: [Read, 'Bash']\nflow: [\"a, b\", 'c, d', \"e\\\" f\"]\nlit: |\n  a\n  b\nfold: >-\n  c\n  d\nflag: true\nn: 3\nmeta:\n  nested: x\n---\n";
        assert_eq!(
            value(text, "skills"),
            Value::List(vec!["uno".into(), "dos".into()])
        );
        assert_eq!(
            value(text, "tools"),
            Value::List(vec!["Read".into(), "Bash".into()])
        );
        assert_eq!(
            value(text, "flow"),
            Value::List(vec!["a, b".into(), "c, d".into(), "e\" f".into()])
        );
        assert_eq!(value(text, "lit"), Value::Text("a\nb".into()));
        assert_eq!(value(text, "fold"), Value::Text("c d".into()));
        assert_eq!(value(text, "flag"), Value::Bool(true));
        assert_eq!(value(text, "n"), Value::Int(3));
        assert_eq!(value(text, "meta"), Value::Nested);
    }

    #[test]
    fn quoted_scalars_and_missing_frontmatter() {
        let text = "---\na: \"con \\\"comillas\\\"\"\nb: 'it''s'\nc: \"true\"\n---\n";
        assert_eq!(value(text, "a"), Value::Text("con \"comillas\"".into()));
        assert_eq!(value(text, "b"), Value::Text("it's".into()));
        assert_eq!(value(text, "c"), Value::Text("true".into()));
        assert!(parse("sin frontmatter").is_none());
        assert!(parse("---\na: b\n").is_none());
    }

    #[test]
    fn display_values_and_edge_lines() {
        assert_eq!(Value::Bool(false).display(), "false");
        assert_eq!(Value::Int(-4).display(), "-4");
        assert_eq!(Value::List(vec!["a".into(), "b".into()]).display(), "a, b");
        assert_eq!(Value::Nested.display(), "");

        let text = "---\n  sangrada antes de cualquier clave\n# comentario\nvacia:\nlista:\n  -\n  - x\n\nlarga: uno\n\n  dos\nmapa:\n  a: 1\n  b: 2\nobjeto: {a: 1}\nno: false\nplegado: >\n  a\n\n  b\nmal: \"\\q\"\n---\n";
        let front = parse(text).unwrap();
        assert_eq!(front.get("vacia"), Some(&Value::Text(String::new())));
        assert_eq!(
            front.get("lista"),
            Some(&Value::List(vec![String::new(), "x".into()]))
        );
        assert_eq!(front.get("larga"), Some(&Value::Text("uno dos".into())));
        assert_eq!(front.get("mapa"), Some(&Value::Nested));
        assert_eq!(front.get("objeto"), Some(&Value::Nested));
        assert_eq!(front.get("no"), Some(&Value::Bool(false)));
        assert_eq!(front.get("plegado"), Some(&Value::Text("a\nb".into())));
        // Un escape no válido se deja tal cual, sin comillas.
        assert_eq!(front.get("mal"), Some(&Value::Text("\\q".into())));
        assert!(front.get("comentario").is_none());
        assert!(front.get("no-existe").is_none());
        let empty = parse("---\n---\nCuerpo").unwrap();
        assert!(empty.entries.is_empty());
        assert_eq!(empty.body, "Cuerpo");
    }
}
