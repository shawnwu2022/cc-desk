//! Revision-checked workspace writes. Never writes native CLI configuration.
#![allow(dead_code)]

use super::profiles::{error, Profile};
use super::types::{SafeError, WireU64};
use super::workspace::RegisteredProject;
use crate::version_history::maintenance::{process_admissions, AdmissionGate};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use uuid::Uuid;

const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WorkspaceDocument {
    pub(crate) schema_version: u32,
    pub(crate) revision: WireU64,
    pub(crate) profiles: BTreeMap<String, Profile>,
    #[serde(default)]
    pub(crate) registered_projects: BTreeMap<String, RegisteredProject>,
    #[serde(flatten)]
    pub(crate) extra: Map<String, Value>,
}

impl Default for WorkspaceDocument {
    fn default() -> Self {
        Self {
            schema_version: 1,
            revision: WireU64::parse("0").expect("canonical zero"),
            profiles: BTreeMap::new(),
            registered_projects: BTreeMap::new(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum Patch {
    Create {
        profile: Profile,
    },
    Update {
        id: String,
        changes: Map<String, Value>,
    },
    Delete {
        id: String,
    },
}

#[cfg(all(windows, feature = "remote-observer"))]
#[derive(Debug, Clone, Copy)]
struct VerifiedRevision {
    digest: [u8; 32],
    revision: WireU64,
}

#[derive(Debug, Clone)]
pub(crate) struct WorkspaceRepository {
    path: PathBuf,
    admission: AdmissionGate,
    #[cfg(all(windows, feature = "remote-observer"))]
    verified_revision: std::sync::Arc<parking_lot::Mutex<Option<VerifiedRevision>>>,
    #[cfg(test)]
    read_count: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriteStage {
    BeforeSync,
    BeforeReplace,
    AfterReplace,
}

impl WorkspaceRepository {
    #[cfg(test)]
    pub(crate) fn open(path: PathBuf) -> Result<Self, SafeError> {
        Self::open_admitted(path, AdmissionGate::new())
    }

    pub(crate) fn open_admitted(
        path: PathBuf,
        admission: AdmissionGate,
    ) -> Result<Self, SafeError> {
        if !path.is_absolute() || path.file_name().is_none() {
            return Err(SafeError::invalid("workspacePath"));
        }
        Ok(Self {
            path,
            admission,
            #[cfg(all(windows, feature = "remote-observer"))]
            verified_revision: Default::default(),
            #[cfg(test)]
            read_count: Default::default(),
        })
    }

    pub(crate) fn admission(&self) -> &AdmissionGate {
        &self.admission
    }

    pub(crate) fn metadata_directory(&self) -> &Path {
        self.path.parent().expect("validated workspace parent")
    }

    pub(crate) fn production() -> Result<Self, SafeError> {
        let home = dirs::home_dir().ok_or_else(|| error("HOME_UNAVAILABLE"))?;
        Self::open_admitted(
            home.join(".cc-box").join("cli-workspace.v1.json"),
            process_admissions(),
        )
    }

    fn lock(&self) -> Result<File, SafeError> {
        let parent = self.path.parent().ok_or_else(|| error("INVALID_PATH"))?;
        fs::create_dir_all(parent).map_err(|_| error("STORAGE_IO"))?;
        let name = self.path.file_name().ok_or_else(|| error("INVALID_PATH"))?;
        let mut lock_name = name.to_os_string();
        lock_name.push(".lock");
        let lock_path = parent.join(lock_name);
        check_regular_or_missing(&lock_path)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(lock_path).map_err(|_| error("STORAGE_IO"))?;
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(TryLockError::WouldBlock) => return Err(error("STORAGE_BUSY")),
                Err(TryLockError::Error(_)) => return Err(error("STORAGE_IO")),
            }
        }
    }

    pub(crate) fn read(&self) -> Result<WorkspaceDocument, SafeError> {
        let _lock = self.lock()?;
        self.read_locked()
    }

    /// Revalidate the current bytes under the same lock as a full workspace
    /// read. Only a revision already obtained by fully validating identical
    /// content can be reused; filesystem errors and changed bytes still fail closed.
    #[cfg(all(windows, feature = "remote-observer"))]
    pub(crate) fn read_verified_revision(&self) -> Result<WireU64, SafeError> {
        let _lock = self.lock()?;
        let Some(bytes) = self.read_bytes_locked()? else {
            return Ok(WorkspaceDocument::default().revision);
        };
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(error("WORKSPACE_TOO_LARGE"));
        }
        let digest: [u8; 32] = ring::digest::digest(&ring::digest::SHA256, &bytes)
            .as_ref()
            .try_into()
            .expect("SHA-256 digest size");
        if let Some(known) = (*self.verified_revision.lock()).filter(|known| known.digest == digest)
        {
            return Ok(known.revision);
        }
        let revision = decode_workspace(&bytes)?.revision;
        *self.verified_revision.lock() = Some(VerifiedRevision { digest, revision });
        Ok(revision)
    }

    pub(crate) fn get_profile(&self, id: &str) -> Result<Profile, SafeError> {
        self.read()?
            .profiles
            .get(id)
            .cloned()
            .ok_or_else(|| error("PROFILE_NOT_FOUND"))
    }

    #[cfg(test)]
    pub(crate) fn read_count_for_test(&self) -> usize {
        self.read_count.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn read_locked(&self) -> Result<WorkspaceDocument, SafeError> {
        #[cfg(test)]
        self.read_count
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        match self.read_bytes_locked()? {
            Some(bytes) => decode_workspace(&bytes),
            None => Ok(WorkspaceDocument::default()),
        }
    }

    fn read_bytes_locked(&self) -> Result<Option<Vec<u8>>, SafeError> {
        check_regular_or_missing(&self.path)?;
        let file = match File::open(&self.path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(error("STORAGE_IO")),
        };
        let mut bytes = Vec::new();
        file.take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| error("STORAGE_IO"))?;
        Ok(Some(bytes))
    }

    /// A narrow, lock-held transaction; callers may mutate project records, never profile data.
    pub(crate) fn transact_projects<T>(
        &self,
        expected_revision: Option<WireU64>,
        update: impl FnOnce(&mut BTreeMap<String, RegisteredProject>) -> Result<(T, bool), SafeError>,
    ) -> Result<T, SafeError> {
        let mut admission = self.admission.begin_mutation()?.preparing();
        let _lock = self.lock()?;
        let mut document = self.read_locked()?;
        if expected_revision.is_some_and(|revision| revision != document.revision) {
            return Err(error("REVISION_CONFLICT"));
        }
        let (result, changed) = update(&mut document.registered_projects)?;
        if !changed {
            return Ok(result);
        }
        for (id, project) in &document.registered_projects {
            if id != &project.project_id {
                return Err(error("PROJECT_INVALID"));
            }
            project.validate()?;
        }
        let next = document
            .revision
            .get()
            .checked_add(1)
            .ok_or_else(|| error("REVISION_EXHAUSTED"))?;
        document.revision = WireU64::parse(&next.to_string())?;
        let bytes = serde_json::to_vec_pretty(&document).map_err(|_| error("SERIALIZE_FAILED"))?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(error("WORKSPACE_TOO_LARGE"));
        }
        let ticket = admission.begin_write();
        self.write_atomic(&bytes, |_| Ok(()))?;
        ticket.completed_authoritative_write();
        Ok(result)
    }

    pub(crate) fn apply(
        &self,
        expected_revision: WireU64,
        patch: Patch,
    ) -> Result<WorkspaceDocument, SafeError> {
        self.apply_observed(expected_revision, patch, |_| Ok(()))
    }

    #[cfg(test)]
    pub(crate) fn apply_with_fault(
        &self,
        expected_revision: WireU64,
        patch: Patch,
        at: WriteStage,
    ) -> Result<WorkspaceDocument, SafeError> {
        self.apply_observed(expected_revision, patch, |stage| {
            if stage == at {
                Err(std::io::Error::other("synthetic fault"))
            } else {
                Ok(())
            }
        })
    }

    fn apply_observed(
        &self,
        expected_revision: WireU64,
        patch: Patch,
        observe: impl Fn(WriteStage) -> std::io::Result<()>,
    ) -> Result<WorkspaceDocument, SafeError> {
        let mut admission = self.admission.begin_mutation()?.preparing();
        let _lock = self.lock()?;
        let mut document = self.read_locked()?;
        if document.revision != expected_revision {
            return Err(error("REVISION_CONFLICT"));
        }
        let next = document
            .revision
            .get()
            .checked_add(1)
            .ok_or_else(|| error("REVISION_EXHAUSTED"))?;
        let next = WireU64::parse(&next.to_string())?;
        match patch {
            Patch::Create { mut profile } => {
                profile.validate()?;
                if profile.revision.get() != 0 {
                    return Err(SafeError::invalid("profile.revision"));
                }
                if document.profiles.contains_key(&profile.id) {
                    return Err(error("PROFILE_EXISTS"));
                }
                profile.revision = next;
                document.profiles.insert(profile.id.clone(), profile);
            }
            Patch::Update { id, changes } => {
                let old = document
                    .profiles
                    .get(&id)
                    .ok_or_else(|| error("PROFILE_NOT_FOUND"))?;
                let mut profile = old.patched(&changes)?;
                profile.revision = next;
                document.profiles.insert(id, profile);
            }
            Patch::Delete { id } => {
                if document.profiles.remove(&id).is_none() {
                    return Err(error("PROFILE_NOT_FOUND"));
                }
            }
        }
        document.revision = next;
        let bytes = serde_json::to_vec_pretty(&document).map_err(|_| error("SERIALIZE_FAILED"))?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(error("WORKSPACE_TOO_LARGE"));
        }
        let ticket = admission.begin_write();
        self.write_atomic(&bytes, observe)?;
        ticket.completed_authoritative_write();
        Ok(document)
    }

