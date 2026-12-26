//! Lectura y edición puntual de los formatos nativos: JSON, TOML y bloques Markdown.
//!
//! Estas funciones tocan solo la clave indicada y conservan el resto del archivo: el
//! orden de las claves JSON (gracias a `preserve_order`) y los comentarios TOML
//! (gracias a `toml_edit`).

use crate::i18n::pick;
use crate::tr;
use std::path::Path;

use serde_json::{Map, Value as Json};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, Value as TomlValue};

use crate::error::{Error, Result};
use crate::fsutil::read_optional;

/// Marca de inicio del bloque de instrucciones gestionado.
pub const BLOCK_BEGIN: &str = "<!-- reins:begin (gestionado por Reins; no editar a mano) -->";
/// Marca de fin del bloque de instrucciones gestionado.
pub const BLOCK_END: &str = "<!-- reins:end -->";

// ---------------------------------------------------------------- JSON

/// Lee un JSON. `Ok(None)` si el archivo no existe.
///
/// # Errors
/// Devuelve error si existe y no es JSON válido.
pub fn load_json(path: &Path) -> Result<Option<Json>> {
    let Some(text) = read_optional(path)? else {
        return Ok(None);
    };
    if text.trim().is_empty() {
        return Ok(Some(Json::Object(Map::new())));
    }
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| Error::parse(path, e.to_string()))
}

/// Devuelve el valor en la ruta de claves, si existe.
pub fn json_get<'a>(doc: &'a Json, key: &[String]) -> Option<&'a Json> {
    key.iter().try_fold(doc, |node, segment| node.get(segment))
}

/// Escribe `value` en la ruta de claves, creando los objetos intermedios.
///
/// # Errors
/// Devuelve error si un nodo intermedio existe y no es un objeto.
pub fn json_set(doc: &mut Json, key: &[String], value: Json) -> Result<()> {
    let Some((last, parents)) = key.split_last() else {
        return Err(Error::Refused(
            pick("ruta de claves vacía", "empty key path").into(),
        ));
    };
    let mut node = doc;
    for segment in parents {
        let object = node.as_object_mut().ok_or_else(|| {
            Error::Refused(tr!(
                "'{segment}' no está dentro de un objeto JSON",
                "'{segment}' is not inside a JSON object"
            ))
        })?;
        node = object
            .entry(segment.clone())
            .or_insert_with(|| Json::Object(Map::new()));
    }
    let object = node.as_object_mut().ok_or_else(|| {
        Error::Refused(tr!(
            "'{last}' no está dentro de un objeto JSON",
            "'{last}' is not inside a JSON object"
        ))
    })?;
    object.insert(last.clone(), value);
    Ok(())
}

/// Elimina la clave final de la ruta, si existe.
pub fn json_remove(doc: &mut Json, key: &[String]) {
    let Some((last, parents)) = key.split_last() else {
        return;
    };
    let mut node = doc;
    for segment in parents {
        match node.get_mut(segment) {
            Some(child) => node = child,
            None => return,
        }
    }
    if let Some(object) = node.as_object_mut() {
        object.shift_remove(last);
    }
}

/// Lista JSON en la ruta de claves, si existe.
pub fn json_array<'a>(doc: &'a Json, key: &[String]) -> Option<&'a Vec<Json>> {
    json_get(doc, key).and_then(|v| v.as_array())
}

