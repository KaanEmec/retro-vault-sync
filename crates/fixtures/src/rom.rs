//! Small cartridge ROMs and disc image headers: real header layouts, noise for content.
//! The seed makes two games of one type differ.

use crate::{bytes, put};

const KIB: usize = 1024;

/// iNES, one 16 KiB PRG bank and one 8 KiB CHR bank.
pub fn nes(seed: u64) -> Vec<u8> {
    let mut rom = b"NES\x1A\x01\x01".to_vec();
    rom.resize(16, 0);
    rom.extend(bytes(seed, 24 * KIB));
    rom
}

/// LoROM with a valid checksum pair at 0x7FB0. `copier` adds the 512-byte
/// header that old backup units put in front.
pub fn snes(seed: u64, copier: bool) -> Vec<u8> {
    let mut rom = bytes(seed, 32 * KIB);
    put(&mut rom, 0x7FB0, b"01AORE");
    put(&mut rom, 0x7FC0, b"ORBIT                ");
    // Map mode, chip, ROM size, RAM size, region, extended header marker, version.
    put(&mut rom, 0x7FD5, &[0x20, 0, 5, 0, 1, 0x33, 0]);
    put(&mut rom, 0x7FDC, &[0xFF, 0xFF, 0, 0]);
    let sum = rom.iter().fold(0u16, |s, &b| s.wrapping_add(b.into()));
    put(&mut rom, 0x7FDC, &(!sum).to_le_bytes());
    put(&mut rom, 0x7FDE, &sum.to_le_bytes());
    if copier {
        rom.splice(0..0, [0; 512]);
    }
    rom
}

fn game_boy(seed: u64, colour_flag: u8) -> Vec<u8> {
    let mut rom = bytes(seed, 32 * KIB);
    put(&mut rom, 0x134, b"ORBIT\0\0\0\0\0\0\0\0\0\0\0");
    rom[0x143] = colour_flag;
    // Cartridge type, ROM size, RAM size.
    put(&mut rom, 0x147, &[0, 0, 0]);
    rom[0x14C] = 0;
    rom[0x14D] = rom[0x134..0x14D].iter().fold(0u8, |s, &b| s.wrapping_sub(b).wrapping_sub(1));
    rom
}

/// Game Boy (0x143 = 0).
pub fn gb(seed: u64) -> Vec<u8> {
    game_boy(seed, 0)
}

/// Game Boy Color only (0x143 = 0xC0).
pub fn gbc(seed: u64) -> Vec<u8> {
    game_boy(seed, 0xC0)
}

/// Game Boy Advance, game code `AORE`.
pub fn gba(seed: u64) -> Vec<u8> {
    let mut rom = bytes(seed, 4 * KIB);
    put(&mut rom, 0xA0, b"ORBIT\0\0\0\0\0\0\0AORE01\x96");
    rom[0xBC] = 0;
    rom[0xBD] = rom[0xA0..0xBD].iter().fold(0u8, |s, &b| s.wrapping_sub(b)).wrapping_sub(0x19);
    rom
}

#[derive(Clone, Copy, Debug)]
pub enum N64Order {
    /// `.z64`
    Big,
    /// `.v64`, swapped pairs
    Swapped,
    /// `.n64`
    Little,
}

/// Nintendo 64. One seed gives the same game in all three byte orders.
pub fn n64(seed: u64, order: N64Order) -> Vec<u8> {
    let mut rom = bytes(seed, 4 * KIB);
    put(&mut rom, 0, &[0x80, 0x37, 0x12, 0x40]);
    put(&mut rom, 0x20, b"ORBIT               ");
    put(&mut rom, 0x3B, b"NORE\0");
    match order {
        N64Order::Big => {}
        N64Order::Swapped => rom.as_chunks_mut::<2>().0.iter_mut().for_each(|two| two.reverse()),
        N64Order::Little => rom.as_chunks_mut::<4>().0.iter_mut().for_each(|four| four.reverse()),
    }
    rom
}

/// Mega Drive, plain (not interleaved).
pub fn mega_drive(seed: u64) -> Vec<u8> {
    let mut rom = bytes(seed, 4 * KIB);
    put(&mut rom, 0x100, b"SEGA MEGA DRIVE ");
    put(&mut rom, 0x120, &[b' '; 0x60]);
    put(&mut rom, 0x120, b"ORBIT");
    put(&mut rom, 0x150, b"ORBIT");
    put(&mut rom, 0x180, b"GM 00000000-00");
    put(&mut rom, 0x1F0, b"JUE             ");
    rom
}

/// Nintendo DS header, game code `AORE`.
pub fn nds(seed: u64) -> Vec<u8> {
    let mut rom = bytes(seed, 4 * KIB);
    put(&mut rom, 0, b"ORBIT\0\0\0\0\0\0\0AORE01\0");
    rom[0x1E] = 0;
    rom
}

fn nintendo_disc(seed: u64, code: &[u8; 4], magic_at: usize, magic: [u8; 4]) -> Vec<u8> {
    let mut image = bytes(seed, 4 * KIB);
    put(&mut image, 0, code);
    // Maker, disc number, revision.
    put(&mut image, 4, b"01\0\0");
    put(&mut image, 0x18, &[0; 8]);
    put(&mut image, magic_at, &magic);
    put(&mut image, 0x20, &[0; 0x60]);
    put(&mut image, 0x20, b"ORBIT");
    image
}

/// GameCube disc header, game code `GORE`.
pub fn gamecube(seed: u64) -> Vec<u8> {
    nintendo_disc(seed, b"GORE", 0x1C, [0xC2, 0x33, 0x9F, 0x3D])
}

/// Wii disc header, game code `RORE`.
pub fn wii(seed: u64) -> Vec<u8> {
    nintendo_disc(seed, b"RORE", 0x18, [0x5D, 0x1C, 0x9E, 0xA3])
}
