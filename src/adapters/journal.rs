//! Diario en JSON (por defecto `.git/fbisect.json`) para retomar una bisección cortada.
use crate::domain::session::Record;
use crate::ports::{Journal, PortError, Result};
use std::path::PathBuf;

pub struct JsonJournal(pub PathBuf);

impl Journal for JsonJournal {
    fn load(&self) -> Result<Option<Record>> {
        match std::fs::read_to_string(&self.0) {
            Ok(s) => serde_json::from_str(&s)
                .map(Some)
                .map_err(|e| PortError(format!("{}: {e}", self.0.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(PortError(format!("{}: {e}", self.0.display()))),
        }
    }

    fn save(&self, r: &Record) -> Result<()> {
        let tmp = self.0.with_extension("json.tmp");
        let body = serde_json::to_string_pretty(r).map_err(|e| PortError(e.to_string()))?;
        std::fs::write(&tmp, body)
            .and_then(|_| std::fs::rename(&tmp, &self.0))
            .map_err(|e| PortError(format!("{}: {e}", self.0.display())))
    }
}
