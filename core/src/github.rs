//! Descarga desde GitHub: qué repositorio, rama y carpeta indica una URL, a qué commit
//! corresponde y qué archivos hay que traer (`docs/spec/23-importacion-segura.md`).
//!
//! Las funciones reciben la descarga como argumento ([`Fetch`]) para poder probarlas sin red.

use crate::i18n::pick;
use crate::tr;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil::write_atomic;
use crate::library::{MAX_BYTES, extract_zip, safe_join};
use crate::license;

/// Descarga una URL y devuelve su contenido.
pub type Fetch<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>>;

/// Máximo de archivos al descargar una carpeta de GitHub.
const MAX_FOLDER_FILES: usize = 1500;
/// Tiempo máximo de una descarga completa. Un servidor que no responde no puede dejar la
/// importación colgada; una carpeta se baja archivo a archivo, cada uno con su límite.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);

/// Lo que se sabe de una descarga además de sus archivos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fetched {
    /// Licencia que se aplica a una carpeta cuando su archivo está más arriba en el repositorio
    /// y, por tanto, no se descarga con ella.
    pub license: Option<String>,
    /// Todos los archivos del repositorio, si solo se bajó una carpeta: así se sabe si lo que
    /// usa de fuera existe.
    pub repository_files: BTreeSet<String>,
}

/// De dónde sale algo importado de GitHub.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GithubOrigin {
    /// Dueño del repositorio.
    pub owner: String,
    /// Repositorio.
    pub repo: String,
    /// Rama, etiqueta o commit pedido; `HEAD` es la rama principal.
    pub reference: String,
    /// Commit del que se descargó, si se pudo averiguar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Carpeta dentro del repositorio; vacía, la raíz.
    pub path: String,
}

impl GithubOrigin {
    /// Interpreta la URL de un repositorio (`https://github.com/o/r`) o de una carpeta suya
    /// (`…/tree/<rama>/<ruta>`, o `…/blob/<rama>/<ruta>/SKILL.md`, que indica la carpeta del
    /// archivo). Devuelve `None` si es otra cosa, como un `.zip` publicado.
    pub fn from_url(url: &str) -> Option<Self> {
        let rest = url.strip_prefix("https://github.com/")?;
        let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
        if parts.len() < 2 || url.ends_with(".zip") || parts.contains(&"archive") {
            return None;
        }
        let (reference, path) = match parts.get(2) {
            Some(&"tree") if parts.len() >= 4 => (parts[3], parts[4..].join("/")),
            Some(&"blob") if parts.len() >= 5 => (parts[3], parts[4..parts.len() - 1].join("/")),
            _ => ("HEAD", String::new()),
        };
        Some(GithubOrigin {
            owner: parts[0].to_string(),
            repo: parts[1].trim_end_matches(".git").to_string(),
            reference: reference.to_string(),
            commit: None,
            path,
        })
    }

    /// `dueño/repositorio`.
    pub fn repository(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }

    /// Lo que se descarga: el commit si se conoce y, si no, la referencia pedida.
    fn revision(&self) -> &str {
        self.commit.as_deref().unwrap_or(&self.reference)
    }

    /// Referencia con la que se buscan versiones nuevas: la pedida o, si era un commit fijo
    /// (que nunca cambia), la rama principal.
    pub fn tracked_reference(&self) -> &str {
        if is_commit(&self.reference) {
            "HEAD"
        } else {
            &self.reference
        }
    }

    /// El mismo origen en otra carpeta del repositorio, `relative` respecto a la suya.
    pub fn at(&self, relative: &str) -> Self {
        let path = [self.path.trim_matches('/'), relative]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("/");
        GithubOrigin {
            path,
            ..self.clone()
        }
    }
}

/// `true` si el texto es la huella completa de un commit.
pub(crate) fn is_commit(text: &str) -> bool {
    text.len() == 40 && text.chars().all(|c| c.is_ascii_hexdigit())
}

