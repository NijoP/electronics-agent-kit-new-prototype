//! Persistent project-wide engineering memory (objectives, decisions, progress, key files).
//!
//! Stored in `<app_data>/memory/<project_id>.json` (never inside authoritative project folders
//! and never storing API keys) so all agents and conversations on a project share a consistent
//! lifecycle understanding.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ProjectMemory {
    pub project_id: String,
    #[serde(default)]
    pub objectives: String,
    #[serde(default)]
    pub requirements: Vec<String>,
    #[serde(default)]
    pub decisions: Vec<String>,
    #[serde(default)]
    pub progress: Vec<String>,
    #[serde(default)]
    pub key_files: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub updated_at_ms: u64,
}

impl ProjectMemory {
    pub fn empty(project_id: impl Into<String>) -> Self {
        Self {
            project_id: project_id.into(),
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.objectives.trim().is_empty()
            && self.requirements.is_empty()
            && self.decisions.is_empty()
            && self.progress.is_empty()
            && self.key_files.is_empty()
            && self.notes.trim().is_empty()
    }

    pub fn format_for_prompt(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut out = String::from("Project memory (persistent lifecycle context):");
        if !self.objectives.trim().is_empty() {
            out.push_str("\n- Objectives: ");
            out.push_str(self.objectives.trim());
        }
        if !self.requirements.is_empty() {
            out.push_str("\n- Requirements: ");
            out.push_str(&self.requirements.join("; "));
        }
        if !self.decisions.is_empty() {
            out.push_str("\n- Decisions: ");
            out.push_str(&self.decisions.join("; "));
        }
        if !self.progress.is_empty() {
            let recent: Vec<&str> = self
                .progress
                .iter()
                .rev()
                .take(8)
                .map(String::as_str)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            out.push_str("\n- Recent progress: ");
            out.push_str(&recent.join(" | "));
        }
        if !self.key_files.is_empty() {
            out.push_str("\n- Key files: ");
            out.push_str(&self.key_files.join(", "));
        }
        if !self.notes.trim().is_empty() {
            out.push_str("\n- Notes: ");
            out.push_str(self.notes.trim());
        }
        out
    }
}

pub struct ProjectMemoryStore {
    root: PathBuf,
    lock: Mutex<()>,
}

impl ProjectMemoryStore {
    pub fn open(app_data_dir: &Path) -> Result<Self, String> {
        let root = app_data_dir.join("memory");
        fs::create_dir_all(&root).map_err(|e| format!("create memory dir: {e}"))?;
        Ok(Self {
            root,
            lock: Mutex::new(()),
        })
    }

    fn path_for(&self, project_id: &str) -> Result<PathBuf, String> {
        let safe: String = project_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if safe.is_empty() {
            return Err("invalid project id for memory".into());
        }
        Ok(self.root.join(format!("{safe}.json")))
    }

    pub fn get(&self, project_id: &str) -> Result<ProjectMemory, String> {
        let _g = self.lock.lock().map_err(|_| "memory lock poisoned")?;
        let path = self.path_for(project_id)?;
        if !path.is_file() {
            return Ok(ProjectMemory::empty(project_id));
        }
        let raw = fs::read_to_string(&path).map_err(|e| format!("read project memory: {e}"))?;
        serde_json::from_str(&raw).map_err(|e| format!("parse project memory: {e}"))
    }

    pub fn save(&self, mut mem: ProjectMemory) -> Result<ProjectMemory, String> {
        let _g = self.lock.lock().map_err(|_| "memory lock poisoned")?;
        let path = self.path_for(&mem.project_id)?;
        mem.updated_at_ms = now_ms();
        let data = serde_json::to_vec_pretty(&mem).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        {
            let mut f = fs::File::create(&tmp).map_err(|e| format!("write memory tmp: {e}"))?;
            f.write_all(&data)
                .map_err(|e| format!("write memory: {e}"))?;
            f.sync_all().map_err(|e| format!("sync memory: {e}"))?;
        }
        fs::rename(&tmp, &path).map_err(|e| format!("commit memory: {e}"))?;
        Ok(mem)
    }

    pub fn record_progress(&self, project_id: &str, entry: &str) -> Result<ProjectMemory, String> {
        let entry = entry.trim();
        if entry.is_empty() {
            return self.get(project_id);
        }
        let mut mem = self.get(project_id)?;
        if mem.progress.last().map(String::as_str) != Some(entry) {
            mem.progress.push(entry.to_string());
            if mem.progress.len() > 20 {
                let drop_n = mem.progress.len() - 20;
                mem.progress.drain(0..drop_n);
            }
        }
        self.save(mem)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_persists_and_formats_for_prompt() {
        let dir = std::env::temp_dir().join(format!("eak-mem-test-{}", uuid::Uuid::new_v4()));
        let store = ProjectMemoryStore::open(&dir).unwrap();
        let mut mem = ProjectMemory::empty("prj_stm32");
        mem.objectives = "Commercial STM32 Nucleo-64 WiFi + BLE board".into();
        mem.decisions
            .push("MCU: STM32F411RE + ESP32-C6-MINI-1".into());
        store.save(mem).unwrap();
        store
            .record_progress("prj_stm32", "Configured 4-layer stackup (r1)")
            .unwrap();

        let loaded = store.get("prj_stm32").unwrap();
        let prompt = loaded.format_for_prompt();
        assert!(prompt.contains("Commercial STM32 Nucleo-64 WiFi + BLE board"));
        assert!(prompt.contains("STM32F411RE + ESP32-C6-MINI-1"));
        assert!(prompt.contains("Configured 4-layer stackup (r1)"));
        let _ = fs::remove_dir_all(&dir);
    }
}
