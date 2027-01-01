//! The calls that differ between operating systems. Each provides `drives`, `drive_of`,
//! `volume_id` and `processes`.

#[cfg(target_os = "linux")]
pub(super) use linux::{drive_of, drives, processes, volume_id};
#[cfg(target_os = "macos")]
pub(super) use macos::{drive_of, drives, processes, volume_id};
#[cfg(windows)]
pub(super) use windows::{drive_of, drives, processes, volume_id};

#[cfg(target_os = "macos")]
mod macos {
    use super::super::parse::{is_network, without_login};
    use super::super::{Drive, space};
    use crate::Result;
    use crate::error::IoPath;
    use std::ffi::{CStr, CString, OsStr};
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// From `sys/mount.h`; not in the `libc` crate.
    const MNT_REMOVABLE: u32 = 0x200;

    fn text(chars: &[libc::c_char]) -> String {
        let bytes: Vec<u8> = chars.iter().map(|&c| c as u8).take_while(|&c| c != 0).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn drive(found: &libc::statfs) -> Drive {
        let mount = PathBuf::from(text(&found.f_mntonname));
        let file_system = text(&found.f_fstypename);
        let block = u64::from(found.f_bsize);
        let network = found.f_flags & libc::MNT_LOCAL as u32 == 0 || is_network(&file_system);
        Drive {
            name: mount.file_name().unwrap_or(mount.as_os_str()).to_string_lossy().into_owned(),
            source: without_login(&text(&found.f_mntfromname)),
            removable: found.f_flags & MNT_REMOVABLE != 0,
            network,
            space: Some(space(
                &file_system,
                found.f_blocks.saturating_mul(block),
                found.f_bavail.saturating_mul(block),
                block,
            )),
            file_system,
            mount,
        }
    }

    pub(in super::super) fn drives() -> Result<Vec<Drive>> {
        // SAFETY: a null buffer asks only for the number of mounts.
        let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
        // SAFETY: an all-zero statfs is a valid value.
        let mut list: Vec<libc::statfs> =
            vec![unsafe { std::mem::zeroed() }; count.max(0) as usize];
        let bytes = std::mem::size_of_val(list.as_slice()) as libc::c_int;
        // SAFETY: the buffer is `bytes` long.
        let count = unsafe { libc::getfsstat(list.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
        if count < 0 {
            return Err(io::Error::last_os_error()).at("the list of drives");
        }
        list.truncate(count as usize);
        // Hidden system volumes are left out, the start-up disk is not.
        let shown = |f: &&libc::statfs| {
            f.f_flags & libc::MNT_DONTBROWSE as u32 == 0 || text(&f.f_mntonname) == "/"
        };
        Ok(list.iter().filter(shown).map(drive).collect())
    }

    pub(in super::super) fn drive_of(path: &Path) -> io::Result<Drive> {
        let path = CString::new(path.as_os_str().as_bytes())?;
        // SAFETY: an all-zero statfs is a valid value, and the path ends in NUL.
        let mut found: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(path.as_ptr(), &mut found) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(drive(&found))
    }

    pub(in super::super) fn volume_id(drive: &Drive) -> Option<String> {
        #[repr(C)]
        struct Answer {
            length: u32,
            uuid: [u8; 16],
        }
        let mount =
            CStr::from_bytes_with_nul(&[OsStr::as_bytes(drive.mount.as_os_str()), b"\0"].concat())
                .ok()?
                .to_owned();
        // SAFETY: all-zero is valid for both, and the sizes passed are the real ones.
        let mut wanted: libc::attrlist = unsafe { std::mem::zeroed() };
        wanted.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
        wanted.volattr = libc::ATTR_VOL_INFO | libc::ATTR_VOL_UUID;
        let mut answer: Answer = unsafe { std::mem::zeroed() };
        let failed = unsafe {
            libc::getattrlist(
                mount.as_ptr(),
                (&raw mut wanted).cast(),
                (&raw mut answer).cast(),
                size_of::<Answer>(),
                0,
            )
        };
        (failed == 0 && answer.uuid != [0; 16]).then(|| crate::hash::hex(&answer.uuid))
    }

    pub(in super::super) fn processes() -> io::Result<Vec<String>> {
        let output = Command::new("/bin/ps").args(["-axo", "comm="]).output()?;
        if !output.status.success() {
            return Err(io::Error::other("ps failed"));
        }
        Ok(String::from_utf8_lossy(&output.stdout).lines().map(|l| l.trim().to_string()).collect())
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::super::parse::{Mount, is_network, mounts, without_login};
    use super::super::{Drive, PATIENCE, Space, reachable, space};
    use crate::Result;
    use crate::error::IoPath;
    use std::ffi::CString;
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};

    const DRIVES: [&str; 11] = [
        "vfat", "exfat", "ntfs", "ntfs3", "fuseblk", "ext2", "ext3", "ext4", "btrfs", "xfs", "f2fs",
    ];

    fn table() -> io::Result<Vec<Mount>> {
        Ok(mounts(&std::fs::read_to_string("/proc/self/mounts")?))
    }

    fn space_of(path: &Path, file_system: &str) -> io::Result<Space> {
        let path = CString::new(path.as_os_str().as_bytes())?;
        // SAFETY: an all-zero statvfs is a valid value, and the path ends in NUL.
        let mut found: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(path.as_ptr(), &mut found) } != 0 {
            return Err(io::Error::last_os_error());
        }
        #[allow(clippy::useless_conversion)] // The types differ between processors.
        let (unit, blocks, free) =
            (u64::from(found.f_frsize), u64::from(found.f_blocks), u64::from(found.f_bavail));
        Ok(space(file_system, blocks.saturating_mul(unit), free.saturating_mul(unit), unit))
    }

    fn drive(mount: &Mount, space: Option<Space>) -> Drive {
        let point = PathBuf::from(&mount.point);
        let network = is_network(&mount.file_system);
        let device = mount.source.rsplit('/').next().unwrap_or_default();
        // A partition's flag is on its disk, one level up.
        let flagged = ["removable", "../removable"].iter().any(|file| {
            std::fs::read_to_string(format!("/sys/class/block/{device}/{file}"))
                .is_ok_and(|v| v.trim() == "1")
        });
        let in_media =
            ["/media/", "/run/media/", "/mnt/"].iter().any(|p| mount.point.starts_with(p));
        Drive {
            name: point.file_name().unwrap_or(point.as_os_str()).to_string_lossy().into_owned(),
            source: without_login(&mount.source),
            removable: !network && (flagged || device.starts_with("mmcblk") || in_media),
            network,
            space,
            file_system: mount.file_system.clone(),
            mount: point,
        }
    }

    pub(in super::super) fn drives() -> Result<Vec<Drive>> {
        let found = table().at("/proc/self/mounts")?;
        let real =
            |m: &&Mount| is_network(&m.file_system) || DRIVES.contains(&m.file_system.as_str());
        Ok(found
            .iter()
            .filter(real)
            .map(|mount| {
                let (point, kind) = (PathBuf::from(&mount.point), mount.file_system.clone());
                let patience = if is_network(&kind) { PATIENCE / 5 } else { PATIENCE };
                let space = reachable(&point.clone(), patience, move || space_of(&point, &kind));
                drive(mount, space.ok())
            })
            .collect())
    }

    /// The deepest mount above `path`. Of two at one point, the later one hides the other.
    fn holding<'a>(table: &'a [Mount], path: &Path) -> Option<&'a Mount> {
        table
            .iter()
            .filter(|m| path.starts_with(&m.point))
            .max_by_key(|m| Path::new(&m.point).components().count())
    }

