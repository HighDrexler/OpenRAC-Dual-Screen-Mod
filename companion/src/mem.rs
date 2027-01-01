//! OpenRAC's game memory, addressed as the original NTSC-U executable addresses it.
//!
//! ReRAC's code names every field by its EE address (0x141408, 0x13d428, ...), as the NTSC-U decomp's
//! game_globals.h does: the addresses the level's program uses, where OpenRAC's memory has them too.
//! OpenRAC's `relocate_data` is not for these. It maps the boot executable's addresses to the level's, and
//! moves some of ReRAC's onto other data (0x15f594, which the swap gate reads, onto 0x15f554, a format
//! string). So they are read as they are; `relocate` is kept for addresses taken from the executable.

/// `openrac_api.relocate_data`.
pub type Relocate = unsafe extern "C" fn(u32) -> u32;
/// `openrac_api.relocate_level_data`.
pub type RelocateLevel = unsafe extern "C" fn(i32, u32) -> u32;

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub struct Mem {
    base: *mut u8,
    relocate: Option<Relocate>,
    relocate_level: Option<RelocateLevel>,
}

// The game's memory lives for the program; the game's thread is the only one that reads it through Mem.
unsafe impl Send for Mem {}

impl Mem {
    pub fn new(base: *mut u8, relocate: Option<Relocate>) -> Mem { Mem { base, relocate, relocate_level: None } }
    pub fn with_levels(self, relocate_level: Option<RelocateLevel>) -> Mem { Mem { relocate_level, ..self } }

    /// `relocate_data(address)`: where a global of the executable is in the level loaded now (itself without it).
    pub fn relocate(&self, address: u32) -> u32 {
        self.relocate.map_or(address, |r| unsafe { r(address) })
    }

    /// `relocate_level_data(level, address)`: where a global of `level`'s program is in the level loaded now.
    pub fn relocate_level(&self, level: i32, address: u32) -> u32 {
        self.relocate_level.map_or(address, |r| unsafe { r(level, address) })
    }

    fn at(&self, address: u32) -> *mut u8 {
        unsafe { self.base.add(address as usize) }
    }

    pub fn bytes(&self, address: u32, len: usize) -> Vec<u8> {
        let mut out = vec![0u8; len];
        unsafe { std::ptr::copy_nonoverlapping(self.at(address), out.as_mut_ptr(), len) };
        out
    }

    pub fn write_bytes(&self, address: u32, bytes: &[u8]) {
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.at(address), bytes.len()) };
    }

    pub fn u8(&self, address: u32) -> u8 { self.bytes(address, 1)[0] }
    pub fn i16(&self, address: u32) -> i16 { i16::from_le_bytes(self.bytes(address, 2).try_into().unwrap()) }
    pub fn i32(&self, address: u32) -> i32 { i32::from_le_bytes(self.bytes(address, 4).try_into().unwrap()) }
    pub fn write_u8(&self, address: u32, v: u8) { self.write_bytes(address, &[v]) }
    pub fn write_i32(&self, address: u32, v: i32) { self.write_bytes(address, &v.to_le_bytes()) }
}
