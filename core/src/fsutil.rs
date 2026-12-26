//! Utilidades de archivos: escritura atómica, huellas y lectura tolerante.

use crate::tr;
use std::io::Write;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

/// Huella SHA-256 en hexadecimal de un texto.
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Escribe `contents` en `path` de forma atómica.
///
/// Escribe primero un archivo temporal en la misma carpeta y después lo renombra, de
/// modo que un lector nunca ve un archivo a medias. Crea las carpetas que falten y
/// conserva los permisos del archivo anterior (por ejemplo, `0600` en `~/.claude.json`).
///
/// # Errors
/// Devuelve error si no se puede crear la carpeta, escribir o renombrar.
pub fn write_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or_else(|| {
        Error::Refused(tr!(
            "ruta sin carpeta padre: {}",
            "path without a parent folder: {}",
            path.display()
        ))
    })?;
    std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;

    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Temporal único por escritura (proceso + contador + instante): dos escrituras simultáneas
    // del mismo archivo nunca comparten temporal. `create_new` no sigue enlaces ni pisa nada.
    use std::sync::atomic::{AtomicU64, Ordering};
    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let temp = parent.join(format!(
        ".{file_name}.reins-tmp-{}-{}-{nanos}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));

    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(contents)?;
        file.sync_all()?;
        if let Ok(meta) = std::fs::metadata(path) {
            std::fs::set_permissions(&temp, meta.permissions())?;
        }
        std::fs::rename(&temp, path)
    })();

    if let Err(err) = result {
        // Si falla, no dejamos el temporal abandonado; el error original es el relevante.
        let _ = std::fs::remove_file(&temp);
        return Err(Error::io(path, err));
    }
    Ok(())
}

/// `path` si, tras resolver `..` y enlaces simbólicos, queda dentro de `dir` (y no es `dir`).
/// Los dos deben existir. Sirve para que nada que se lea o escriba desde un catálogo pueda
/// salir de él aunque un comando o un enlace apunten fuera.
pub fn contained(path: &Path, dir: &Path) -> Option<std::path::PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    let base = std::fs::canonicalize(dir).ok()?;
    (real != base && real.starts_with(&base)).then(|| path.to_path_buf())
}

/// Ruta de `path` relativa a `dir` formada solo por componentes normales (sin `..`, `.` ni
/// raíz), tras resolver enlaces. `None` si `path` no está dentro de `dir`.
pub fn safe_relative(path: &Path, dir: &Path) -> Option<std::path::PathBuf> {
    use std::path::Component;
    let real = std::fs::canonicalize(path).ok()?;
    let base = std::fs::canonicalize(dir).ok()?;
    let relative = real.strip_prefix(&base).ok()?;
    (!relative.as_os_str().is_empty()
        && relative
            .components()
            .all(|c| matches!(c, Component::Normal(_))))
    .then(|| relative.to_path_buf())
}

/// Escribe un archivo privado (0600) en una carpeta privada (0700): para respaldos, que pueden
/// contener tokens de la configuración.
///
/// # Errors
/// Devuelve error si no se puede crear la carpeta, escribir o fijar los permisos.
pub fn write_private(path: &Path, contents: &[u8]) -> Result<()> {
    write_atomic(path, contents)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| Error::io(path, e))?;
    }
    Ok(())
}

/// Crea (si falta) una carpeta privada (0700).
///
/// # Errors
/// Devuelve error si no se puede crear o fijar sus permisos.
pub fn private_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| Error::io(dir, e))?;
    }
    Ok(())
}

/// Lee un archivo de texto. Devuelve `Ok(None)` si no existe.
///
/// # Errors
/// Devuelve error para cualquier fallo distinto de "no existe".
pub fn read_optional(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(Error::io(path, err)),
    }
}

