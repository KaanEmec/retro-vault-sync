//! Reading what the systems report. Kept apart from the calls so that every system's
//! rules are tested everywhere.

/// Whether a process, given as a name or path, is the program `wanted`.
pub(super) fn is_program(process: &str, wanted: &str) -> bool {
    let bare = |name: &str| {
        let name = name.to_lowercase();
        name.strip_suffix(".exe").or_else(|| name.strip_suffix(".app")).unwrap_or(&name).to_string()
    };
    let wanted = bare(wanted);
    let last = process.rsplit(['/', '\\']).next().unwrap_or(process);
    // A macOS app may run a binary with another name.
    bare(last) == wanted
        || process.to_lowercase().contains(&format!("/{wanted}.app/contents/macos/"))
}

/// A share address without `user:password@`.
#[cfg(any(unix, test))]
pub(super) fn without_login(source: &str) -> String {
    let start = source.find("//").map_or(0, |at| at + 2);
    let (scheme, rest) = source.split_at(start);
    let host_end = rest.find('/').unwrap_or(rest.len());
    match rest[..host_end].rfind('@') {
        Some(at) => format!("{scheme}{}", &rest[at + 1..]),
        None => source.to_string(),
    }
}

/// Names from `tasklist /FO CSV /NH`.
#[cfg(any(windows, test))]
pub(super) fn tasklist(output: &str) -> Vec<String> {
    let first = |line: &str| Some(line.strip_prefix('"')?.split_once('"')?.0.to_string());
    output.lines().filter_map(first).collect()
}

/// One line of `/proc/self/mounts` or `/etc/fstab`.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Mount {
    pub source: String,
    pub point: String,
    pub file_system: String,
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn mounts(table: &str) -> Vec<Mount> {
    // Spaces and the like are written as octal, such as `\040`.
    let unescape = |text: &str| {
        let mut bytes = Vec::new();
        let mut rest = text.as_bytes();
        while let Some((&byte, tail)) = rest.split_first() {
            let code = (byte == b'\\')
                .then(|| tail.get(..3))
                .flatten()
                .and_then(|d| u8::from_str_radix(std::str::from_utf8(d).ok()?, 8).ok());
            bytes.push(code.unwrap_or(byte));
            rest = if code.is_some() { &tail[3..] } else { tail };
        }
        String::from_utf8_lossy(&bytes).into_owned()
    };
    table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut columns = line.split_whitespace();
            Some(Mount {
                source: unescape(columns.next()?),
                point: unescape(columns.next()?),
                file_system: columns.next()?.to_string(),
            })
        })
        .collect()
}

#[cfg(any(unix, test))]
pub(super) fn is_network(file_system: &str) -> bool {
    ["nfs", "nfs4", "cifs", "smb3", "smbfs", "afpfs", "webdav", "davfs", "fuse.sshfs", "9p"]
        .contains(&file_system)
}
