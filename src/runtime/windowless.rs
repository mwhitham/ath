//! A copy of `ath.exe` that Windows starts with no console window, for the
//! login item of a linked computer (spec section 15.2).
//!
//! `ath.exe` is a console program. "The system creates a new console when it
//! starts a console process" (Microsoft's "Creation of a Console"), so a task
//! that starts it at login opens a console window, and closing that window
//! ends the program. "GUI processes are not attached to a console when they
//! are created" (the same page), so a program built for the GUI subsystem
//! opens no window. The PE format documents which subsystem a program needs in
//! one field of its optional header, and Microsoft's own `editbin
//! /SUBSYSTEM:WINDOWS` makes this change to an existing program.
//!
//! A console program the copy starts would get a console of its own, and a
//! window, so each one starts with `CREATE_NO_WINDOW` ([`super::no_window`]).
//!
//! So `ath mcp link` writes a copy of the installed `ath.exe` with that field
//! set to the GUI subsystem, and the login item starts the copy. It is the same
//! program, so it works the same for a program npm installed, one from the
//! release archive, and one `cargo install` built. `ath --update` writes the
//! copy again from the new program before it starts the link again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The copy's name.
pub const FILE_NAME: &str = "ath-link.exe";

/// `IMAGE_SUBSYSTEM_WINDOWS_GUI`: the program needs no console.
const GUI: u16 = 2;
/// `IMAGE_SUBSYSTEM_WINDOWS_CUI`: the program needs a console.
const CONSOLE: u16 = 3;

/// Where the copy lives: `%LOCALAPPDATA%\athleticstandard`, which does not
/// roam with the athlete's profile, or the settings folder when that is not
/// set.
pub fn location(env: &BTreeMap<String, String>) -> Result<PathBuf, String> {
    match env.get("LOCALAPPDATA").filter(|value| !value.is_empty()) {
        Some(local) => Ok(PathBuf::from(local).join("athleticstandard").join(FILE_NAME)),
        None => Ok(crate::mcp::settings::folder(env)?.join(FILE_NAME)),
    }
}

/// Where the subsystem field and the checksum are in a Windows program, after
/// checking that `bytes` is one.
fn header(bytes: &[u8]) -> Result<(usize, usize), String> {
    let not = || "it is not a Windows program".to_string();
    if bytes.get(..2) != Some(b"MZ") {
        return Err(not());
    }
    let start = u32::from_le_bytes(bytes.get(0x3C..0x40).ok_or_else(not)?.try_into().map_err(|_| not())?) as usize;
    if bytes.get(start..start + 4) != Some(b"PE\0\0") {
        return Err(not());
    }
    // The 4-byte signature and the 20-byte file header come before the
    // optional header. PE32 (0x10b) and PE32+ (0x20b) keep the checksum at 64
    // and the subsystem at 68 from its start.
    let optional = start + 24;
    let magic = u16::from_le_bytes(bytes.get(optional..optional + 2).ok_or_else(not)?.try_into().map_err(|_| not())?);
    if magic != 0x10b && magic != 0x20b {
        return Err(not());
    }
    let (checksum, subsystem) = (optional + 64, optional + 68);
    if bytes.len() < subsystem + 2 {
        return Err(not());
    }
    Ok((subsystem, checksum))
}

/// The subsystem a Windows program names.
pub fn subsystem(bytes: &[u8]) -> Result<u16, String> {
    let (at, _) = header(bytes)?;
    Ok(u16::from_le_bytes([bytes[at], bytes[at + 1]]))
}