/// Inserta un elemento en la lista de la ruta (creándola si falta) o reemplaza el elemento
/// cuya huella coincide con `replace_hash`.
///
/// # Errors
/// Devuelve error si la ruta existe y no es una lista.
pub fn json_array_upsert(
    doc: &mut Json,
    key: &[String],
    replace_hash: Option<&str>,
    value: Json,
) -> Result<()> {
    if json_get(doc, key).is_none() {
        json_set(doc, key, Json::Array(Vec::new()))?;
    }
    let mut node = doc;
    for segment in key {
        node = node.get_mut(segment).ok_or_else(|| {
            Error::Refused(tr!(
                "falta '{segment}' en el JSON",
                "'{segment}' is missing from the JSON"
            ))
        })?;
    }
    let list = node.as_array_mut().ok_or_else(|| {
        Error::Refused(tr!(
            "'{}' no es una lista JSON",
            "'{}' is not a JSON list",
            key.join(".")
        ))
    })?;
    let position = replace_hash.and_then(|hash| {
        list.iter()
            .position(|item| crate::fsutil::sha256_hex(item.to_string().as_bytes()) == hash)
    });
    match position {
        Some(index) => list[index] = value,
        None => list.push(value),
    }
    Ok(())
}

/// Quita de la lista el elemento cuya huella coincide; elimina la lista si queda vacía.
pub fn json_array_remove(doc: &mut Json, key: &[String], hash: &str) {
    let mut node = &mut *doc;
    for segment in key {
        match node.get_mut(segment) {
            Some(child) => node = child,
            None => return,
        }
    }
    if let Some(list) = node.as_array_mut() {
        list.retain(|item| crate::fsutil::sha256_hex(item.to_string().as_bytes()) != hash);
        if list.is_empty() {
            json_remove(doc, key);
            // Los objetos que solo contenían esa lista (por ejemplo `"hooks": {}` al quitar el
            // último hook) también se quitan, para devolver el archivo a como estaba.
            for depth in (1..key.len()).rev() {
                let parent = &key[..depth];
                if json_get(doc, parent)
                    .is_some_and(|v| v.as_object().is_some_and(|o| o.is_empty()))
                {
                    json_remove(doc, parent);
                } else {
                    break;
                }
            }
        }
    }
}

// ---------------------------------------------------------------- TOML

/// Lee un TOML editable. `Ok(None)` si el archivo no existe.
///
/// # Errors
/// Devuelve error si existe y no es TOML válido.
pub fn load_toml(path: &Path) -> Result<Option<DocumentMut>> {
    let Some(text) = read_optional(path)? else {
        return Ok(None);
    };
    text.parse::<DocumentMut>()
        .map(Some)
        .map_err(|e| Error::parse(path, e.to_string()))
}

/// Devuelve el valor de la ruta de claves convertido a JSON, si existe.
pub fn toml_get(doc: &DocumentMut, key: &[String]) -> Option<Json> {
    let mut item = doc.as_item();
    for segment in key {
        item = item.get(segment.as_str())?;
    }
    Some(item_to_json(item))
}

/// Escribe `value` en la ruta de claves, creando tablas intermedias implícitas.
///
/// Un objeto JSON en la última clave se escribe como tabla (`[a.b]`); los objetos
/// anidados dentro de él, como tablas en línea.
///
/// # Errors
/// Devuelve error si un nodo intermedio existe y no es una tabla.
pub fn toml_set(doc: &mut DocumentMut, key: &[String], value: &Json) -> Result<()> {
    let Some((last, parents)) = key.split_last() else {
        return Err(Error::Refused(
            pick("ruta de claves vacía", "empty key path").into(),
        ));
    };
    let mut table: &mut Table = doc.as_table_mut();
    for segment in parents {
        if !table.contains_key(segment) {
            let mut child = Table::new();
            child.set_implicit(true);
            table.insert(segment, Item::Table(child));
        }
        table = table
            .get_mut(segment)
            .and_then(Item::as_table_mut)
            .ok_or_else(|| {
                Error::Refused(tr!(
                    "'{segment}' no es una tabla TOML",
                    "'{segment}' is not a TOML table"
                ))
            })?;
    }
    let mut new_item = json_to_item(value);
    match table.get_mut(last) {
        // Reemplazar en el sitio conserva la clave y, con ella, los comentarios que la
        // preceden; `insert` crearía una clave nueva y los perdería.
        Some(existing) => {
            match (&*existing, &mut new_item) {
                (Item::Value(old), Item::Value(new)) => *new.decor_mut() = old.decor().clone(),
                (Item::Table(old), Item::Table(new)) => *new.decor_mut() = old.decor().clone(),
                _ => {}
            }
            *existing = new_item;
        }
        None => {
            table.insert(last, new_item);
        }
    }
    Ok(())
}