    pub(in super::super) fn drive_of(path: &Path) -> io::Result<Drive> {
        let path = path.canonicalize()?;
        let table = table()?;
        let mount = holding(&table, &path).ok_or(io::ErrorKind::NotFound)?;
        // A share listed for mounting that isn't mounted leaves an empty local folder.
        let listed = mounts(&std::fs::read_to_string("/etc/fstab").unwrap_or_default());
        if holding(&listed, &path)
            .is_some_and(|m| is_network(&m.file_system) && !is_network(&mount.file_system))
        {
            return Err(io::ErrorKind::NotConnected.into());
        }
        Ok(drive(mount, Some(space_of(&path, &mount.file_system)?)))
    }

    pub(in super::super) fn volume_id(drive: &Drive) -> Option<String> {
        let device = Path::new(&drive.source).canonicalize().ok();
        // The table can name a device that isn't there, such as `/dev/root`.
        let number = std::fs::metadata(&drive.mount).ok().map(|mount| mount.dev());
        let links = std::fs::read_dir("/dev/disk/by-uuid").ok()?;
        links
            .flatten()
            .find(|link| {
                let path = link.path();
                let is_named = device.is_some() && path.canonicalize().ok() == device;
                is_named || std::fs::metadata(path).is_ok_and(|disk| Some(disk.rdev()) == number)
            })
            .map(|link| link.file_name().to_string_lossy().into_owned())
    }

    pub(in super::super) fn processes() -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir("/proc")?.flatten() {
            // Processes may end while we read.
            if let Ok(line) = std::fs::read(entry.path().join("cmdline")) {
                let first = line.split(|&b| b == 0).next().unwrap_or_default();
                names.push(String::from_utf8_lossy(first).into_owned());
            }
            if let Ok(name) = std::fs::read_to_string(entry.path().join("comm")) {
                names.push(name.trim().to_string());
            }
        }
        Ok(names)
    }
}