/// `true` si la ruta es un enlace (sin seguirlo).
///
/// En Windows también cuenta una *junction*: la biblioteca estándar trata como enlace todo
/// punto de reanálisis «sustituto de nombre», que incluye las junctions con las que Reins
/// instala las skills (`docs/spec/21-windows-y-wsl.md`). Así el plan, la deriva, la
/// migración y la retirada las tratan igual que a un enlace simbólico.
pub fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// Texto con el que se guarda y se compara el destino de un enlace.
///
/// En Unix es la ruta tal cual. En Windows se normaliza: barras invertidas y sin el prefijo
/// `\\?\` que añaden la API de bajo nivel y `canonicalize`, de modo que el destino deseado
/// y el que se lee del disco (de un enlace o de una junction) coinciden.
pub fn link_text(path: &Path) -> String {
    #[cfg(windows)]
    {
        windows_text(&path.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        path.display().to_string()
    }
}

/// `canonicalize` sin el prefijo `\\?\` de Windows.
///
/// Las rutas «verbatim» confunden a `cmd.exe` (no admite una carpeta de trabajo UNC) y a las
/// comparaciones de texto. En Unix es igual que [`std::fs::canonicalize`].
///
/// # Errors
/// Devuelve el error de `canonicalize` (por ejemplo, si la ruta no existe).
pub fn canonical(path: &Path) -> std::io::Result<std::path::PathBuf> {
    let real = std::fs::canonicalize(path)?;
    #[cfg(windows)]
    {
        Ok(std::path::PathBuf::from(windows_text(
            &real.to_string_lossy(),
        )))
    }
    #[cfg(not(windows))]
    {
        Ok(real)
    }
}

/// Normaliza una ruta de Windows: `/` pasa a `\`, `\\?\C:\…` a `C:\…` y
/// `\\?\UNC\servidor\…` a `\\servidor\…`. Otros prefijos verbatim se conservan.
///
/// Es una función de texto pura para poder probarla en cualquier sistema.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_text(text: &str) -> String {
    let text = text.replace('/', "\\");
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.to_string(),
        _ => text,
    }
}

/// Huella del estado actual de una ruta: contenido, destino del enlace o ausencia.
///
/// Se usa en los respaldos para comprobar, antes de revertir, que nadie cambió el
/// archivo después de la aplicación.
pub fn path_fingerprint(path: &Path) -> String {
    if is_symlink(path) {
        return match std::fs::read_link(path) {
            Ok(target) => format!("link:{}", link_text(&target)),
            Err(_) => "link:?".to_string(),
        };
    }
    match std::fs::read(path) {
        Ok(bytes) => format!("file:{}", sha256_hex(&bytes)),
        Err(_) => "absent".to_string(),
    }
}

/// Crea un enlace `link` que apunta a `target`, creando las carpetas que falten.
///
/// - En Unix, un enlace simbólico.
/// - En Windows, una *junction* si el destino es una carpeta (las skills): no requiere
///   administrador ni el modo de desarrollador. Reins no crea enlaces de archivo en Windows
///   (las instrucciones se importan o se copian, ver `render`); si el destino es un archivo
///   (solo al restaurar un respaldo con un enlace ajeno) se intenta un enlace simbólico de
///   archivo, que puede fallar sin privilegios. Un destino relativo se resuelve desde la
///   carpeta del enlace, como haría el sistema.
///
/// # Errors
/// Devuelve error si no se pueden crear las carpetas o el enlace (por ejemplo, porque ya
/// existe algo en `link`).
pub fn create_symlink(target: &Path, link: &Path) -> Result<()> {
    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).map_err(|e| Error::io(link, e))
    }
    #[cfg(windows)]
    {
        let resolved = match link.parent() {
            Some(parent) if target.is_relative() => parent.join(target),
            _ => target.to_path_buf(),
        };
        if resolved.is_file() {
            std::os::windows::fs::symlink_file(target, link)
        } else {
            junction::create(&resolved, link)
        }
        .map_err(|e| Error::io(link, e))
    }
}

/// Elimina un archivo o enlace si existe; no hace nada si ya no está.
///
/// En Windows, una junction o un enlace de carpeta se quitan con `remove_dir`, que borra
/// solo el enlace y nunca el contenido de su destino.
///
/// # Errors
/// Devuelve error si existe y no se puede borrar (también si es una carpeta real).
pub fn remove_if_exists(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        #[cfg(windows)]
        Err(_) if is_symlink(path) => std::fs::remove_dir(path).map_err(|e| Error::io(path, e)),
        Err(err) => Err(Error::io(path, err)),
    }
}

