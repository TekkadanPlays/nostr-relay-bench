//! Clean-room `MIT OR Apache-2.0` Rope, Buffer, Anchor, Version, and Diff engine
//! built solely over `Apache-2.0` `sum_tree::SumTree`.

pub mod buffer;
pub mod diff;
pub mod rope;

pub use buffer::{
    Anchor, Buffer, BufferId, BufferSnapshot, BufferVersion, Edit, LineEnding, OffsetRangeExt,
    Patch, ReplicaId, Selection, ToOffset, ToPoint, TransactionId,
};
pub use diff::{CharOperation, LineDiff, LineOperation, StreamingDiff};
pub use rope::{OffsetUtf16, Point, PointUtf16, Rope, TextSummary};
pub use sum_tree::{Bias, SumTree};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_chunk_rope_coordinates_and_utf16_roundtrip() {
        let mut raw = String::new();
        for i in 0..80 {
            raw.push_str(&format!("line {i:02}: café 🚀 alpha-beta\n"));
        }
        let mut rope = Rope::from(raw.as_str());
        assert_eq!(rope.len(), raw.len());
        assert_eq!(rope.to_string(), raw);
        assert_eq!(rope.max_point().row, 80);

        let mid_pt = Point::new(40, 8);
        let mid_off = rope.point_to_offset(mid_pt);
        assert_eq!(rope.offset_to_point(mid_off), mid_pt);

        let u16 = rope.offset_to_offset_utf16(mid_off);
        assert_eq!(rope.offset_utf16_to_offset(u16), mid_off);

        let rocket_start = raw.find('🚀').unwrap();
        assert_eq!(rope.clip_offset(rocket_start + 1, Bias::Left), rocket_start);
        assert_eq!(rope.clip_offset(rocket_start + 1, Bias::Right), rocket_start + '🚀'.len_utf8());

        rope.replace(mid_off..mid_off, "INSERTED ");
        assert!(rope.to_string().contains("INSERTED "));
    }

    #[test]
    fn streaming_and_line_diff_preserve_exact_line_counts() {
        let base = "a\nb\nc\nd\n";
        let mut sd = StreamingDiff::new(base.to_string());
        let mut ops = sd.push_new("a\nB_mod\n");
        ops.extend(sd.push_new("c\nextra\nd\n"));
        ops.extend(sd.finish());

        let rope = Rope::from(base);
        let mut ld = LineDiff::default();
        ld.push_char_operations(&ops, &rope);
        ld.finish(&rope);
        let line_ops = ld.line_operations();
        assert!(!line_ops.is_empty());
        let del_total: u32 = line_ops
            .iter()
            .filter_map(|o| match o {
                LineOperation::Delete { lines } | LineOperation::Keep { lines } => Some(*lines),
                _ => None,
            })
            .sum();
        let ins_total: u32 = line_ops
            .iter()
            .filter_map(|o| match o {
                LineOperation::Insert { lines } | LineOperation::Keep { lines } => Some(*lines),
                _ => None,
            })
            .sum();
        assert_eq!(del_total, 4);
        assert_eq!(ins_total, 5);
    }
}
