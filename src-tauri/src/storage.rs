use crate::{attachments::AttachmentStore, database, security};
use fs2::FileExt;
use rusqlite::Connection;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    sync::Mutex,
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
    _session_lock: File,
}

impl LocalStorage {
    pub fn initialize(root: &Path) -> Result<Self, Error> {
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

        let database_dir = root.join("database");
        match fs::symlink_metadata(&database_dir) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // Refuse to generate a replacement key if classified files already exist.
                if fs::read_dir(root.join("attachments"))?.next().is_some()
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

        let mut wrapped = Vec::new();
        File::open(database_dir.join("master.dpapi"))?
            .take(16_385)
            .read_to_end(&mut wrapped)?;
        if wrapped.is_empty() || wrapped.len() > 16_384 {
            return Err(io::Error::other("invalid DPAPI key envelope size").into());
        }
        let master = security::unprotect(&wrapped)?;
        let key = security::derive(&master, b"sqlcipher");
        let (connection, cipher_version) =
            database::open(&database_dir.join("village.db"), &key, false)?;
        let attachments = AttachmentStore::new(
            root.join("attachments"),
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
            _session_lock: session_lock,
        })
    }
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
            2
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
