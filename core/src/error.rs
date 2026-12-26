//! Tipo de error común del núcleo.
//!
//! Todas las funciones públicas devuelven [`Result<T>`]. Cada variante incluye el
//! contexto necesario (normalmente la ruta) para que el mensaje sea útil sin tener que
//! depurar.

use std::path::{Path, PathBuf};

use crate::tr;

/// Error del núcleo de Reins.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Fallo de entrada/salida al acceder a una ruta concreta.
    #[error("{}", tr!("no se pudo acceder a {}: {source}", "could not access {}: {source}", path.display()))]
    Io {
        /// Ruta implicada.
        path: PathBuf,
        /// Error original del sistema.
        source: std::io::Error,
    },

    /// Un archivo existe pero su contenido no se puede interpretar.
    #[error("{}", tr!("formato inválido en {}: {message}", "invalid format in {}: {message}", path.display()))]
    Parse {
        /// Archivo implicado.
        path: PathBuf,
        /// Descripción del problema.
        message: String,
    },

    /// La operación no se puede realizar en el estado actual (por ejemplo, hay conflictos).
    #[error("{0}")]
    Refused(String),
}

/// Resultado con el error del núcleo.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// Construye un [`Error::Io`] asociando la ruta al error del sistema.
    pub fn io(path: &Path, source: std::io::Error) -> Self {
        Error::Io {
            path: path.to_path_buf(),
            source,
        }
    }

    /// Construye un [`Error::Parse`] con la ruta y un mensaje.
    pub fn parse(path: &Path, message: impl Into<String>) -> Self {
        Error::Parse {
            path: path.to_path_buf(),
            message: message.into(),
        }
    }
}