#[cfg(windows)]
mod windows {
    use super::super::{Drive, PATIENCE, reachable, space};
    use crate::Result;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDiskFreeSpaceW, GetDriveTypeW, GetLogicalDrives,
        GetVolumeInformationW, GetVolumePathNameW,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::WindowsProgramming::{DRIVE_REMOTE, DRIVE_REMOVABLE};

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain([0]).collect()
    }

    fn text(chars: &[u16]) -> String {
        let end = chars.iter().position(|&c| c == 0).unwrap_or(chars.len());
        String::from_utf16_lossy(&chars[..end])
    }

    struct Volume {
        label: String,
        file_system: String,
        serial: u32,
    }

    fn volume(root: &[u16]) -> io::Result<Volume> {
        let (mut label, mut file_system, mut serial) = ([0u16; 261], [0u16; 261], 0);
        // SAFETY: `root` ends in NUL and the lengths passed are the buffers'.
        let found = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                &mut serial,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                file_system.as_mut_ptr(),
                file_system.len() as u32,
            )
        };
        if found == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Volume { label: text(&label), file_system: text(&file_system), serial })
    }

    /// The drive with this root, such as `E:\`.
    fn drive(mount: PathBuf) -> io::Result<Drive> {
        let root = wide(&mount);
        let volume = volume(&root)?;
        let (mut free, mut total, mut sectors, mut bytes) = (0, 0, 0, 0);
        let (mut free_clusters, mut clusters) = (0, 0);
        // SAFETY: `root` ends in NUL and every pointer is to a live local.
        let (kind, sized, clustered) = unsafe {
            (
                GetDriveTypeW(root.as_ptr()),
                GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, std::ptr::null_mut()),
                GetDiskFreeSpaceW(
                    root.as_ptr(),
                    &mut sectors,
                    &mut bytes,
                    &mut free_clusters,
                    &mut clusters,
                ),
            )
        };
        if sized == 0 {
            return Err(io::Error::last_os_error());
        }
        let block = if clustered == 0 { 0 } else { u64::from(sectors) * u64::from(bytes) };
        let shown = mount.to_string_lossy().into_owned();
        Ok(Drive {
            name: if volume.label.is_empty() { shown.clone() } else { volume.label },
            source: shown,
            removable: kind == DRIVE_REMOVABLE,
            network: kind == DRIVE_REMOTE,
            space: Some(space(&volume.file_system, total, free, block)),
            file_system: volume.file_system,
            mount,
        })
    }

    pub(in super::super) fn drives() -> Result<Vec<Drive>> {
        // SAFETY: takes nothing and returns one bit per drive letter.
        let letters = unsafe { GetLogicalDrives() };
        let roots = (0..26u8)
            .filter(|i| letters & (1 << i) != 0)
            .map(|i| PathBuf::from(format!("{}:\\", char::from(b'A' + i))));
        Ok(roots
            .filter_map(|mount| {
                let look = mount.clone();
                match reachable(&mount, PATIENCE / 5, move || drive(look)) {
                    Ok(found) => Some(found),
                    Err(_) => {
                        // An empty card reader is skipped, a lost share is shown as offline.
                        // SAFETY: the path ends in NUL.
                        let remote =
                            unsafe { GetDriveTypeW(wide(&mount).as_ptr()) } == DRIVE_REMOTE;
                        remote.then(|| {
                            let shown = mount.to_string_lossy().into_owned();
                            Drive {
                                name: shown.clone(),
                                source: shown,
                                file_system: String::new(),
                                removable: false,
                                network: true,
                                space: None,
                                mount,
                            }
                        })
                    }
                }
            })
            .collect())
    }

    pub(in super::super) fn drive_of(path: &Path) -> io::Result<Drive> {
        let mut root = [0u16; 1024];
        // SAFETY: the path ends in NUL and the length passed is the buffer's.
        let found = unsafe {
            GetVolumePathNameW(wide(path).as_ptr(), root.as_mut_ptr(), root.len() as u32)
        };
        if found == 0 {
            return Err(io::Error::last_os_error());
        }
        drive(PathBuf::from(text(&root)))
    }

    /// The serial number, written as Android writes it in `/storage/XXXX-XXXX`.
    pub(in super::super) fn volume_id(drive: &Drive) -> Option<String> {
        let serial = volume(&wide(&drive.mount)).ok()?.serial;
        Some(format!("{:04X}-{:04X}", serial >> 16, serial & 0xffff))
    }

    pub(in super::super) fn processes() -> io::Result<Vec<String>> {
        // SAFETY: takes no pointers.
        let list = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if list == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let size = size_of::<PROCESSENTRY32W>() as u32;
        let mut process = PROCESSENTRY32W { dwSize: size, ..Default::default() };
        let mut names = Vec::new();
        // SAFETY: `list` is open until the end, and `process` says how large it is.
        let end = unsafe {
            let mut is_there = Process32FirstW(list, &mut process);
            while is_there != 0 {
                names.push(text(&process.szExeFile));
                is_there = Process32NextW(list, &mut process);
            }
            let end = io::Error::last_os_error();
            CloseHandle(list);
            end
        };
        // With a list cut short, an export would go on beside a launcher that runs.
        if end.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) { Ok(names) } else { Err(end) }
    }
}
