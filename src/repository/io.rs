#[allow(clippy::disallowed_types)]
use std::path::{Path, PathBuf};
use std::{fs::Metadata, io::ErrorKind, pin::Pin};

use anyhow::{Context as _, bail};
use futures_util::{Stream, TryStreamExt};
use tokio::fs::File;
use tokio_util::io::ReaderStream;

#[derive(Clone, Debug)]
#[allow(clippy::disallowed_types)]
pub struct ScopedPath {
    allowed_path: PathBuf,
    path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct WalkingFile {
    pub metadata: Metadata,
    pub path: ScopedPath,
}

#[allow(clippy::disallowed_types)]
impl ScopedPath {
    pub fn from_allowed_dir(dir: &Path) -> ScopedPath {
        let dir = dir.canonicalize().unwrap();
        if !dir.is_dir() {
            panic!("ScopedPath::from_allowed_dir was invoked for non-directory path");
        }

        tracing::debug!(dir = dir.display().to_string(), "Initialized ScopedPath");

        Self {
            allowed_path: dir.to_path_buf(),
            path: dir.to_path_buf(),
        }
    }

    pub fn from_within(scope: &ScopedPath, path: impl AsRef<Path>) -> anyhow::Result<ScopedPath> {
        if !path.as_ref().starts_with(&scope.allowed_path) {
            bail!("The path is outside of the scope");
        }

        Ok(scope.with_new_path(path.as_ref()))
    }

    pub fn join(&self, component: impl AsRef<Path>) -> ScopedPath {
        let component = component.as_ref();

        // `PathBuf::join` replaces the whole path with an absolute one, which would let a
        // joined value escape the directory it was meant to be under (while still passing
        // the scope check below if it points elsewhere inside the scope).
        if component.has_root() {
            panic!(
                "Tried to join an absolute path onto a scoped path: {}",
                component.display()
            );
        }

        self.with_new_path(self.path.join(component))
    }

    pub fn use_relative_path(&self) -> &Path {
        self.path
            .strip_prefix(&self.allowed_path)
            .expect("The path does not being from the allowed path")
    }

    pub fn walk_files(&self) -> impl Iterator<Item = anyhow::Result<WalkingFile>> {
        let w = walkdir::WalkDir::new(&self.path);

        w.into_iter().filter_map(|dir| {
            let dir = match dir {
                Ok(dir) => dir,
                Err(err) => {
                    return Some(Err(err).context("While trying to scanning the directory"));
                }
            };

            let metadata = match dir.metadata() {
                Ok(meta) => meta,
                Err(err) => {
                    return Some(Err(err).context(format!(
                        "While trying to read the metadata: {}",
                        dir.path().display()
                    )));
                }
            };

            if !metadata.is_file() {
                return None;
            }

            let Ok(relative_path) = dir.path().strip_prefix(&self.path) else {
                return None;
            };

            Some(Ok(WalkingFile {
                metadata,
                path: self.join(relative_path),
            }))
        })
    }

    pub fn use_path(&self) -> &Path {
        &self.path
    }

    pub fn read_binary(&self) -> std::io::Result<Vec<u8>> {
        std::fs::read(&self.path)
    }

    pub fn create_dir_all(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.path)
    }

    pub async fn create_file(&self) -> std::io::Result<File> {
        tokio::fs::File::create(&self.path).await
    }

    pub async fn open_file(&self) -> std::io::Result<File> {
        tokio::fs::File::open(&self.path).await
    }

    pub async fn move_file(self, new_path: &ScopedPath) -> std::io::Result<()> {
        if new_path.exists() {
            return Err(std::io::Error::new(
                ErrorKind::AlreadyExists,
                "Tried to move the file, but the destination is already occupied",
            ));
        }

        let result = tokio::fs::rename(&self.use_path(), &new_path.use_path()).await;
        let Err(err) = result else {
            return Ok(());
        };

        if err.kind() != std::io::ErrorKind::CrossesDevices {
            return Err(err);
        }

        tracing::warn!(
            "The moving operation crosses devices: we are forced to copy then remove the original.\n  From: {}\n    To: {}",
            self.display(),
            new_path.display(),
        );

        if let Err(err) = tokio::fs::copy(&self.use_path(), &new_path.use_path()).await {
            if new_path.exists()
                && let Err(err) = tokio::fs::remove_file(&new_path.use_path()).await
            {
                tracing::warn!(
                    "The copy to the destination failed, and couldn't even remove it: {err}"
                );
            }
            return Err(err);
        }
        if let Err(err) = tokio::fs::remove_file(&self.use_path()).await {
            tracing::warn!(
                "The copy to the destination was successful, but the old file refused to be removed: {err}"
            );
        }

        Ok(())
    }

    pub async fn remove_file(&self) -> std::io::Result<()> {
        tokio::fs::remove_file(&self.path).await
    }

    pub fn write(&self, array: impl AsRef<[u8]>) -> std::io::Result<()> {
        std::fs::write(&self.path, array)
    }

    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    pub fn display(&self) -> std::path::Display<'_> {
        self.path.display()
    }

    pub fn parent(&self) -> Option<ScopedPath> {
        self.path.parent().map(|parent| self.with_new_path(parent))
    }

    fn with_new_path(&self, new_path: impl AsRef<Path>) -> Self {
        let new_path = new_path.as_ref();

        if new_path
            .components()
            .any(|component| component.as_os_str() == "..")
        {
            panic!(
                "Path contains reference to the parent dir: {}",
                new_path.display()
            );
        }

        if std::path::absolute(new_path)
            .map(|path| !path.starts_with(&self.allowed_path))
            .unwrap_or(true)
        {
            panic!("Path resolves to invalid location: {}", new_path.display());
        }

        if new_path.exists() {
            let canonicalized = new_path.canonicalize().unwrap();

            if !canonicalized.starts_with(&self.allowed_path) {
                panic!(
                    "Path resolves to invalid location:\n    Specified: {}\n    Resolved: {}",
                    new_path.display(),
                    canonicalized.display()
                );
            }
        }

        tracing::trace!(
            new_path = new_path.display().to_string(),
            allowed_path = self.allowed_path.display().to_string(),
            "New scoped path",
        );

        Self {
            allowed_path: self.allowed_path.clone(),
            path: new_path.to_path_buf(),
        }
    }
}

// The caller needs to crunch the Stream into this type somehow
pub type AnyStream = Pin<Box<dyn Stream<Item = std::result::Result<bytes::Bytes, String>> + Send>>;

pub struct LengthedStream {
    pub stream: AnyStream,
    pub len: Option<u64>,
}

impl LengthedStream {
    pub async fn from_file(file: tokio::fs::File) -> std::io::Result<Self> {
        let metadata = file.metadata().await?;

        Ok(Self {
            stream: Box::pin(
                ReaderStream::with_capacity(file, 64 * 1024).map_err(|error| error.to_string()),
            ),
            len: Some(metadata.len()),
        })
    }
}
