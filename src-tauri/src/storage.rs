use crate::{attachments::AttachmentStore, database, security};
use fs2::FileExt;
use rusqlite::Connection;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc, Mutex},
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("无法打开本地数据目录")]
    Io(#[from] io::Error),
    #[error(transparent)]
    Database(#[from] database::Error),
}

pub struct LocalStorage {
    pub connection: Mutex<Connection>,
    pub cipher_version: String,
    pub(crate) population_keys: crate::population::PopulationKeys,
    pub attachments: AttachmentStore,
    pub(crate) import_snapshots: security::Secret,
    pub(crate) import_preview: security::Secret,
    pub(crate) root: PathBuf,
    pub(crate) data: PathBuf,
    pub(crate) master: security::Secret,
    pub(crate) restore_pending: AtomicBool,
    // Serialize live backup jobs and restore publication independently of ordinary reads.
    pub(crate) backup_job: Mutex<()>,
    pub(crate) automatic_backup_failure: Mutex<Option<std::time::Instant>>,
    _session_lock: Arc<File>,
}

pub(crate) struct StorageSession {
    pub(crate) root: PathBuf,
    pub(crate) recovery_pending: Mutex<bool>,
    lock: Arc<File>,
}

impl StorageSession {
    pub(crate) fn acquire(root: &Path) -> Result<Self, Error> {
        fs::create_dir_all(root.join("config"))?;
        let session_lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(root.join("config/session.lock"))?;
        session_lock.try_lock_exclusive()?;
        for dir in ["attachments", "backups", "logs", "temp"] {
            fs::create_dir_all(root.join(dir))?;
        }
        Ok(Self {
            root: root.into(),
            recovery_pending: Mutex::new(false),
            lock: Arc::new(session_lock),
        })
    }

    pub(crate) fn load(&self) -> Result<LocalStorage, Error> {
        LocalStorage::load(&self.root, Arc::clone(&self.lock))
    }
}

impl LocalStorage {
    #[cfg(test)]
    pub fn initialize(root: &Path) -> Result<Self, Error> {
        StorageSession::acquire(root)?.load()
    }

    fn load(root: &Path, session_lock: Arc<File>) -> Result<Self, Error> {
        let data = active_data(root)?;
        let database_dir = data.join("database");
        match fs::symlink_metadata(&database_dir) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // Refuse to generate a replacement key if classified files already exist.
                if data != root
                    || fs::read_dir(root.join("attachments"))?.next().is_some()
                    || fs::read_dir(root.join("backups"))?.next().is_some()
                {
                    return Err(io::Error::other("database directory is missing").into());
                }
                let stage = tempfile::Builder::new()
                    .prefix("database-init-")
                    .tempdir_in(root)?;
                let master = security::random_secret()?;
                let wrapped = security::protect(&master)?;
                let mut key_file = File::create_new(stage.path().join("master.dpapi"))?;
                key_file.write_all(&wrapped)?;
                key_file.sync_all()?;
                drop(key_file);
                let key = security::derive(&master, b"sqlcipher");
                drop(database::open(
                    &stage.path().join("village.db"),
                    &key,
                    true,
                )?);
                fs::rename(stage.path(), &database_dir)?;
                // The staging path no longer exists after rename.
            }
            Err(error) => return Err(error.into()),
        }

        let master = open_key(&database_dir.join("master.dpapi"))?;
        let key = security::derive(&master, b"sqlcipher");
        let (connection, cipher_version) =
            database::open_protected(&database_dir.join("village.db"), &key, |conn, schema| {
                crate::system::backup::protect_upgrade(root, &data, &master, conn, schema)
                    .map(|_| ())
                    .map_err(|_| database::Error::UpgradeBackup)
            })?;
        let attachments = AttachmentStore::new(
            data.join("attachments"),
            security::derive(&master, b"attachments"),
        );
        Ok(Self {
            connection: Mutex::new(connection),
            cipher_version,
            attachments,
            population_keys: crate::population::PopulationKeys {
                fields: security::derive(&master, b"resident-fields"),
                fingerprints: security::derive(&master, b"resident-fingerprints"),
            },
            import_snapshots: security::derive(&master, b"import-snapshots"),
            import_preview: security::derive(&master, b"import-preview"),
            root: root.to_path_buf(),
            data,
            master,
            restore_pending: AtomicBool::new(false),
            backup_job: Mutex::new(()),
            automatic_backup_failure: Mutex::new(None),
            _session_lock: session_lock,
        })
    }
}

pub(crate) fn open_key(path: &Path) -> io::Result<security::Secret> {
    let mut wrapped = Vec::new();
    File::open(path)?.take(16_385).read_to_end(&mut wrapped)?;
    if wrapped.is_empty() || wrapped.len() > 16_384 {
        return Err(io::Error::other("invalid DPAPI key envelope size"));
    }
    security::unprotect(&wrapped)
}

fn active_data(root: &Path) -> io::Result<PathBuf> {
    let marker = root.join("config/active-set");
    let mut value = String::new();
    match File::open(marker) {
        Ok(file) => {
            file.take(37).read_to_string(&mut value)?;
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(root.to_path_buf()),
        Err(error) => return Err(error),
    }
    let id = uuid::Uuid::parse_str(&value)
        .ok()
        .filter(|id| id.to_string() == value)
        .ok_or_else(|| io::Error::other("invalid active storage marker"))?;
    let data = root.join("data-sets").join(id.to_string());
    if !data.join("attachments").is_dir() || !data.join("database").is_dir() {
        return Err(io::Error::other("restored storage is missing"));
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_user_dpapi_round_trip_and_tamper() {
        let master = security::random_secret().unwrap();
        let mut wrapped = security::protect(&master).unwrap();
        assert_ne!(&wrapped[..], master.as_ref());
        assert_eq!(
            security::unprotect(&wrapped).unwrap().as_ref(),
            master.as_ref()
        );
        let index = wrapped.len() - 8;
        wrapped[index] ^= 1;
        assert!(security::unprotect(&wrapped).is_err());
        assert_ne!(
            security::derive(&master, b"sqlcipher").as_ref(),
            security::derive(&master, b"attachments").as_ref()
        );
        println!("current-user DPAPI round trip; tamper rejected; purpose keys differ");
    }

    #[test]
    fn isolated_storage_reopens_and_refuses_to_replace_missing_key() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let store = LocalStorage::initialize(root).unwrap();
        assert!(LocalStorage::initialize(root).is_err());
        assert_eq!(
            database::schema_version(&store.connection.lock().unwrap()).unwrap(),
            database::supported_version()
        );
        for name in [
            "attachments",
            "backups",
            "logs",
            "config",
            "temp",
            "database",
        ] {
            assert!(root.join(name).is_dir());
        }
        drop(store);
        drop(LocalStorage::initialize(root).unwrap());

        let key = root.join("database/master.dpapi");
        fs::remove_file(&key).unwrap();
        assert!(LocalStorage::initialize(root).is_err());
        assert!(!key.exists());
        assert!(root.join("database/village.db").exists());
    }
}