/// The image checksum, as `CheckSumMappedFile` computes it: the 16-bit words
/// of the file added with the carry folded back in, skipping the checksum
/// field, plus the file's length.
pub fn checksum(bytes: &[u8], field: usize) -> u32 {
    let mut sum: u64 = 0;
    for (index, pair) in bytes.chunks(2).enumerate() {
        let at = index * 2;
        if at >= field && at < field + 4 {
            continue;
        }
        let word = u16::from_le_bytes([pair[0], *pair.get(1).unwrap_or(&0)]);
        sum += u64::from(word);
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    sum = (sum & 0xFFFF) + (sum >> 16);
    (sum as u32).wrapping_add(bytes.len() as u32)
}

/// Mark a console program for the GUI subsystem, as `editbin
/// /SUBSYSTEM:WINDOWS` does. A checksum the program carries is computed again;
/// a program without one keeps none.
pub fn to_gui(bytes: &mut [u8]) -> Result<(), String> {
    let (at, field) = header(bytes)?;
    match u16::from_le_bytes([bytes[at], bytes[at + 1]]) {
        CONSOLE => {}
        GUI => return Ok(()),
        other => return Err(format!("it is for subsystem {other}, not a console program")),
    }
    bytes[at..at + 2].copy_from_slice(&GUI.to_le_bytes());
    if bytes[field..field + 4] != [0, 0, 0, 0] {
        let sum = checksum(bytes, field);
        bytes[field..field + 4].copy_from_slice(&sum.to_le_bytes());
    }
    Ok(())
}

/// Write the windowless copy of `program` at `destination`, in one step. A
/// copy that is running holds its file on Windows, so a replacement is tried
/// again for a few seconds while the stopped link ends.
pub fn write_copy(program: &Path, destination: &Path) -> Result<(), String> {
    let mut bytes = std::fs::read(program).map_err(|error| format!("{} cannot be read: {error}", program.display()))?;
    to_gui(&mut bytes).map_err(|error| format!("{} cannot start without a window: {error}", program.display()))?;
    let folder = destination.parent().ok_or("the copy has no folder")?;
    std::fs::create_dir_all(folder).map_err(|error| format!("cannot make {}: {error}", folder.display()))?;
    let temporary = folder.join(format!(".{FILE_NAME}.{}", uuid::Uuid::new_v4().simple()));
    std::fs::write(&temporary, &bytes).map_err(|error| format!("cannot write {}: {error}", temporary.display()))?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match std::fs::rename(&temporary, destination) {
            Ok(()) => return Ok(()),
            Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(200)),
            Err(error) => {
                let _ = std::fs::remove_file(&temporary);
                return Err(format!("cannot replace {}: {error}", destination.display()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The smallest header these functions read: a PE32+ console program.
    fn console_program(checksum: u32) -> Vec<u8> {
        let mut bytes = vec![0u8; 0x200];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        let optional = 0x80 + 24;
        bytes[optional..optional + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        bytes[optional + 64..optional + 68].copy_from_slice(&checksum.to_le_bytes());
        bytes[optional + 68..optional + 70].copy_from_slice(&CONSOLE.to_le_bytes());
        bytes[0x1F0] = 0x5A;
        bytes
    }

    #[test]
    fn a_console_program_is_marked_for_the_gui_subsystem_and_nothing_else_changes() {
        let before = console_program(0);
        let mut after = before.clone();
        to_gui(&mut after).unwrap();
        assert_eq!(subsystem(&after), Ok(GUI));
        let changed: Vec<usize> = (0..before.len()).filter(|&index| before[index] != after[index]).collect();
        assert_eq!(changed, [0x80 + 24 + 68], "only the subsystem field changes");
        // Marking it again changes nothing.
        let again = after.clone();
        to_gui(&mut after).unwrap();
        assert_eq!(after, again);
    }

    #[test]
    fn a_checksum_the_program_carries_is_computed_again() {
        let mut program = console_program(0x1234);
        to_gui(&mut program).unwrap();
        let field = 0x80 + 24 + 64;
        let stored = u32::from_le_bytes(program[field..field + 4].try_into().unwrap());
        assert_eq!(stored, checksum(&program, field));
        assert_ne!(stored, 0x1234);
        // The sum skips its own field, so it does not depend on what is there.
        let mut zeroed = program.clone();
        zeroed[field..field + 4].fill(0);
        assert_eq!(checksum(&zeroed, field), stored);
    }

    #[test]
    fn only_a_windows_console_program_is_copied() {
        assert!(to_gui(&mut b"\x7fELF not windows".to_vec()).unwrap_err().contains("not a Windows program"));
        let mut driver = console_program(0);
        let at = 0x80 + 24 + 68;
        driver[at..at + 2].copy_from_slice(&1u16.to_le_bytes());
        assert!(to_gui(&mut driver).unwrap_err().contains("subsystem 1"));
        let mut short = console_program(0);
        short.truncate(0x80 + 24 + 60);
        assert!(to_gui(&mut short).is_err());
    }

    #[test]
    fn the_copy_lives_in_the_local_folder_that_does_not_roam() {
        let mut env = BTreeMap::new();
        env.insert("LOCALAPPDATA".to_string(), "C:\\Users\\someone\\AppData\\Local".to_string());
        assert_eq!(
            location(&env).unwrap(),
            PathBuf::from("C:\\Users\\someone\\AppData\\Local").join("athleticstandard").join(FILE_NAME)
        );
    }
}