/// Lista los archivos de una carpeta de forma recursiva, ordenados y relativos a ella.
///
/// # Errors
/// Se niega si encuentra un enlace simbólico: las skills deben ser autocontenidas.
pub fn list_files(root: &Path) -> Result<Vec<std::path::PathBuf>> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<std::path::PathBuf>) -> Result<()> {
        let entries = std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))?;
        for entry in entries {
            let entry = entry.map_err(|e| Error::io(dir, e))?;
            let path = entry.path();
            let kind = entry.file_type().map_err(|e| Error::io(&path, e))?;
            if kind.is_symlink() {
                return Err(Error::Refused(tr!(
                    "contiene un enlace simbólico, que no se admite: {}",
                    "it contains a symbolic link, which is not supported: {}",
                    path.display()
                )));
            } else if kind.is_dir() {
                walk(root, &path, out)?;
            } else if kind.is_file()
                && let Ok(relative) = path.strip_prefix(root)
            {
                out.push(relative.to_path_buf());
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, root, &mut out)?;
    out.sort();
    Ok(out)
}

/// Huella de una carpeta: combina la ruta relativa y el contenido de cada archivo.
///
/// # Errors
/// Devuelve error si no se puede leer algún archivo.
pub fn dir_hash(root: &Path) -> Result<String> {
    let mut hasher = Sha256::new();
    for relative in list_files(root)? {
        let path = root.join(&relative);
        let bytes = std::fs::read(&path).map_err(|e| Error::io(&path, e))?;
        let name = relative.to_string_lossy();
        // La huella es la misma en todos los sistemas: en Windows, rutas con `/`.
        #[cfg(windows)]
        let name = name.replace('\\', "/");
        hasher.update(name.as_bytes());
        hasher.update([0u8]);
        hasher.update(Sha256::digest(&bytes));
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Copia una carpeta completa (sin enlaces simbólicos) a `dest`, que no debe existir.
///
/// # Errors
/// Devuelve error si falla la lectura o la escritura.
pub fn copy_dir(src: &Path, dest: &Path) -> Result<()> {
    for relative in list_files(src)? {
        let from = src.join(&relative);
        let to = dest.join(&relative);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
        }
        std::fs::copy(&from, &to).map_err(|e| Error::io(&from, e))?;
    }
    std::fs::create_dir_all(dest).map_err(|e| Error::io(dest, e))
}

/// Borra una carpeta si existe.
///
/// # Errors
/// Devuelve error si existe y no se puede borrar.
pub fn remove_dir_if_exists(path: &Path) -> Result<()> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(Error::io(path, err)),
    }
}