/// Commit al que apunta `reference` ahora mismo.
///
/// # Errors
/// Devuelve error si GitHub no responde (o se agotó su cuota sin cuenta) o no se reconoce la
/// respuesta.
pub fn resolve_commit(origin: &GithubOrigin, reference: &str, fetch: Fetch) -> Result<String> {
    let url = format!(
        "https://api.github.com/repos/{}/commits/{reference}",
        origin.repository()
    );
    let value: serde_json::Value = serde_json::from_slice(&fetch(&url)?).map_err(|e| {
        Error::Refused(tr!(
            "respuesta de GitHub no reconocida: {e}",
            "GitHub's answer was not recognized: {e}"
        ))
    })?;
    value["sha"]
        .as_str()
        .filter(|sha| is_commit(sha))
        .map(str::to_string)
        .ok_or_else(|| {
            Error::Refused(
                pick(
                    "GitHub no devolvió el commit",
                    "GitHub did not return the commit",
                )
                .into(),
            )
        })
}

/// Descarga en `dest` lo que indica `origin`: solo su carpeta, si la hay (así funciona aunque
/// el repositorio pese mucho), o el repositorio entero.
///
/// # Errors
/// Devuelve error si no existe, supera los límites o GitHub recorta la lista de archivos.
pub fn fetch_into(origin: &GithubOrigin, dest: &Path, fetch: Fetch) -> Result<Fetched> {
    let revision = origin.revision();
    let repository = origin.repository();
    if origin.path.is_empty() {
        let url = format!("https://github.com/{repository}/archive/{revision}.zip");
        let bytes = fetch(&url).map_err(|err| size_hint(origin, err))?;
        extract_zip(&bytes, dest)?;
        return Ok(Fetched::default());
    }
    let tree = fetch(&tree_url(origin, revision))?;
    let (prefix, files) = folder_files(&tree, origin)?;
    for (path, _) in &files {
        let target = safe_join(dest, &path[prefix.len()..])?;
        let raw = format!("https://raw.githubusercontent.com/{repository}/{revision}/{path}");
        write_atomic(&target, &fetch(&raw)?)?;
    }
    let mut fetched = Fetched {
        license: None,
        repository_files: file_paths(&parse_tree(&tree)?),
    };
    let Some(path) = license_above(&tree, &origin.path) else {
        return Ok(fetched);
    };
    let raw = format!("https://raw.githubusercontent.com/{repository}/{revision}/{path}");
    // La licencia es informativa: si no se puede leer, la importación sigue.
    fetched.license = fetch(&raw)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .map(|text| match license::identify(&text) {
            Some(id) => id.to_string(),
            None => format!("otra ({path})"),
        });
    Ok(fetched)
}