/// Elimina la clave final de la ruta, si existe.
pub fn toml_remove(doc: &mut DocumentMut, key: &[String]) {
    let Some((last, parents)) = key.split_last() else {
        return;
    };
    let mut table: &mut Table = doc.as_table_mut();
    for segment in parents {
        match table.get_mut(segment).and_then(Item::as_table_mut) {
            Some(child) => table = child,
            None => return,
        }
    }
    table.remove(last);
}

/// Convierte un elemento TOML a JSON para comparar y mostrar.
fn item_to_json(item: &Item) -> Json {
    match item {
        Item::None => Json::Null,
        Item::Value(value) => value_to_json(value),
        Item::Table(table) => Json::Object(
            table
                .iter()
                .map(|(k, v)| (k.to_string(), item_to_json(v)))
                .collect(),
        ),
        Item::ArrayOfTables(array) => Json::Array(
            array
                .iter()
                .map(|table| item_to_json(&Item::Table(table.clone())))
                .collect(),
        ),
    }
}

/// Convierte un valor TOML a JSON.
fn value_to_json(value: &TomlValue) -> Json {
    match value {
        TomlValue::String(s) => Json::String(s.value().clone()),
        TomlValue::Integer(i) => Json::from(*i.value()),
        TomlValue::Float(f) => serde_json::Number::from_f64(*f.value())
            .map(Json::Number)
            .unwrap_or(Json::Null),
        TomlValue::Boolean(b) => Json::Bool(*b.value()),
        TomlValue::Datetime(d) => Json::String(d.value().to_string()),
        TomlValue::Array(array) => Json::Array(array.iter().map(value_to_json).collect()),
        TomlValue::InlineTable(table) => Json::Object(
            table
                .iter()
                .map(|(k, v)| (k.to_string(), value_to_json(v)))
                .collect(),
        ),
    }
}

/// Convierte JSON a un elemento TOML: los objetos de primer nivel son tablas.
fn json_to_item(value: &Json) -> Item {
    match value {
        Json::Object(object) => {
            let mut table = Table::new();
            for (k, v) in object {
                table.insert(k, Item::Value(json_to_value(v)));
            }
            Item::Table(table)
        }
        other => Item::Value(json_to_value(other)),
    }
}

/// Convierte JSON a un valor TOML; los objetos se vuelven tablas en línea.
fn json_to_value(value: &Json) -> TomlValue {
    match value {
        Json::Null => TomlValue::from(""),
        Json::Bool(b) => TomlValue::from(*b),
        Json::Number(n) => match n.as_i64() {
            Some(i) => TomlValue::from(i),
            None => TomlValue::from(n.as_f64().unwrap_or_default()),
        },
        Json::String(s) => TomlValue::from(s.as_str()),
        Json::Array(items) => {
            let mut array = Array::new();
            for item in items {
                array.push(json_to_value(item));
            }
            TomlValue::Array(array)
        }
        Json::Object(object) => {
            let mut table = InlineTable::new();
            for (k, v) in object {
                table.insert(k, json_to_value(v));
            }
            TomlValue::InlineTable(table)
        }
    }
}

// ---------------------------------------------------------------- Bloques Markdown

/// Devuelve el contenido del bloque gestionado, si existe.
pub fn block_get(text: &str) -> Option<String> {
    let (start, end) = block_bounds(text)?;
    let inner = &text[start + BLOCK_BEGIN.len()..end];
    Some(inner.trim_matches('\n').to_string())
}

