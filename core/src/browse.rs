//! Explorador de solo lectura: árbol de una carpeta, vista previa de un archivo y
//! «mostrar en el explorador del sistema».
//!
//! Nunca escribe ni sigue enlaces simbólicos fuera de la raíz. Ver
//! `docs/spec/13-explorador-y-subagentes.md`.

use crate::i18n::pick;
use crate::tr;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::frontmatter::{self, Value};
use crate::library::safe_join;

/// Máximo de entradas del árbol.
const MAX_ENTRIES: usize = 2_000;
/// Profundidad máxima del árbol.
const MAX_DEPTH: usize = 8;
/// Bytes máximos de la vista previa.
const MAX_PREVIEW: usize = 512 * 1024;

/// Entrada del árbol, con ruta relativa a la raíz separada por `/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    /// Ruta relativa (`scripts/run.sh`).
    pub path: String,
    /// Si es una carpeta.
    pub dir: bool,
    /// Tamaño en bytes (0 en carpetas).
    pub size: u64,
    /// Si es un enlace simbólico (no se recorre).
    pub symlink: bool,
}

/// Árbol de una raíz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tree {
    /// Raíz absoluta.
    pub root: PathBuf,
    /// Si la raíz es un archivo suelto (el árbol tiene entonces una sola entrada).
    pub single_file: bool,
    /// Entradas en orden: carpetas antes que archivos, alfabético.
    pub entries: Vec<Entry>,
    /// Si se alcanzó el límite de entradas o de profundidad.
    pub truncated: bool,
}

/// Vista previa de un archivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Preview {
    /// Ruta relativa a la raíz.
    pub path: String,
    /// Tamaño total en bytes.
    pub size: u64,
    /// Texto, si el archivo es UTF-8 (posiblemente truncado); `None` si es binario.
    pub text: Option<String>,
    /// Si el texto se cortó en el límite de lectura.
    pub truncated: bool,
    /// Campos del frontmatter de un Markdown, para mostrarlos como ficha.
    pub front: Option<Vec<FrontField>>,
    /// Cuerpo del Markdown sin el frontmatter (solo si `front` existe).
    pub body: Option<String>,
}

/// Campo de primer nivel del frontmatter, como texto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FrontField {
    /// Clave.
    pub key: String,
    /// Valor legible (las listas, separadas por comas).
    pub value: String,
}

/// Lee el árbol de `root`, que puede ser una carpeta o un archivo.
///
/// # Errors
/// Devuelve error si la raíz no existe o no se puede leer.
pub fn tree(root: &Path) -> Result<Tree> {
    let meta = std::fs::metadata(root).map_err(|e| Error::io(root, e))?;
    if meta.is_file() {
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        return Ok(Tree {
            root: root.to_path_buf(),
            single_file: true,
            entries: vec![Entry {
                path: name,
                dir: false,
                size: meta.len(),
                symlink: false,
            }],
            truncated: false,
        });
    }
    let mut entries = Vec::new();
    let mut truncated = false;
    walk(root, "", 0, &mut entries, &mut truncated)?;
    Ok(Tree {
        root: root.to_path_buf(),
        single_file: false,
        entries,
        truncated,
    })
}

fn walk(
    dir: &Path,
    prefix: &str,
    depth: usize,
    out: &mut Vec<Entry>,
    truncated: &mut bool,
) -> Result<()> {
    let mut children: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| Error::io(dir, e))?
        .filter_map(|e| e.ok())
        .collect();
    children.sort_by_key(|e| {
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
        (!is_dir, e.file_name())
    });
    for child in children {
        if out.len() >= MAX_ENTRIES {
            *truncated = true;
            return Ok(());
        }
        let name = child.file_name().to_string_lossy().into_owned();
        let path = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        // `file_type` no sigue enlaces: un enlace se lista pero no se recorre.
        let kind = child.file_type().map_err(|e| Error::io(&child.path(), e))?;
        let symlink = kind.is_symlink();
        let size = if kind.is_file() {
            child.metadata().map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };
        out.push(Entry {
            path: path.clone(),
            dir: kind.is_dir(),
            size,
            symlink,
        });
        if kind.is_dir() {
            if depth + 1 >= MAX_DEPTH {
                *truncated = true;
            } else {
                walk(&child.path(), &path, depth + 1, out, truncated)?;
            }
        }
    }
    Ok(())
}

