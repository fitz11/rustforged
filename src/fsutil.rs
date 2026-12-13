//! File writes that behave well in synced folders, and safe folder walking.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Folders already visited in a walk. Symlinked folders are followed (a linked asset pack
/// works), but a link back up the tree would otherwise make the walk loop forever.
#[derive(Default)]
pub struct VisitedDirs(HashSet<PathBuf>);

impl VisitedDirs {
    /// True the first time `dir` (or another path to the same folder) is seen.
    pub fn first_visit(&mut self, dir: &Path) -> bool {
        match std::fs::canonicalize(dir) {
            Ok(real) => self.0.insert(real),
            // Can't tell where it leads; reading it will fail or show what it can
            Err(_) => true,
        }
    }
}

/// Whether renaming `from` to `to` would replace a different file. Changing only the
/// letter case is fine on case-insensitive file systems, where `to` "exists" because it
/// is `from`; on a case-sensitive one a file with exactly that name is a different file.
pub fn rename_would_replace(from: &Path, to: &Path) -> bool {
    if from == to || !to.exists() {
        return false;
    }
    let (Some(dir), Some(name)) = (to.parent(), to.file_name()) else {
        return true;
    };
    let case_only = from.parent() == Some(dir)
        && from.file_name().is_some_and(|old| {
            old.to_string_lossy().to_lowercase() == name.to_string_lossy().to_lowercase()
        });
    if !case_only {
        return true;
    }
    std::fs::read_dir(dir)
        .map(|mut entries| entries.any(|e| e.is_ok_and(|e| e.file_name() == name)))
        .unwrap_or(true)
}

/// Writes `contents` to `path` atomically: the data goes to a hidden temp file in the same
/// folder, is flushed to disk, then renamed over the target. Readers and sync clients see
/// either the old file or the new one, never a partly written file.
pub fn write_atomic(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let existing_permissions = std::fs::metadata(path).ok().map(|m| m.permissions());

    let mut builder = tempfile::Builder::new();
    builder.prefix(".rustforged-").suffix(".tmp");
    // Temp files default to owner-only; create like a normal file instead (umask applies)
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o666));
    }
    let mut temp = builder.tempfile_in(dir)?;

    temp.write_all(contents)?;
    if let Some(permissions) = existing_permissions {
        temp.as_file().set_permissions(permissions)?;
    }
    temp.as_file().sync_all()?;
    // Sync clients and virus scanners open files they've just seen change, and on Windows
    // a file someone has open can't be replaced: wait for them to finish
    let mut temp = Some(temp);
    retry_while_busy(&PERSIST_RETRY_DELAYS, || {
        let file = temp.take().expect("put back after each failed attempt");
        file.persist(path).map(drop).map_err(|e| {
            temp = Some(e.file);
            e.error
        })
    })?;
    // Flush the folder too, so the rename itself survives a crash or power cut (Unix only;
    // on Windows the rename is durable once it returns)
    #[cfg(unix)]
    if let Err(e) = std::fs::File::open(dir).and_then(|d| d.sync_all()) {
        bevy::log::debug!("Couldn't flush {:?}: {}", dir, e);
    }
    Ok(())
}

/// Pauses before each retry of replacing a file that's in use: about 1.5s in all.
const PERSIST_RETRY_DELAYS: [Duration; 5] = [
    Duration::from_millis(50),
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(400),
    Duration::from_millis(800),
];

/// Runs `attempt`, and again after each delay while it fails because another program has
/// the file open. Other errors are returned at once.
fn retry_while_busy<T>(
    delays: &[Duration],
    mut attempt: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    let mut delays = delays.iter();
    loop {
        match attempt() {
            Err(e) if is_file_busy(&e) => match delays.next() {
                Some(delay) => {
                    bevy::log::debug!("File busy ({}), retrying in {:?}", e, delay);
                    std::thread::sleep(*delay);
                }
                None => return Err(e),
            },
            result => return result,
        }
    }
}