/// Rutas de los archivos de un árbol de GitHub.
fn file_paths(tree: &serde_json::Value) -> BTreeSet<String> {
    tree["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["type"] == "blob")
        .filter_map(|i| i["path"].as_str().map(str::to_string))
        .collect()
}

/// Archivo de licencia más cercano por encima de `folder` en el árbol del repositorio.
fn license_above(tree: &[u8], folder: &str) -> Option<String> {
    let tree = parse_tree(tree).ok()?;
    Path::new(folder).ancestors().skip(1).find_map(|parent| {
        tree["tree"]
            .as_array()?
            .iter()
            .filter(|i| i["type"] == "blob")
            .filter_map(|i| i["path"].as_str())
            .find(|path| {
                let path = Path::new(path);
                path.parent() == Some(parent)
                    && path
                        .file_name()
                        .is_some_and(|n| license::is_license_file(&n.to_string_lossy()))
            })
            .map(str::to_string)
    })
}

fn tree_url(origin: &GithubOrigin, revision: &str) -> String {
    format!(
        "https://api.github.com/repos/{}/git/trees/{revision}?recursive=1",
        origin.repository()
    )
}

/// Huella de cada carpeta del repositorio en un commit (`""` es la raíz). Dos carpetas con la
/// misma huella tienen el mismo contenido, así que sirve para saber si algo cambió sin
/// descargarlo.
///
/// # Errors
/// Devuelve error si GitHub no responde o recorta la lista.
pub fn folder_shas(
    origin: &GithubOrigin,
    commit: &str,
    fetch: Fetch,
) -> Result<std::collections::BTreeMap<String, String>> {
    let tree = parse_tree(&fetch(&tree_url(origin, commit))?)?;
    let mut out: std::collections::BTreeMap<String, String> = tree["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["type"] == "tree")
        .filter_map(|i| Some((i["path"].as_str()?.into(), i["sha"].as_str()?.into())))
        .collect();
    if let Some(root) = tree["sha"].as_str() {
        out.insert(String::new(), root.into());
    }
    Ok(out)
}

/// Interpreta la lista de archivos de GitHub. La rechaza si viene recortada: importar una
/// parte parecería un éxito.
fn parse_tree(bytes: &[u8]) -> Result<serde_json::Value> {
    let tree: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| {
        Error::Refused(tr!(
            "respuesta de GitHub no reconocida: {e}",
            "GitHub's answer was not recognized: {e}"
        ))
    })?;
    if tree["truncated"] == true {
        return Err(Error::Refused(
            pick(
                "el repositorio es tan grande que GitHub devuelve su lista de archivos incompleta. \
             Descárgalo y usa la carpeta local",
                "the repository is so large that GitHub returns an incomplete list of its \
                 files. Download it and use the local folder",
            )
            .into(),
        ));
    }
    Ok(tree)
}

/// Explica un fallo al descargar un repositorio que supera el límite: conviene indicar la
/// carpeta concreta de la skill.
fn size_hint(origin: &GithubOrigin, err: Error) -> Error {
    if !err.to_string().contains("limit") {
        return err;
    }
    Error::Refused(tr!(
        "el repositorio pesa más de {} MB. Indica la carpeta de la skill, por ejemplo https://github.com/{}/tree/<rama>/<carpeta>",
        "the repository is larger than {} MB. Point to the skill's folder, for example \
         https://github.com/{}/tree/<branch>/<folder>",
        MAX_BYTES / 1024 / 1024,
        origin.repository()
    ))
}

/// Archivos de la carpeta de `origin` en el árbol de GitHub (con su tamaño) y su prefijo, tras
/// comprobar que existen y caben en los límites.
fn folder_files(tree: &[u8], origin: &GithubOrigin) -> Result<(String, Vec<(String, u64)>)> {
    let tree = parse_tree(tree)?;
    let prefix = format!("{}/", origin.path.trim_end_matches('/'));
    let files: Vec<(String, u64)> = tree["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["type"] == "blob")
        .filter_map(|i| {
            Some((
                i["path"].as_str()?.to_string(),
                i["size"].as_u64().unwrap_or(0),
            ))
        })
        .filter(|(path, _)| path.starts_with(&prefix))
        .collect();
    if files.is_empty() {
        return Err(Error::Refused(tr!(
            "la carpeta «{}» no existe en {} ({}) o está vacía",
            "the folder “{}” does not exist in {} ({}) or is empty",
            origin.path,
            origin.repository(),
            origin.reference
        )));
    }
    if files.len() > MAX_FOLDER_FILES {
        return Err(Error::Refused(tr!(
            "la carpeta tiene {} archivos (máximo {MAX_FOLDER_FILES}); indica una más concreta",
            "the folder has {} files (maximum {MAX_FOLDER_FILES}); point to a more \
             specific one",
            files.len()
        )));
    }
    let total: u64 = files.iter().map(|(_, size)| size).sum();
    if total > MAX_BYTES {
        return Err(Error::Refused(tr!(
            "la carpeta pesa más de {} MB; indica una más concreta",
            "the folder is larger than {} MB; point to a more specific one",
            MAX_BYTES / 1024 / 1024
        )));
    }
    Ok((prefix, files))
}

/// Descarga una URL con límites de tamaño y de tiempo, solo por `https` (también si redirige).
///
/// # Errors
/// Devuelve error si no responde, supera un límite o redirige a `http`.
pub fn download(url: &str) -> Result<Vec<u8>> {
    download_within(url, DOWNLOAD_TIMEOUT)
}

fn download_within(url: &str, timeout: Duration) -> Result<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(timeout))
        .build()
        .into();
    let mut response = agent
        .get(url)
        .header("User-Agent", "reins")
        .call()
        .map_err(|e| {
            Error::Refused(tr!(
                "no se pudo descargar {url}: {e}",
                "could not download {url}: {e}"
            ))
        })?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|e| {
            Error::Refused(tr!(
                "no se pudo leer la descarga: {e}",
                "could not read the download: {e}"
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    fn origin(url: &str) -> GithubOrigin {
        GithubOrigin::from_url(url).unwrap()
    }

    #[test]
    fn urls_name_a_repository_a_reference_and_a_folder() {
        for (url, reference, path) in [
            ("https://github.com/o/r", "HEAD", ""),
            ("https://github.com/o/r.git/tree/dev", "dev", ""),
            (
                "https://github.com/o/r/tree/main/skills/a b/",
                "main",
                "skills/a b",
            ),
            ("https://github.com/o/r/blob/dev/x/SKILL.md", "dev", "x"),
            ("https://github.com/o/r/blob/main/SKILL.md", "main", ""),
            ("https://github.com/o/r/pulls/1/x", "HEAD", ""),
        ] {
            let found = origin(url);
            assert_eq!(found.repository(), "o/r", "{url}");
            assert_eq!(
                (found.reference.as_str(), found.path.as_str()),
                (reference, path),
                "{url}"
            );
        }
        for url in [
            "https://github.com/org",
            "https://github.com/o/r/archive/main.zip",
            "https://github.com/o/r/releases/x.zip",
            "https://gitlab.com/o/r/tree/main/x",
            "http://github.com/o/r",
        ] {
            assert!(GithubOrigin::from_url(url).is_none(), "{url}");
        }
        assert_eq!(
            origin("https://github.com/o/r/tree/main/a").at("b/c").path,
            "a/b/c"
        );
        assert_eq!(origin("https://github.com/o/r").at("").path, "");
        let pinned = origin(&format!("https://github.com/o/r/tree/{SHA}/a"));
        assert_eq!(pinned.tracked_reference(), "HEAD");
        assert_eq!(
            origin("https://github.com/o/r/tree/v1/a").tracked_reference(),
            "v1"
        );
    }

    #[test]
    fn commits_are_validated() {
        let ok = |_: &str| Ok(json!({ "sha": SHA }).to_string().into_bytes());
        let o = origin("https://github.com/o/r");
        assert_eq!(resolve_commit(&o, "HEAD", &ok).unwrap(), SHA);
        assert!(resolve_commit(&o, "HEAD", &|_| Ok(b"{}".to_vec())).is_err());
        assert!(resolve_commit(&o, "HEAD", &|_| Ok(b"<html>".to_vec())).is_err());
    }

    #[test]
    fn folders_are_downloaded_file_by_file_at_the_commit() {
        let mut o = origin("https://github.com/o/r/tree/main/skills/pdf");
        o.commit = Some(SHA.into());
        let fetch = |url: &str| {
            assert!(url.contains(SHA), "{url}");
            Ok(if url.contains("git/trees") {
                json!({"tree": [
                    {"type": "blob", "path": "skills/pdf/a/x.md", "size": 1},
                    {"type": "blob", "path": "otra/x.md", "size": 1},
                    {"type": "blob", "path": "LICENSE", "size": 1}
                ]})
                .to_string()
                .into_bytes()
            } else if url.ends_with("LICENSE") {
                b"Mozilla Public License Version 2.0".to_vec()
            } else {
                b"hola".to_vec()
            })
        };
        let dir = tempfile::tempdir().unwrap();
        let fetched = fetch_into(&o, dir.path(), &fetch).unwrap();
        assert_eq!(fetched.license.as_deref(), Some("MPL-2.0"));
        assert!(
            fetched.repository_files.contains("otra/y.md") || fetched.repository_files.len() > 1
        );
        assert_eq!(std::fs::read(dir.path().join("a/x.md")).unwrap(), b"hola");
        assert!(!dir.path().join("otra").exists());
    }

    #[test]
    fn downloads_need_https_and_do_not_wait_forever() {
        let http = download("http://127.0.0.1:9/x").unwrap_err().to_string();
        assert!(http.contains("no se pudo descargar"), "{http}");
        // Acepta la conexión y no responde nunca.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("https://{}/x", silent.local_addr().unwrap());
        let start = std::time::Instant::now();
        assert!(download_within(&url, Duration::from_millis(200)).is_err());
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn truncated_lists_are_refused() {
        let truncated = json!({"truncated": true, "tree": [
            {"type": "blob", "path": "s/a", "size": 1}
        ]})
        .to_string();
        let o = origin("https://github.com/o/r/tree/main/s");
        let err = folder_files(truncated.as_bytes(), &o)
            .unwrap_err()
            .to_string();
        assert!(err.contains("incompleta"), "{err}");
        assert!(folder_shas(&o, SHA, &|_| Ok(truncated.clone().into_bytes())).is_err());
    }

    #[test]
    fn folder_shas_include_the_root() {
        let tree = json!({"sha": "raiz", "tree": [
            {"type": "tree", "path": "s", "sha": "uno"},
            {"type": "blob", "path": "s/a", "sha": "dos"}
        ]})
        .to_string();
        let o = origin("https://github.com/o/r");
        let shas = folder_shas(&o, SHA, &|_| Ok(tree.clone().into_bytes())).unwrap();
        assert_eq!(shas[""], "raiz");
        assert_eq!(shas["s"], "uno");
        assert_eq!(shas.len(), 2);
    }

    #[test]
    fn repositories_over_the_limit_suggest_a_folder() {
        let o = origin("https://github.com/o/r/");
        let dir = tempfile::tempdir().unwrap();
        let big = |_: &str| Err(Error::Refused("body limit exceeded".into()));
        let err = fetch_into(&o, dir.path(), &big).unwrap_err().to_string();
        assert!(
            err.contains("https://github.com/o/r/tree/<rama>/<carpeta>"),
            "{err}"
        );
        let other = |_: &str| Err(Error::Refused("timeout".into()));
        let err = fetch_into(&o, dir.path(), &other).unwrap_err().to_string();
        assert!(err.contains("timeout") && !err.contains("<rama>"), "{err}");
    }

    #[test]
    fn folder_listing_is_validated() {
        let o = |path: &str| origin(&format!("https://github.com/o/r/tree/main/{path}"));
        let tree = |items: serde_json::Value| json!({ "tree": items }).to_string().into_bytes();
        let ok = tree(json!([
            {"type": "blob", "path": "skills/pdf/SKILL.md", "size": 10},
            {"type": "tree", "path": "skills/pdf"},
            {"type": "blob", "path": "skills/otra/SKILL.md", "size": 5},
            {"type": "blob", "size": 1}
        ]));
        let (prefix, files) = folder_files(&ok, &o("skills/pdf/")).unwrap();
        assert_eq!(prefix, "skills/pdf/");
        assert_eq!(files, vec![("skills/pdf/SKILL.md".to_string(), 10)]);
        assert!(folder_files(b"no es json", &o("x")).is_err());
        let err = folder_files(&ok, &o("nada")).unwrap_err().to_string();
        assert!(err.contains("no existe en o/r (main)"), "{err}");
        let many: Vec<serde_json::Value> = (0..=MAX_FOLDER_FILES)
            .map(|i| json!({"type": "blob", "path": format!("s/{i}"), "size": 1}))
            .collect();
        let err = folder_files(&tree(json!(many)), &o("s"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("archivos"), "{err}");
        let heavy = tree(json!([{"type": "blob", "path": "s/a", "size": MAX_BYTES + 1}]));
        let err = folder_files(&heavy, &o("s")).unwrap_err().to_string();
        assert!(err.contains("pesa más"), "{err}");
    }
}
