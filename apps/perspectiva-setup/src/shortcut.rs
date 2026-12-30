//! Windows shortcuts, written as [MS-SHLLINK] describes them. Asking Windows to write one takes COM,
//! which is not to be had without `unsafe`.

use std::path::Path;

const HAS_LINK_INFO: u32 = 0x02;
const HAS_NAME: u32 = 0x04;
const HAS_WORKING_DIR: u32 = 0x10;
const HAS_ARGUMENTS: u32 = 0x20;
const IS_UNICODE: u32 = 0x80;
const HAS_EXP_STRING: u32 = 0x200;
const PREFER_EXP_STRING: u32 = 0x0200_0000;

pub struct Shortcut<'a> {
    pub target: &'a Path,
    pub arguments: &'a str,
    /// Shown when the pointer rests on it.
    pub about: &'a str,
}

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// The narrow copy of a path, for programs of another age. The wide one is what is read.
fn narrow(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| u8::try_from(c).ok().filter(u8::is_ascii).unwrap_or(b'?'))
        .collect()
}

fn size(bytes: usize) -> [u8; 4] {
    u32::try_from(bytes).unwrap_or(u32::MAX).to_le_bytes()
}

impl Shortcut<'_> {
    pub fn bytes(&self) -> Vec<u8> {
        let target = self.target.to_string_lossy();
        let folder = self.target.parent().unwrap_or(self.target).to_string_lossy();
        let mut flags =
            HAS_LINK_INFO | HAS_NAME | HAS_WORKING_DIR | IS_UNICODE | HAS_EXP_STRING | PREFER_EXP_STRING;
        if !self.arguments.is_empty() {
            flags |= HAS_ARGUMENTS;
        }

        // Header: its size, what kind of file it is, the flags, then a normal file with neither dates
        // nor size, whose first icon and usual window are used.
        let mut out = vec![
            0x4c, 0, 0, 0, 0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46,
        ];
        out.extend(flags.to_le_bytes());
        out.extend(0x20u32.to_le_bytes());
        out.extend([0; 24 + 4 + 4]);
        out.extend(1u32.to_le_bytes());
        out.extend([0; 2 + 2 + 4 + 4]);

        // Where the target is: on a fixed disk, by its path in both alphabets.
        const HEAD: usize = 0x24;
        const VOLUME: usize = 0x11;
        let (thin, fat) = (narrow(&target), wide(&target));
        let path = HEAD + VOLUME;
        let suffix = path + thin.len() + 1;
        let wide_path = suffix + 1;
        let wide_suffix = wide_path + fat.len() + 2;
        for v in [
            wide_suffix + 2,
            HEAD,
            1,
            HEAD,
            path,
            0,
            suffix,
            wide_path,
            wide_suffix,
        ] {
            out.extend(size(v));
        }
        for v in [VOLUME, 3, 0, 0x10] {
            out.extend(size(v));
        }
        out.push(0);
        out.extend(&thin);
        out.extend([0, 0]);
        out.extend(&fat);
        out.extend([0; 4]);

        let mut string = |s: &str| {
            let units = u16::try_from(s.encode_utf16().count()).unwrap_or(u16::MAX);
            out.extend(units.to_le_bytes());
            out.extend(wide(s).into_iter().take(usize::from(units) * 2));
        };
        string(self.about);
        string(&folder);
        if !self.arguments.is_empty() {
            string(self.arguments);
        }

        // The target once more, in the block of paths with variables: when told to prefer it, Windows needs no list
        // of folder identifiers.
        out.extend(size(0x314));
        out.extend(0xa000_0001u32.to_le_bytes());
        for (mut field, length) in [(thin, 260), (fat, 520)] {
            field.truncate(length - 2);
            field.resize(length, 0);
            out.extend(field);
        }
        out.extend([0; 4]);
        out
    }
}