/// Whether an error means another program has the file open or locked, which passes.
fn is_file_busy(e: &std::io::Error) -> bool {
    use std::io::ErrorKind;
    // Windows: ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION have no ErrorKind of their own
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    matches!(
        e.kind(),
        ErrorKind::PermissionDenied | ErrorKind::ResourceBusy | ErrorKind::Interrupted
    ) || (cfg!(windows) && matches!(e.raw_os_error(), Some(SHARING_VIOLATION | LOCK_VIOLATION)))
}

/// Like [`write_atomic`], but leaves the file alone when it already has these contents: no
/// new modification time, so nothing for a sync client to upload. Returns whether it wrote.
pub fn write_if_changed(path: &Path, contents: &[u8]) -> std::io::Result<bool> {
    if std::fs::read(path).is_ok_and(|existing| existing == contents) {
        return Ok(false);
    }
    write_atomic(path, contents)?;
    Ok(true)
}

/// Short content hash (leading 128 bits of BLAKE3, hex) for telling file versions apart.
pub fn content_hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex()[..32].to_string()
}

/// This machine's host name, used to say which machine last saved a map.
pub fn machine_name() -> Option<String> {
    let name = gethostname::gethostname()
        .to_string_lossy()
        .trim()
        .to_string();
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {

    #[test]
    fn test_rename_would_replace() {
        let dir = tempfile::tempdir().unwrap();
        let orc = dir.path().join("orc.png");
        let goblin = dir.path().join("goblin.png");
        std::fs::write(&orc, "orc").unwrap();
        std::fs::write(&goblin, "goblin").unwrap();

        assert!(super::rename_would_replace(&orc, &goblin));
        assert!(!super::rename_would_replace(
            &orc,
            &dir.path().join("ogre.png")
        ));
        // Case only: never a different file unless one with exactly that name exists
        let upper = dir.path().join("Orc.png");
        assert!(!super::rename_would_replace(&orc, &upper));
    }

    #[cfg(unix)]
    #[test]
    fn test_visited_dirs_stops_symlink_loops() {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("inner");
        std::fs::create_dir(&inner).unwrap();
        std::os::unix::fs::symlink(dir.path(), inner.join("back-up")).unwrap();

        let mut visited = super::VisitedDirs::default();
        assert!(visited.first_visit(dir.path()));
        assert!(visited.first_visit(&inner));
        assert!(!visited.first_visit(&inner.join("back-up")));
    }

    use super::*;

    #[test]
    fn test_write_atomic_replaces_contents_without_leaving_temp_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("map.json");
        std::fs::write(&path, "old").unwrap();

        write_atomic(&path, b"new").unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["map.json"]);
    }

    #[cfg(unix)]
    #[test]
    fn test_write_atomic_keeps_existing_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("map.json");
        std::fs::write(&path, "old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();

        write_atomic(&path, b"new").unwrap();

        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
    }

    #[test]
    fn test_retry_while_busy_waits_out_a_busy_file() {
        let mut attempts = 0;
        let result = retry_while_busy(&[Duration::ZERO; 3], || {
            attempts += 1;
            if attempts < 3 {
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
            } else {
                Ok(attempts)
            }
        });
        assert_eq!(result.unwrap(), 3);
    }

    #[test]
    fn test_retry_while_busy_gives_up() {
        let mut attempts = 0;
        let result: std::io::Result<()> = retry_while_busy(&[Duration::ZERO; 2], || {
            attempts += 1;
            Err(std::io::Error::from(std::io::ErrorKind::ResourceBusy))
        });
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::ResourceBusy);
        assert_eq!(attempts, 3);
    }

    #[test]
    fn test_retry_while_busy_returns_other_errors_at_once() {
        let mut attempts = 0;
        let result: std::io::Result<()> = retry_while_busy(&[Duration::ZERO; 2], || {
            attempts += 1;
            Err(std::io::Error::from(std::io::ErrorKind::NotFound))
        });
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::NotFound);
        assert_eq!(attempts, 1);
    }

    #[test]
    fn test_write_if_changed_skips_identical_contents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("map.json");

        assert!(write_if_changed(&path, b"one").unwrap());
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        assert!(!write_if_changed(&path, b"one").unwrap());
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            modified
        );
        assert!(write_if_changed(&path, b"two").unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
    }
}
