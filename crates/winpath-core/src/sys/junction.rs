//! NTFS junctions (directory mount points) via `DeviceIoControl`.

use super::wide;
use std::fs;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr;
use windows_sys::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, MAX_PATH,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    GetVolumeInformationW, GetVolumePathNameW, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
const FSCTL_GET_REPARSE_POINT: u32 = 0x0009_00A8;
const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
const MAX_REPARSE_BUFFER: usize = 16 * 1024;
const FILE_SUPPORTS_REPARSE_POINTS: u32 = 0x0000_0080;
/// Header (tag + length + reserved) plus the four mount-point offsets.
const MOUNT_POINT_HEADER: usize = 8 + 8;
const NT_PREFIX: &str = r"\??\";

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is valid and owned.
        unsafe { CloseHandle(self.0) };
    }
}

fn open_reparse(path: &Path, access: u32) -> io::Result<Handle> {
    let w = wide(path);
    // SAFETY: valid NUL-terminated path; flags allow opening directories
    // and the reparse point itself rather than its target.
    let h = unsafe {
        CreateFileW(
            w.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        Ok(Handle(h))
    }
}

fn ioctl(h: &Handle, code: u32, input: &[u8], output: &mut [u8]) -> io::Result<usize> {
    let mut returned = 0u32;
    // SAFETY: buffers are valid for the lengths passed.
    let ok = unsafe {
        DeviceIoControl(
            h.0,
            code,
            if input.is_empty() {
                ptr::null()
            } else {
                input.as_ptr().cast()
            },
            input.len() as u32,
            if output.is_empty() {
                ptr::null_mut()
            } else {
                output.as_mut_ptr().cast()
            },
            output.len() as u32,
            &mut returned,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(returned as usize)
    }
}

/// Builds a `REPARSE_DATA_BUFFER` for a mount point to `target`.
fn mount_point_buffer(target: &str) -> io::Result<Vec<u8>> {
    let substitute: Vec<u16> = format!("{NT_PREFIX}{target}").encode_utf16().collect();
    let print: Vec<u16> = target.encode_utf16().collect();
    let path_bytes = (substitute.len() + 1 + print.len() + 1) * 2;
    let data_len = 8 + path_bytes;
    if 8 + data_len > MAX_REPARSE_BUFFER {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "junction target path is too long",
        ));
    }
    let u16_le = |v: usize| (v as u16).to_le_bytes();
    let mut buf = Vec::with_capacity(8 + data_len);
    buf.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    buf.extend_from_slice(&u16_le(data_len));
    buf.extend_from_slice(&[0, 0]); // reserved
    buf.extend_from_slice(&u16_le(0)); // substitute offset
    buf.extend_from_slice(&u16_le(substitute.len() * 2));
    buf.extend_from_slice(&u16_le((substitute.len() + 1) * 2)); // print offset
    buf.extend_from_slice(&u16_le(print.len() * 2));
    for c in substitute.iter().chain(&[0]).chain(&print).chain(&[0]) {
        buf.extend_from_slice(&c.to_le_bytes());
    }
    Ok(buf)
}

/// Parses the substitute name of a mount-point reparse buffer.
fn parse_mount_point(buf: &[u8]) -> io::Result<PathBuf> {
    let invalid = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    if buf.len() < MOUNT_POINT_HEADER {
        return Err(invalid("reparse buffer too short"));
    }
    let u16_at = |i: usize| u16::from_le_bytes([buf[i], buf[i + 1]]) as usize;
    let tag = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    if tag != IO_REPARSE_TAG_MOUNT_POINT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a junction",
        ));
    }
    let (offset, len) = (u16_at(8), u16_at(10));
    let start = MOUNT_POINT_HEADER + offset;
    let bytes = buf
        .get(start..start + len)
        .ok_or_else(|| invalid("reparse buffer out of bounds"))?;
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    let s = String::from_utf16_lossy(&units);
    let s = s.strip_prefix(NT_PREFIX).unwrap_or(&s);
    Ok(PathBuf::from(s))
}

/// Creates a junction at `link` pointing to the absolute local folder `target`.
pub fn create(target: &Path, link: &Path) -> io::Result<()> {
    let target = std::path::absolute(target)?;
    let target_str = target.to_string_lossy();
    let target_str = target_str.strip_prefix(r"\\?\").unwrap_or(&target_str);
    if !crate::pathlist::is_local_absolute(target_str) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "junctions can only point to folders on local drives",
        ));
    }
    let buffer = mount_point_buffer(target_str.trim_end_matches('\\'))?;
    fs::create_dir(link)?;
    let result = open_reparse(link, GENERIC_WRITE)
        .and_then(|h| ioctl(&h, FSCTL_SET_REPARSE_POINT, &buffer, &mut []));
    if let Err(e) = result {
        let _ = fs::remove_dir(link);
        return Err(e);
    }
    Ok(())
}

/// The folder a junction points to.
pub fn target(link: &Path) -> io::Result<PathBuf> {
    let h = open_reparse(link, GENERIC_READ)?;
    let mut buf = vec![0u8; MAX_REPARSE_BUFFER];
    let n = ioctl(&h, FSCTL_GET_REPARSE_POINT, &[], &mut buf)?;
    parse_mount_point(&buf[..n])
}

/// Whether `path` is a junction (cheap attribute check first).
pub fn is_junction(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
        .unwrap_or(false)
        && target(path).is_ok()
}

/// Whether the volume holding `dir` supports reparse points (NTFS/ReFS;
/// not FAT32/exFAT). `dir` itself does not have to exist.
pub fn supports_junctions(dir: &Path) -> bool {
    let w = wide(dir);
    let mut root = [0u16; MAX_PATH as usize + 1];
    // SAFETY: `root` is a valid buffer of the stated length.
    if unsafe { GetVolumePathNameW(w.as_ptr(), root.as_mut_ptr(), root.len() as u32) } == 0 {
        return false;
    }
    let mut flags = 0u32;
    // SAFETY: `root` is NUL-terminated by the previous call.
    let ok = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut flags,
            ptr::null_mut(),
            0,
        )
    };
    ok != 0 && flags & FILE_SUPPORTS_REPARSE_POINTS != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_roundtrip() {
        let buf = mount_point_buffer(r"C:\Program Files\Тест").unwrap();
        assert_eq!(
            parse_mount_point(&buf).unwrap(),
            PathBuf::from(r"C:\Program Files\Тест")
        );
    }

    #[test]
    fn rejects_other_tags() {
        let mut buf = mount_point_buffer(r"C:\x").unwrap();
        buf[0] = 0x0C; // IO_REPARSE_TAG_SYMLINK low byte
        assert!(parse_mount_point(&buf).is_err());
        assert!(parse_mount_point(&buf[..4]).is_err());
    }
}