/// Carpeta temporal única dentro de `base`; el llamador la borra al terminar.
///
/// # Errors
/// Devuelve error si no se puede crear.
pub fn unique_dir(base: &Path, prefix: &str) -> Result<std::path::PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = base.join(format!("{prefix}-{}-{nanos}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    Ok(dir)
}

/// Segundos desde 1970, para fechas de importación.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Lanza `command` y reintenta unas veces si el ejecutable está «ocupado» (`ETXTBSY`).
///
/// En Linux, ejecutar un archivo recién escrito falla con `ExecutableFileBusy` mientras otro
/// proceso del mismo programa, recién creado con `fork`, conserva un instante su descriptor de
/// escritura (pasa cuando varios hilos lanzan procesos a la vez, o si el binario se está
/// actualizando). Ese estado dura milisegundos.
///
/// # Errors
/// El error de `spawn` si es de otro tipo o persiste tras los reintentos.
pub fn spawn_retrying(command: &mut std::process::Command) -> std::io::Result<std::process::Child> {
    let mut attempt: u64 = 0;
    loop {
        match command.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 10 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(20 * attempt));
            }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn containment_resolves_parent_dirs_and_links() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("catalogo/hooks/h");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("ok.sh"), "x").unwrap();
        std::fs::write(dir.path().join("fuera.txt"), "x").unwrap();
        assert!(contained(&base.join("ok.sh"), &base).is_some());
        // `..` que sale de la carpeta, aunque el texto empiece por ella.
        assert!(contained(&base.join("../../../fuera.txt"), &base).is_none());
        assert!(
            contained(&base, &base).is_none(),
            "la carpeta misma no cuenta"
        );
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.path().join("fuera.txt"), base.join("enlace")).unwrap();
            assert!(contained(&base.join("enlace"), &base).is_none());
        }
        let root = dir.path().join("catalogo");
        assert_eq!(
            safe_relative(&base.join("ok.sh"), &root).unwrap(),
            std::path::PathBuf::from("hooks/h/ok.sh")
        );
        assert!(safe_relative(&dir.path().join("fuera.txt"), &root).is_none());
        assert!(safe_relative(&root.join("no-existe"), &root).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn private_files_and_dirs_get_restrictive_modes() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("respaldos");
        private_dir(&folder).unwrap();
        let file = folder.join("a/secreto.toml");
        write_private(&file, b"token = \"x\"").unwrap();
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&folder), 0o700);
        assert_eq!(mode(&file), 0o600);
    }

    use super::*;

    #[test]
    fn sha256_known_value() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn atomic_write_creates_parents_and_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/b/file.txt");
        write_atomic(&path, b"uno").unwrap();
        write_atomic(&path, b"dos").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "dos");
        let leftovers = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
        assert_eq!(leftovers, 1, "no deben quedar temporales");
    }

    #[test]
    fn atomic_write_failures_leave_no_temporary_file() {
        assert!(
            write_atomic(Path::new("/"), b"x").is_err(),
            "sin carpeta padre"
        );
        let dir = tempfile::tempdir().unwrap();
        // Renombrar sobre una carpeta con contenido falla: el temporal se borra.
        let target = dir.path().join("carpeta");
        std::fs::create_dir_all(target.join("dentro")).unwrap();
        assert!(write_atomic(&target, b"x").is_err());
        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["carpeta".to_string()]);
    }

    #[test]
    fn tolerant_readers_and_removers_report_real_errors() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("carpeta");
        std::fs::create_dir_all(&folder).unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "hola").unwrap();
        assert_eq!(read_optional(&dir.path().join("no")).unwrap(), None);
        assert!(read_optional(&folder).is_err(), "una carpeta no es texto");
        remove_if_exists(&dir.path().join("no")).unwrap();
        assert!(remove_if_exists(&folder).is_err(), "no borra carpetas");
        remove_dir_if_exists(&dir.path().join("no")).unwrap();
        assert!(remove_dir_if_exists(&file).is_err(), "no borra archivos");
        assert!(file.is_file() && folder.is_dir());
    }

    #[test]
    fn fingerprints_distinguish_links_files_and_absence() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "abc").unwrap();
        let folder = dir.path().join("carpeta");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("dentro.txt"), "x").unwrap();
        // Enlace a una carpeta: simbólico en Unix, junction en Windows.
        let link = dir.path().join("sub/enlace");
        create_symlink(&folder, &link).unwrap();
        assert!(is_symlink(&link) && !is_symlink(&file) && !is_symlink(&folder));
        assert!(
            link.join("dentro.txt").is_file(),
            "el enlace lleva a la carpeta"
        );
        assert_eq!(
            path_fingerprint(&link),
            format!("link:{}", link_text(&folder))
        );
        assert_eq!(
            path_fingerprint(&file),
            format!("file:{}", sha256_hex(b"abc"))
        );
        assert_eq!(path_fingerprint(&dir.path().join("no")), "absent");
        assert!(create_symlink(&file, Path::new("")).is_err());
        assert!(create_symlink(&folder, &link).is_err(), "ya existe");
        // Quitar el enlace no toca el contenido de su destino.
        remove_if_exists(&link).unwrap();
        assert!(!link.exists() && !is_symlink(&link));
        assert!(folder.join("dentro.txt").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn file_links_are_plain_symlinks_on_unix() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "abc").unwrap();
        let link = dir.path().join("enlace");
        create_symlink(&file, &link).unwrap();
        assert_eq!(path_fingerprint(&link), format!("link:{}", file.display()));
        // Un destino relativo se guarda tal cual.
        let relative = dir.path().join("relativo");
        create_symlink(Path::new("a.txt"), &relative).unwrap();
        assert_eq!(std::fs::read_to_string(&relative).unwrap(), "abc");
    }

    #[test]
    fn windows_paths_are_normalized_as_text() {
        assert_eq!(windows_text(r"\\?\C:\Users\ana"), r"C:\Users\ana");
        assert_eq!(
            windows_text("C:/Users/ana/.config/reins"),
            r"C:\Users\ana\.config\reins"
        );
        assert_eq!(windows_text(r"\\?\UNC\srv\share\x"), r"\\srv\share\x");
        assert_eq!(
            windows_text(r"\\?\Volume{abc}\x"),
            r"\\?\Volume{abc}\x",
            "otros prefijos verbatim se conservan"
        );
        let dir = tempfile::tempdir().unwrap();
        let real = canonical(dir.path()).unwrap();
        assert!(real.is_absolute() && real.is_dir());
        assert!(!real.to_string_lossy().starts_with(r"\\?\"));
        assert!(canonical(&dir.path().join("no")).is_err());
        assert_eq!(link_text(Path::new("x")), "x");
    }

    #[test]
    fn listing_refuses_symlinks_and_copies_keep_content() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir_all(src.join("b")).unwrap();
        std::fs::write(src.join("a.txt"), "1").unwrap();
        std::fs::write(src.join("b/c.txt"), "2").unwrap();
        assert_eq!(
            list_files(&src).unwrap(),
            vec![
                std::path::PathBuf::from("a.txt"),
                std::path::PathBuf::from("b/c.txt")
            ]
        );
        let copy = dir.path().join("copia");
        copy_dir(&src, &copy).unwrap();
        assert_eq!(dir_hash(&src).unwrap(), dir_hash(&copy).unwrap());
        std::fs::write(copy.join("a.txt"), "cambiado").unwrap();
        assert_ne!(dir_hash(&src).unwrap(), dir_hash(&copy).unwrap());
        // Un enlace a carpeta (junction en Windows) también se rechaza.
        create_symlink(&src.join("b"), &src.join("enlace")).unwrap();
        let err = list_files(&src).unwrap_err().to_string();
        assert!(err.contains("enlace simbólico"), "{err}");
        assert!(list_files(&dir.path().join("no")).is_err());
        let a = unique_dir(dir.path(), "x").unwrap();
        let b = unique_dir(dir.path(), "x").unwrap();
        assert!(a != b && a.is_dir() && b.is_dir());
        assert!(now_secs() > 1_600_000_000);
    }

    #[test]
    fn folders_under_a_regular_file_cannot_be_created() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("archivo");
        std::fs::write(&file, "x").unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("sub/a.txt"), "1").unwrap();
        let empty = dir.path().join("vacia");
        std::fs::create_dir_all(&empty).unwrap();

        assert!(write_atomic(&file.join("hijo.txt"), b"x").is_err());
        assert!(create_symlink(&src, &file.join("enlace")).is_err());
        assert!(unique_dir(&file, "x").is_err());
        assert!(
            copy_dir(&src, &file.join("copia")).is_err(),
            "carpeta intermedia"
        );
        assert!(
            copy_dir(&empty, &file.join("copia")).is_err(),
            "destino vacío"
        );
        // El destino tiene una carpeta donde iría un archivo: la copia falla.
        let dest = dir.path().join("dest");
        std::fs::create_dir_all(dest.join("sub/a.txt")).unwrap();
        assert!(copy_dir(&src, &dest).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "x");
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_files_break_the_folder_hash() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("privado.txt");
        std::fs::write(&file, "x").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
        let result = dir_hash(dir.path());
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(result.is_err());
    }

    /// Un ejecutable abierto para escritura da `ETXTBSY` en Linux; se lanza en cuanto se
    /// cierra.
    #[cfg(target_os = "linux")]
    #[test]
    fn spawn_waits_while_the_executable_is_busy() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("ocupado");
        let mut file = std::fs::File::create(&script).unwrap();
        file.write_all(b"#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(60));
            drop(file);
        });
        let status = spawn_retrying(&mut std::process::Command::new(&script))
            .unwrap()
            .wait()
            .unwrap();
        release.join().unwrap();
        assert!(status.success());
        let missing = spawn_retrying(&mut std::process::Command::new(dir.path().join("no")));
        assert_eq!(missing.unwrap_err().kind(), std::io::ErrorKind::NotFound);
    }
}
