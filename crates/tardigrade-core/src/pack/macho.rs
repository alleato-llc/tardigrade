//! Recognizing a macOS program (Mach-O) from its first bytes, and which
//! processors it is for, so the plan can refuse packing what would not run.
//!
//! Why it matters (found on Apple silicon, macOS with UPX 5.3.1): UPX turns
//! a macOS program into a static executable (`LC_UNIXTHREAD`, no `dyld`),
//! and Apple silicon does not start static executables that Apple did not
//! make. The kernel rejects them at `exec`, signed or not: a four-instruction
//! static program built without UPX is killed the same way. So an arm64
//! program packed by UPX cannot run. An x86_64 one packed by UPX crashed
//! under Rosetta in the same tests, for reasons not yet pinned down.

/// `CPU_TYPE_ARM64`.
pub const ARM64: u32 = 0x0100_000c;
/// `CPU_TYPE_X86_64`.
pub const X86_64: u32 = 0x0100_0007;

/// How many bytes of a file [`cpu_types`] needs at most.
pub const HEAD: usize = 4096;

/// The processor types a Mach-O file is built for (one, or each slice of a
/// universal file), or none if `head` is not the start of a Mach-O file.
pub fn cpu_types(head: &[u8]) -> Option<Vec<u32>> {
    let le = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(head.get(at..at + 4)?.try_into().ok()?))
    };
    let be = |at: usize| -> Option<u32> {
        Some(u32::from_be_bytes(head.get(at..at + 4)?.try_into().ok()?))
    };
    match be(0)? {
        // MH_MAGIC_64 and MH_MAGIC, little-endian on disk: cputype follows.
        0xcffa_edfe | 0xcefa_edfe => Some(vec![le(4)?]),
        // FAT_MAGIC and FAT_MAGIC_64, big-endian: a count, then one entry
        // per slice. Java class files share FAT_MAGIC; their next word is
        // a version number in the tens, so a small count tells them apart.
        magic @ (0xcafe_babe | 0xcafe_babf) => {
            let count = be(4)? as usize;
            if count == 0 || count > 16 {
                return None;
            }
            let entry = if magic == 0xcafe_babe { 20 } else { 32 };
            (0..count).map(|i| be(8 + i * entry)).collect()
        }
        _ => None,
    }
}