    fn write_atomic(
        &self,
        bytes: &[u8],
        observe: impl Fn(WriteStage) -> std::io::Result<()>,
    ) -> Result<(), SafeError> {
        let parent = self.path.parent().ok_or_else(|| error("INVALID_PATH"))?;
        let temporary = parent.join(format!(".cli-workspace-{}.tmp", Uuid::new_v4()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary).map_err(|_| error("STORAGE_IO"))?;
        let _cleanup = TemporaryPath(temporary.clone());
        file.write_all(bytes).map_err(|_| error("STORAGE_IO"))?;
        observe(WriteStage::BeforeSync).map_err(|_| error("STORAGE_IO"))?;
        file.sync_all().map_err(|_| error("STORAGE_IO"))?;
        drop(file);
        observe(WriteStage::BeforeReplace).map_err(|_| error("STORAGE_IO"))?;
        check_regular_or_missing(&self.path)?;
        replace(&temporary, &self.path).map_err(|_| error("COMMIT_STATE_UNKNOWN"))?;
        observe(WriteStage::AfterReplace).map_err(|_| error("COMMIT_STATE_UNKNOWN"))?;
        #[cfg(unix)]
        File::open(parent)
            .and_then(|dir| dir.sync_all())
            .map_err(|_| error("COMMIT_STATE_UNKNOWN"))?;
        Ok(())
    }
}

/// Pure bounded workspace decoding for held read-only admission inputs. Ordinary
/// repository reads use the same validation after acquiring their existing lock.
pub(crate) fn decode_workspace(bytes: &[u8]) -> Result<WorkspaceDocument, SafeError> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(error("WORKSPACE_TOO_LARGE"));
    }
    let raw: Value = serde_json::from_slice(bytes).map_err(|_| error("WORKSPACE_INVALID"))?;
    if raw.get("schemaVersion").and_then(Value::as_u64) != Some(1) {
        return Err(error("UNSUPPORTED_SCHEMA"));
    }
    let document: WorkspaceDocument =
        serde_json::from_value(raw).map_err(|_| error("WORKSPACE_INVALID"))?;
    for (id, profile) in &document.profiles {
        if id != &profile.id || profile.revision.get() > document.revision.get() {
            return Err(error("WORKSPACE_INVALID"));
        }
        profile.validate().map_err(|_| error("WORKSPACE_INVALID"))?;
    }
    for (id, project) in &document.registered_projects {
        if id != &project.project_id {
            return Err(error("WORKSPACE_INVALID"));
        }
        project.validate().map_err(|_| error("WORKSPACE_INVALID"))?;
    }
    Ok(document)
}

struct TemporaryPath(PathBuf);

impl Drop for TemporaryPath {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn check_regular_or_missing(path: &Path) -> Result<(), SafeError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => Ok(()),
        Ok(_) => Err(error("UNSAFE_WORKSPACE_PATH")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(error("STORAGE_IO")),
    }
}

#[cfg(not(windows))]
fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::rename(from, to)
}

#[cfg(windows)]
fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{ReplaceFileW, REPLACE_FILE_FLAGS};
    use windows_core::PCWSTR;
    if !to.exists() {
        return fs::rename(from, to);
    }
    let from: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
    let to: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
    // Both NUL-terminated buffers live until the synchronous call returns.
    unsafe {
        ReplaceFileW(
            PCWSTR(to.as_ptr()),
            PCWSTR(from.as_ptr()),
            PCWSTR::null(),
            REPLACE_FILE_FLAGS(0),
            None,
            None,
        )
    }
    .map_err(std::io::Error::other)
}