/// Lee la vista previa de `relative` dentro de `root` (vacío si `root` es un archivo).
///
/// # Errors
/// Devuelve error si la ruta sale de la raíz, es un enlace simbólico o no es un archivo.
pub fn preview(root: &Path, relative: &str) -> Result<Preview> {
    let file = if root.is_file() {
        root.to_path_buf()
    } else {
        safe_join(root, relative)?
    };
    let meta = std::fs::symlink_metadata(&file).map_err(|e| Error::io(&file, e))?;
    if !meta.is_file() {
        return Err(Error::Refused(tr!(
            "{} no es un archivo normal",
            "{} is not a regular file",
            file.display()
        )));
    }
    let bytes = std::fs::read(&file).map_err(|e| Error::io(&file, e))?;
    let truncated = bytes.len() > MAX_PREVIEW;
    let mut slice = &bytes[..bytes.len().min(MAX_PREVIEW)];
    // No cortar a mitad de un carácter UTF-8.
    while truncated && !slice.is_empty() && std::str::from_utf8(slice).is_err() {
        slice = &slice[..slice.len() - 1];
    }
    let text = if slice.contains(&0) {
        None
    } else {
        std::str::from_utf8(slice).ok().map(str::to_string)
    };
    let is_markdown = file
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md"));
    let parsed = text
        .as_deref()
        .filter(|_| is_markdown)
        .and_then(frontmatter::parse);
    let (front, body) = match parsed {
        Some(parsed) => {
            let fields = parsed
                .entries
                .iter()
                .map(|(key, value)| FrontField {
                    key: key.clone(),
                    value: match value {
                        Value::Nested => pick("(estructura anidada)", "(nested structure)").into(),
                        other => other.display(),
                    },
                })
                .collect();
            (Some(fields), Some(parsed.body))
        }
        None => (None, None),
    };
    Ok(Preview {
        path: relative.to_string(),
        size: meta.len(),
        text,
        truncated,
        front,
        body,
    })
}

/// Archivo de script que ejecuta un comando de hook, si lo hay: la primera palabra que
/// sea una ruta a un archivo existente (`~` y `$HOME` se expanden).
///
/// Sirve para ofrecer «Ver script»; un comando sin archivo (`echo hola`) devuelve `None`.
/// También reconoce rutas de Windows (`C:\…\fmt.sh`), que solo son absolutas allí.
pub fn script_in_command(command: &str, home: &Path) -> Option<PathBuf> {
    command
        .split_whitespace()
        .map(|word| word.trim_matches(|c| c == '"' || c == '\''))
        .filter(|word| word.contains('/') || word.contains('\\'))
        .map(|word| {
            // `join` usa el separador de la plataforma tras la carpeta personal.
            if let Some(rest) = word.strip_prefix("~/") {
                return home.join(rest);
            }
            let home_text = home.to_string_lossy();
            PathBuf::from(
                word.replace("${HOME}", &home_text)
                    .replace("$HOME", &home_text),
            )
        })
        .find(|path| path.is_absolute() && path.is_file())
}

/// Abre el explorador del sistema mostrando `path`.
///
/// # Errors
/// Devuelve error si la ruta no existe o no se puede lanzar el explorador.
pub fn reveal(path: &Path) -> Result<()> {
    if !path.exists() {
        return Err(Error::Refused(tr!(
            "{} no existe",
            "{} does not exist",
            path.display()
        )));
    }
    reveal_command(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| Error::io(path, e))
}

