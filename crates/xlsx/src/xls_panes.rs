//! IA fork: frozen panes of an Excel 97-2003 workbook. `craft-xls`, which the original project
//! reads `.xls` with since 0.20, keeps WINDOW2's display flags but not PANE, so this walks the
//! Workbook stream's records itself: per worksheet substream, WINDOW2 fFrozen, then PANE
//! ([MS-XLS] 2.4.346, 2.4.189). Anything damaged or missing freezes nothing.

use gridcraft_core::{MAX_COLS, MAX_ROWS};

/// Frozen `(rows, cols)` per substream after the workbook globals, in file order.
pub(crate) fn frozen_panes(bytes: &[u8]) -> Vec<Option<(u32, u32)>> {
    let Ok(file) = craft_cfb::CompoundFile::open(bytes) else { return vec![] };
    let Some(stream) = ["Workbook", "Book"].iter().find_map(|name| file.read_path(name).ok()) else { return vec![] };
    let mut out = vec![];
    // `sheet`: inside a worksheet substream (its index in `out`); `depth`: BOF nesting.
    let (mut at, mut depth, mut sheet, mut frozen) = (0usize, 0usize, None::<usize>, false);
    while let Some(head) = stream.get(at..at.saturating_add(4)) {
        let kind = u16::from_le_bytes([head[0], head[1]]);
        let len = usize::from(u16::from_le_bytes([head[2], head[3]]));
        let body = stream.get(at + 4..at + 4 + len).unwrap_or(&[]);
        at = at + 4 + len;
        let u16_at = |i: usize| body.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
        match kind {
            // BOF: dt 0x0010 starts a worksheet; the globals (0x0005) and other sheets do not.
            0x0809 => {
                depth += 1;
                if depth == 1 && u16_at(2) == Some(0x0010) {
                    out.push(None);
                    sheet = Some(out.len() - 1);
                } else if depth == 1 {
                    sheet = None;
                }
                frozen = false;
            }
            0x000A => depth = depth.saturating_sub(1),
            0x023E if depth == 1 && sheet.is_some() => frozen = u16_at(0).is_some_and(|f| f & 0x0008 != 0),
            0x0041 if depth == 1 && frozen => {
                if let (Some(x), Some(y), Some(i)) = (u16_at(0), u16_at(2), sheet) {
                    let (x, y) = (u32::from(x), u32::from(y));
                    if (x > 0 || y > 0)
                        && x < MAX_COLS
                        && y < MAX_ROWS
                        && let Some(slot) = out.get_mut(i)
                    {
                        *slot = Some((y, x));
                    }
                }
            }
            _ => {}
        }
    }
    out
}
