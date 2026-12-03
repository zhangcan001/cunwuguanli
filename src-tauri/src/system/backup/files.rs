use super::*;
use std::io;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER,
    OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};

// On Windows a successful atomic rename alone does not request durable publication.
pub(super) fn publish_durable(
    file: NamedTempFile,
    destination: &Path,
    replace: bool,
) -> Result<()> {
    let path = file.into_temp_path(); // close the writable handle before the move
    move_durable(&path, destination, replace)
}

pub(super) fn move_durable(path: &Path, destination: &Path, replace: bool) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let from = wide(path);
    let to = wide(destination);
    let flags = MOVEFILE_WRITE_THROUGH
        | if replace {
            MOVEFILE_REPLACE_EXISTING
        } else {
            0
        };
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), flags) } == 0 {
        return Err(super::io(io::Error::last_os_error()));
    }
    Ok(())
}

pub(super) fn regular(path: &Path) -> io::Result<File> {
    let attributes = fs::symlink_metadata(path)?;
    if !attributes.is_file() || attributes.file_attributes() & 0x400 != 0 {
        return Err(io::Error::other("not a regular local file"));
    }
    File::open(path)
}

pub(super) fn locked(path: &Path) -> io::Result<File> {
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ. Keep the checked bytes stable through restore or export.
        .custom_flags(0x0020_0000) // FILE_FLAG_OPEN_REPARSE_POINT
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.file_attributes() & 0x400 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a regular backup file",
        ));
    }
    Ok(file)
}

pub(super) struct Dialog(isize);

impl Dialog {
    pub(super) fn for_window(window: &tauri::WebviewWindow) -> Result<Self> {
        window
            .hwnd()
            .map(|handle| Self(handle.0 as isize))
            .map_err(|_| "无法打开 Windows 文件选择窗口。".into())
    }

    pub(super) fn choose(self, save: bool, fixture: Option<PathBuf>) -> Result<Option<PathBuf>> {
        if let Some(_path) = fixture {
            #[cfg(feature = "p0-fixture")]
            {
                let path = _path;
                let allowed = std::env::var_os("VILLAGE_P0_DATA_DIR")
                    .map(PathBuf::from)
                    .and_then(|path| path.parent().and_then(|p| p.canonicalize().ok()));
                let parent = path.parent().and_then(|p| p.canonicalize().ok());
                if allowed
                    .as_ref()
                    .zip(parent.as_ref())
                    .is_some_and(|(root, dir)| dir.starts_with(root))
                {
                    return ensure_extension(path).map(Some);
                }
            }
            return Err("只能通过本机文件选择窗口指定备份文件。".into());
        }
        let mut name = vec![0u16; 32768];
        let filter: Vec<u16> = "村务加密备份 (*.vmbackup)\0*.vmbackup\0\0"
            .encode_utf16()
            .collect();
        let extension: Vec<u16> = "vmbackup\0".encode_utf16().collect();
        let title: Vec<u16> = if save {
            "保存加密备份副本\0"
        } else {
            "选择加密备份文件\0"
        }
        .encode_utf16()
        .collect();
        if save {
            let proposed: Vec<u16> = "村务数据备份.vmbackup".encode_utf16().collect();
            name[..proposed.len()].copy_from_slice(&proposed);
        }
        let mut dialog = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: self.0 as _,
            lpstrFilter: filter.as_ptr(),
            nFilterIndex: 1,
            lpstrFile: name.as_mut_ptr(),
            nMaxFile: name.len() as u32,
            lpstrTitle: title.as_ptr(),
            lpstrDefExt: extension.as_ptr(),
            Flags: OFN_EXPLORER
                | OFN_DONTADDTORECENT
                | OFN_NOCHANGEDIR
                | OFN_PATHMUSTEXIST
                | if save { 0 } else { OFN_FILEMUSTEXIST },
            ..Default::default()
        };
        let chosen = unsafe {
            if save {
                GetSaveFileNameW(&mut dialog)
            } else {
                GetOpenFileNameW(&mut dialog)
            }
        };
        if chosen == 0 {
            return if unsafe { CommDlgExtendedError() } == 0 {
                Ok(None)
            } else {
                Err("无法使用 Windows 文件选择窗口。".into())
            };
        }
        use std::os::windows::ffi::OsStringExt;
        let null = name.iter().position(|&n| n == 0).unwrap_or(name.len());
        ensure_extension(PathBuf::from(std::ffi::OsString::from_wide(&name[..null]))).map(Some)
    }
}

fn ensure_extension(path: PathBuf) -> Result<PathBuf> {
    if path
        .extension()
        .and_then(|suffix| suffix.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("vmbackup"))
    {
        Ok(path)
    } else {
        Err("请选择 .vmbackup 加密备份文件。".into())
    }
}

pub(super) fn export(mut input: File, destination: &Path, live_root: &Path) -> Result<()> {
    let parent = destination
        .parent()
        .ok_or(DISK)?
        .canonicalize()
        .map_err(super::io)?;
    let live = live_root.canonicalize().map_err(super::io)?;
    if parent.starts_with(live) {
        return Err("备份副本请选择应用数据目录以外的位置。".into());
    }
    if destination.exists() {
        return Err("目标已有同名文件，请选择另一个文件名。".into());
    }
    let mut output = NamedTempFile::new_in(&parent).map_err(super::io)?;
    io::copy(&mut input, output.as_file_mut()).map_err(super::io)?;
    output.as_file().sync_all().map_err(super::io)?;
    output
        .persist_noclobber(parent.join(destination.file_name().ok_or(DISK)?))
        .map_err(|e| super::io(e.error))?;
    Ok(())
}
