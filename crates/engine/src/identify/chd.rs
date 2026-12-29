//! CHD headers. The compressed data is not read.

use crate::hash::hex;
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Chd {
    pub version: u32,
    /// Data and metadata, as arcade lists have it.
    pub sha1: String,
    pub data_sha1: String,
    /// The CHD this one needs, by its `sha1`.
    pub parent: Option<String>,
    pub media: Media,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Media {
    Cd,
    GdRom,
    Dvd,
    HardDisk,
    LaserDisc,
    Unknown,
}

pub fn read(path: &Path) -> Result<Chd> {
    let mut file = File::open(path)?;
    let mut head = [0; 0x7C];
    let cut_off = |_| Error::new(ErrorKind::InvalidData, "this CHD ends inside its header");
    file.read_exact(&mut head[..0x10]).map_err(cut_off)?;
    if !head.starts_with(b"MComprHD") {
        return Err(Error::new(ErrorKind::InvalidData, "this is not a CHD file"));
    }
    let version = u32::from_be_bytes(bytes(&head, 0x0C));
    // Offsets of: metadata, data SHA-1, combined SHA-1, parent SHA-1, end of header.
    let (metadata, data_sha1, sha1, parent, end) = match version {
        5 => (0x30, 0x40, 0x54, 0x68, 0x7C),
        4 => (0x24, 0x58, 0x30, 0x44, 0x6C),
        other => {
            let text = format!("CHD version {other} is not supported");
            return Err(Error::new(ErrorKind::Unsupported, text));
        }
    };
    file.read_exact(&mut head[0x10..end]).map_err(cut_off)?;
    let metadata = u64::from_be_bytes(bytes(&head, metadata));
    let parent = &head[parent..parent + 20];
    Ok(Chd {
        version,
        sha1: hex(&head[sha1..sha1 + 20]),
        data_sha1: hex(&head[data_sha1..data_sha1 + 20]),
        parent: parent.iter().any(|&byte| byte != 0).then(|| hex(parent)),
        media: media(&mut file, metadata).unwrap_or(Media::Unknown),
    })
}

fn bytes<const N: usize>(head: &[u8], at: usize) -> [u8; N] {
    std::array::from_fn(|i| head[at + i])
}

fn media(file: &mut File, metadata: u64) -> Result<Media> {
    file.seek(SeekFrom::Start(metadata))?;
    let mut tag = [0; 4];
    file.read_exact(&mut tag)?;
    Ok(match &tag {
        b"CHTR" | b"CHT2" | b"CHCD" => Media::Cd,
        b"CHGD" | b"CHGT" => Media::GdRom,
        b"DVD " => Media::Dvd,
        b"GDDD" => Media::HardDisk,
        b"AVAV" => Media::LaserDisc,
        _ => Media::Unknown,
    })
}