/// Inserta o reemplaza el bloque gestionado con `content`.
///
/// Si no existe se añade al final, separado por una línea en blanco.
pub fn block_set(text: &str, content: &str) -> String {
    let block = format!("{BLOCK_BEGIN}\n{content}\n{BLOCK_END}");
    match block_bounds(text) {
        Some((start, end)) => {
            format!(
                "{}{block}{}",
                &text[..start],
                &text[end + BLOCK_END.len()..]
            )
        }
        None if text.trim().is_empty() => format!("{block}\n"),
        None => format!("{}\n\n{block}\n", text.trim_end()),
    }
}

/// Elimina el bloque gestionado y la separación que añadió Reins.
pub fn block_remove(text: &str) -> String {
    let Some((start, end)) = block_bounds(text) else {
        return text.to_string();
    };
    let before = text[..start].trim_end();
    let after = text[end + BLOCK_END.len()..].trim_start_matches('\n');
    match (before.is_empty(), after.trim().is_empty()) {
        (true, true) => String::new(),
        (true, false) => after.to_string(),
        (false, true) => format!("{before}\n"),
        (false, false) => format!("{before}\n\n{after}"),
    }
}

/// Posiciones de inicio de `BLOCK_BEGIN` y de inicio de `BLOCK_END`.
fn block_bounds(text: &str) -> Option<(usize, usize)> {
    let start = text.find(BLOCK_BEGIN)?;
    let end = start + text[start..].find(BLOCK_END)?;
    Some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn json_set_preserves_other_keys_and_order() {
        let mut doc: Json = serde_json::from_str(r#"{"z":1,"a":{"keep":true}}"#).unwrap();
        json_set(
            &mut doc,
            &key(&["mcpServers", "docs"]),
            serde_json::json!({"type":"http"}),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_string(&doc).unwrap(),
            r#"{"z":1,"a":{"keep":true},"mcpServers":{"docs":{"type":"http"}}}"#
        );
        json_remove(&mut doc, &key(&["mcpServers", "docs"]));
        assert_eq!(json_get(&doc, &key(&["mcpServers", "docs"])), None);
    }

    #[test]
    fn toml_set_keeps_comments() {
        let mut doc: DocumentMut = "# comentario del usuario\nmodel = \"x\"\n".parse().unwrap();
        toml_set(
            &mut doc,
            &key(&["mcp_servers", "docs"]),
            &serde_json::json!({"url": "https://e.example/mcp", "enabled": true, "env_http_headers": {"X": "Y"}}),
        )
        .unwrap();
        let text = doc.to_string();
        assert!(text.starts_with("# comentario del usuario"));
        assert!(text.contains("[mcp_servers.docs]"));
        assert!(
            !text.contains("[mcp_servers]\n"),
            "la tabla padre debe ser implícita"
        );
        let back = toml_get(&doc, &key(&["mcp_servers", "docs"])).unwrap();
        assert_eq!(back["env_http_headers"]["X"], "Y");
        toml_remove(&mut doc, &key(&["mcp_servers", "docs"]));
        assert!(toml_get(&doc, &key(&["mcp_servers", "docs"])).is_none());
    }

    #[test]
    fn toml_replace_keeps_leading_and_trailing_comments() {
        let mut doc: DocumentMut = "# del usuario\nmodel = \"a\" # nota\n".parse().unwrap();
        toml_set(&mut doc, &key(&["model"]), &serde_json::json!("b")).unwrap();
        assert_eq!(doc.to_string(), "# del usuario\nmodel = \"b\" # nota\n");
    }

    #[test]
    fn block_roundtrip() {
        let original = "# Mis reglas\n\nTexto propio.\n";
        let with_block = block_set(original, "Regla A");
        assert_eq!(block_get(&with_block).as_deref(), Some("Regla A"));
        let replaced = block_set(&with_block, "Regla B");
        assert_eq!(block_get(&replaced).as_deref(), Some("Regla B"));
        assert_eq!(block_remove(&replaced), original);
        assert_eq!(block_remove(&block_set("", "solo")), "");
    }

    #[test]
    fn load_json_handles_missing_empty_and_broken_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.json");
        assert_eq!(load_json(&file).unwrap(), None);
        std::fs::write(&file, "  \n").unwrap();
        assert_eq!(load_json(&file).unwrap(), Some(Json::Object(Map::new())));
        std::fs::write(&file, "{ roto").unwrap();
        let err = load_json(&file).unwrap_err();
        assert!(err.to_string().contains("a.json"), "{err}");
    }

    #[test]
    fn load_toml_handles_missing_and_broken_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("c.toml");
        assert!(load_toml(&file).unwrap().is_none());
        std::fs::write(&file, "= roto").unwrap();
        assert!(load_toml(&file).is_err());
    }

    #[test]
    fn json_paths_refuse_non_objects_and_ignore_missing_keys() {
        let mut doc = serde_json::json!({"lista": [1], "n": 3});
        assert!(json_set(&mut doc, &[], Json::Null).is_err(), "ruta vacía");
        // El último nodo no es un objeto.
        let err = json_set(&mut doc, &key(&["lista", "x"]), Json::Null).unwrap_err();
        assert!(err.to_string().contains("'x'"), "{err}");
        // Un nodo intermedio no es un objeto.
        let err = json_set(&mut doc, &key(&["n", "x", "y"]), Json::Null).unwrap_err();
        assert!(err.to_string().contains("'x'"), "{err}");
        let mut scalar = serde_json::json!(5);
        assert!(json_set(&mut scalar, &key(&["x"]), Json::Null).is_err());

        let before = doc.clone();
        json_remove(&mut doc, &[]);
        json_remove(&mut doc, &key(&["no", "existe"]));
        json_remove(&mut doc, &key(&["n", "x"]));
        assert_eq!(doc, before, "quitar lo que no existe no cambia nada");
    }

    #[test]
    fn json_arrays_upsert_replace_and_remove_by_hash() {
        let mut doc = serde_json::json!({"n": 1});
        let list = key(&["hooks", "Stop"]);
        json_array_upsert(&mut doc, &list, None, serde_json::json!({"a": 1})).unwrap();
        json_array_upsert(&mut doc, &list, None, serde_json::json!({"b": 2})).unwrap();
        let hash = crate::fsutil::sha256_hex(serde_json::json!({"a": 1}).to_string().as_bytes());
        json_array_upsert(&mut doc, &list, Some(&hash), serde_json::json!({"a": 9})).unwrap();
        assert_eq!(
            json_array(&doc, &list).unwrap(),
            &vec![serde_json::json!({"a": 9}), serde_json::json!({"b": 2})]
        );
        // Una huella que no está añade al final.
        json_array_upsert(&mut doc, &list, Some("otra"), serde_json::json!(3)).unwrap();
        assert_eq!(json_array(&doc, &list).unwrap().len(), 3);
        // La ruta existe y no es una lista.
        let err = json_array_upsert(&mut doc, &key(&["n"]), None, Json::Null).unwrap_err();
        assert!(err.to_string().contains("no es una lista"), "{err}");

        let hash = |v: Json| crate::fsutil::sha256_hex(v.to_string().as_bytes());
        json_array_remove(&mut doc, &list, &hash(serde_json::json!({"a": 9})));
        json_array_remove(&mut doc, &list, &hash(serde_json::json!({"b": 2})));
        assert_eq!(
            json_array(&doc, &list).unwrap(),
            &vec![serde_json::json!(3)]
        );
        json_array_remove(&mut doc, &list, &hash(serde_json::json!(3)));
        assert!(json_get(&doc, &list).is_none(), "la lista vacía se elimina");
        // Rutas ausentes o que no son listas: no hace nada.
        json_array_remove(&mut doc, &key(&["no", "hay"]), "x");
        json_array_remove(&mut doc, &key(&["n"]), "x");
        assert_eq!(doc["n"], 1);
    }

    #[test]
    fn toml_conversions_cover_every_value_type() {
        let mut doc: DocumentMut = r#"
s = "t"
i = 3
f = 1.5
nan = nan
b = true
d = 1979-05-27
a = [1, "x"]
inline = { k = "v" }
[tabla]
x = 1
[[lista]]
y = 2
"#
        .parse()
        .unwrap();
        let get = |doc: &DocumentMut, k: &str| toml_get(doc, &key(&[k])).unwrap();
        assert_eq!(get(&doc, "s"), serde_json::json!("t"));
        assert_eq!(get(&doc, "i"), serde_json::json!(3));
        assert_eq!(get(&doc, "f"), serde_json::json!(1.5));
        assert_eq!(get(&doc, "nan"), Json::Null, "NaN no existe en JSON");
        assert_eq!(get(&doc, "b"), serde_json::json!(true));
        assert_eq!(get(&doc, "d"), serde_json::json!("1979-05-27"));
        assert_eq!(get(&doc, "a"), serde_json::json!([1, "x"]));
        assert_eq!(get(&doc, "inline"), serde_json::json!({"k": "v"}));
        assert_eq!(get(&doc, "tabla"), serde_json::json!({"x": 1}));
        assert_eq!(get(&doc, "lista"), serde_json::json!([{"y": 2}]));
        assert!(toml_get(&doc, &key(&["no"])).is_none());

        // De JSON a TOML: nulo como texto vacío, decimales, listas y objetos anidados.
        toml_set(
            &mut doc,
            &key(&["nuevo"]),
            &serde_json::json!({"n": null, "f": 2.5, "l": [true], "o": {"p": 1}}),
        )
        .unwrap();
        assert_eq!(
            get(&doc, "nuevo"),
            serde_json::json!({"n": "", "f": 2.5, "l": [true], "o": {"p": 1}})
        );
        // Reemplazar una tabla conserva su decoración.
        toml_set(&mut doc, &key(&["tabla"]), &serde_json::json!({"x": 2})).unwrap();
        assert_eq!(get(&doc, "tabla"), serde_json::json!({"x": 2}));
        // Un valor sustituido por una tabla (formas distintas).
        toml_set(&mut doc, &key(&["s"]), &serde_json::json!({"z": 1})).unwrap();
        assert_eq!(get(&doc, "s"), serde_json::json!({"z": 1}));
    }

    #[test]
    fn toml_paths_refuse_non_tables_and_ignore_missing_keys() {
        let mut doc: DocumentMut = "model = \"x\"\n".parse().unwrap();
        assert!(toml_set(&mut doc, &[], &Json::Null).is_err());
        let err = toml_set(&mut doc, &key(&["model", "a"]), &Json::Null).unwrap_err();
        assert!(err.to_string().contains("no es una tabla"), "{err}");
        toml_remove(&mut doc, &[]);
        toml_remove(&mut doc, &key(&["no", "existe"]));
        assert_eq!(doc.to_string(), "model = \"x\"\n");
    }

    #[test]
    fn block_edges() {
        assert_eq!(block_get("sin bloque"), None);
        assert_eq!(
            block_set("  \n", "x"),
            format!("{BLOCK_BEGIN}\nx\n{BLOCK_END}\n")
        );
        assert_eq!(block_remove("sin bloque"), "sin bloque");
        let only_after = format!("{BLOCK_BEGIN}\nx\n{BLOCK_END}\n\nDespués\n");
        assert_eq!(block_remove(&only_after), "Después\n");
        let around = format!("Antes\n\n{BLOCK_BEGIN}\nx\n{BLOCK_END}\nDespués\n");
        assert_eq!(block_remove(&around), "Antes\n\nDespués\n");
        // Un inicio sin fin no es un bloque.
        assert_eq!(block_get(&format!("{BLOCK_BEGIN}\nx")), None);
    }
}
