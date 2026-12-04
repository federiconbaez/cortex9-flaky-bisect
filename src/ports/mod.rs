//! Puertos: repositorio, ejecución de la prueba y diario de observaciones.
use crate::domain::posterior::Outcome;
use crate::domain::session::Record;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct PortError(pub String);

impl fmt::Display for PortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PortError {}

pub type Result<T> = std::result::Result<T, PortError>;

pub trait Repo {
    /// Commits de `good` a `bad` por la línea de ancestría, empezando por `good` y terminando en `bad`.
    fn commits(&self, good: &str, bad: &str) -> Result<Vec<String>>;
    fn subject(&self, sha: &str) -> Result<String>;
    /// Deja `sha` listo para probar y devuelve el directorio donde correr la prueba.
    fn prepare(&self, sha: &str) -> Result<PathBuf>;
    fn cleanup(&self) -> Result<()>;
}

pub trait Runner {
    fn run(&self, dir: &Path, sha: &str) -> Result<Outcome>;
}

pub trait Journal {
    fn load(&self) -> Result<Option<Record>>;
    fn save(&self, r: &Record) -> Result<()>;
}