/// Abre en el navegador una de las direcciones de documentación que ofrece Reins.
///
/// # Errors
/// Se niega si no es una de ellas; devuelve error si el sistema no puede abrirla.
pub fn open_docs(url: &str) -> Result<()> {
    if !crate::problems::is_official_doc(url) {
        return Err(Error::Refused(tr!(
            "«{url}» no es documentación que Reins pueda abrir",
            "“{url}” is not documentation Reins can open"
        )));
    }
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| Error::io(Path::new(program), e))
}

/// Orden que muestra `path` en el explorador de este sistema, sin lanzarla.
///
/// Separada de [`reveal`] para poder comprobarla en las pruebas sin abrir ventanas. Cada
/// sistema se compila por separado (`#[cfg]`), así que solo existe la rama del actual.
fn reveal_command(path: &Path) -> std::process::Command {
    #[cfg(target_os = "macos")]
    {
        let mut c = std::process::Command::new("open");
        c.arg("-R").arg(path);
        c
    }
    #[cfg(target_os = "windows")]
    {
        let mut c = std::process::Command::new("explorer");
        c.arg(format!("/select,{}", path.display()));
        c
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        // xdg-open no sabe seleccionar: abre la carpeta que lo contiene.
        let folder = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let mut c = std::process::Command::new("xdg-open");
        c.arg(folder);
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_tree_and_previews_inside_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        std::fs::write(root.join("SKILL.md"), "---\nname: x\n---\nHola").unwrap();
        std::fs::write(root.join("scripts/run.sh"), "echo hi").unwrap();
        std::fs::write(root.join("logo.png"), [0x89, 0x50, 0, 1]).unwrap();

        let tree = tree(root).unwrap();
        let paths: Vec<_> = tree.entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["scripts", "scripts/run.sh", "SKILL.md", "logo.png"]);
        assert!(tree.entries[0].dir);

        let text = preview(root, "scripts/run.sh").unwrap();
        assert_eq!(text.text.as_deref(), Some("echo hi"));
        assert!(preview(root, "logo.png").unwrap().text.is_none());
        let skill = preview(root, "SKILL.md").unwrap();
        assert_eq!(skill.body.as_deref(), Some("Hola"));
        assert_eq!(skill.front.unwrap()[0].value, "x");
        assert!(preview(root, "../fuera").is_err());
        assert!(preview(root, "scripts").is_err());
    }

    #[test]
    fn finds_script_in_hook_command() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(home.join("bin/check.sh"), "echo").unwrap();
        let expected = Some(home.join("bin/check.sh"));
        assert_eq!(
            script_in_command("bash ~/bin/check.sh --fast", home),
            expected
        );
        assert_eq!(script_in_command("\"$HOME/bin/check.sh\"", home), expected);
        assert_eq!(script_in_command("echo hola", home), None);
        assert_eq!(script_in_command("bash ~/bin/falta.sh", home), None);
    }

    #[test]
    fn single_file_root() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("agent.md");
        std::fs::write(&file, "hola").unwrap();
        let tree = tree(&file).unwrap();
        assert!(tree.single_file);
        assert_eq!(preview(&file, "").unwrap().text.as_deref(), Some("hola"));
    }

    #[test]
    fn tree_stops_at_entry_and_depth_limits() {
        let dir = tempfile::tempdir().unwrap();
        assert!(tree(&dir.path().join("no-existe")).is_err());

        let wide = dir.path().join("ancho");
        std::fs::create_dir_all(&wide).unwrap();
        for i in 0..=MAX_ENTRIES {
            std::fs::write(wide.join(format!("f{i:05}.txt")), "").unwrap();
        }
        let listed = tree(&wide).unwrap();
        assert!(listed.truncated);
        assert_eq!(listed.entries.len(), MAX_ENTRIES);

        let deep = dir.path().join("hondo");
        let mut nested = deep.clone();
        for level in 0..MAX_DEPTH + 2 {
            nested = nested.join(format!("n{level}"));
        }
        std::fs::create_dir_all(&nested).unwrap();
        let listed = tree(&deep).unwrap();
        assert!(listed.truncated);
        assert_eq!(listed.entries.len(), MAX_DEPTH);
    }

    #[test]
    fn junctions_and_symlinks_are_listed_but_not_followed() {
        // Enlace simbólico en Unix, junction en Windows: ninguno se sigue.
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("fuera");
        std::fs::create_dir_all(outside.join("secreto")).unwrap();
        let root = dir.path().join("raiz");
        std::fs::create_dir_all(&root).unwrap();
        crate::fsutil::create_symlink(&outside, &root.join("enlace")).unwrap();
        let listed = tree(&root).unwrap();
        assert_eq!(listed.entries.len(), 1);
        assert!(listed.entries[0].symlink && !listed.entries[0].dir);
        assert!(preview(&root, "enlace").is_err(), "no se sigue el enlace");
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_listed_but_not_followed_and_unreadable_dirs_fail() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("fuera");
        std::fs::create_dir_all(outside.join("secreto")).unwrap();
        let root = dir.path().join("raiz");
        std::fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("enlace")).unwrap();
        let listed = tree(&root).unwrap();
        assert_eq!(listed.entries.len(), 1);
        assert!(listed.entries[0].symlink && !listed.entries[0].dir);
        assert!(preview(&root, "enlace").is_err(), "no se sigue el enlace");

        let locked = root.join("cerrada");
        std::fs::create_dir_all(locked.join("x")).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Algunos entornos (por ejemplo, con privilegios ampliados) leen igualmente.
        let readable = std::fs::read_dir(&locked).is_ok();
        let result = tree(&root);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(readable || result.is_err());
        assert!(preview(&root, "no-existe.txt").is_err());

        let private = root.join("privado.txt");
        std::fs::write(&private, "x").unwrap();
        std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o000)).unwrap();
        let shown = preview(&root, "privado.txt");
        std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(shown.is_err());
    }

    #[test]
    fn long_previews_are_cut_on_a_character_boundary() {
        let dir = tempfile::tempdir().unwrap();
        let mut text = "a".repeat(MAX_PREVIEW - 1);
        text.push('é');
        std::fs::write(dir.path().join("largo.txt"), &text).unwrap();
        let shown = preview(dir.path(), "largo.txt").unwrap();
        assert!(shown.truncated);
        assert_eq!(shown.size, (MAX_PREVIEW + 1) as u64);
        assert_eq!(shown.text.unwrap().len(), MAX_PREVIEW - 1);
    }

    #[test]
    fn nested_frontmatter_is_summarised() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("agent.md"),
            "---\nname: x\nmeta:\n  nested: y\n---\nCuerpo",
        )
        .unwrap();
        let front = preview(dir.path(), "agent.md").unwrap().front.unwrap();
        assert_eq!(front[1].key, "meta");
        assert_eq!(front[1].value, "(estructura anidada)");
    }

    #[test]
    fn reveal_refuses_missing_paths_and_builds_the_system_command() {
        let dir = tempfile::tempdir().unwrap();
        assert!(reveal(&dir.path().join("no-existe")).is_err());
        // Solo se construye la orden: lanzarla abriría una ventana del sistema.
        let command = reveal_command(dir.path());
        let args: Vec<_> = command.get_args().collect();
        #[cfg(target_os = "macos")]
        {
            assert_eq!(command.get_program(), "open");
            assert_eq!(
                args,
                vec![std::ffi::OsStr::new("-R"), dir.path().as_os_str()]
            );
        }
        #[cfg(target_os = "windows")]
        {
            assert_eq!(command.get_program(), "explorer");
            assert_eq!(args.len(), 1);
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            assert_eq!(command.get_program(), "xdg-open");
            assert_eq!(args, vec![dir.path().as_os_str()]);
        }
    }
}
