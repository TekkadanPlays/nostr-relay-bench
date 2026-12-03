//! `SumTree`-backed UTF-8 [`Rope`] with `O(1)` immutable snapshots and `O(log N)`
//! multi-dimensional (`usize` bytes, `OffsetUtf16`, `Point`, `PointUtf16`) seeks.

use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, AddAssign, Range, Sub, SubAssign};
use std::sync::Arc;

use sum_tree::{Bias, ContextLessSummary, Item, SeekTarget, SumTree};

const CHUNK_SOFT_MAX: usize = 512;
const CHUNK_SPLIT_AT: usize = 384;

/// 0-based UTF-8 `(row, column_bytes)` coordinate inside a [`Rope`] or [`BufferSnapshot`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Point {
    pub row: u32,
    pub column: u32,
}

impl Point {
    pub const fn new(row: u32, column: u32) -> Self {
        Self { row, column }
    }

    pub const fn zero() -> Self {
        Self { row: 0, column: 0 }
    }
}

/// 0-based UTF-16 `(row, column_utf16_units)` coordinate inside a [`Rope`] or [`BufferSnapshot`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PointUtf16 {
    pub row: u32,
    pub column: u32,
}

impl PointUtf16 {
    pub const fn new(row: u32, column: u32) -> Self {
        Self { row, column }
    }

    pub const fn zero() -> Self {
        Self { row: 0, column: 0 }
    }
}

/// Global UTF-16 code-unit offset from byte `0` of a buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OffsetUtf16(pub usize);

impl Add for OffsetUtf16 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

impl AddAssign for OffsetUtf16 {
    fn add_assign(&mut self, rhs: Self) {
        self.0 += rhs.0;
    }
}

impl Sub for OffsetUtf16 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0)
    }
}

impl SubAssign for OffsetUtf16 {
    fn sub_assign(&mut self, rhs: Self) {
        self.0 -= rhs.0;
    }
}

/// Summary metrics stored in every node of [`Rope`]'s `SumTree`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextSummary {
    pub len: usize,
    pub len_utf16: OffsetUtf16,
    pub lines: Point,
    pub lines_utf16: PointUtf16,
    pub first_line_chars: u32,
    pub last_line_chars: u32,
    pub first_line_utf16: u32,
    pub longest_row: u32,
    pub longest_row_chars: u32,
}

impl TextSummary {
    pub fn from_str(s: &str) -> Self {
        if s.is_empty() {
            return Self::default();
        }
        let mut len_utf16 = 0usize;
        let mut row = 0u32;
        let mut line_bytes = 0u32;
        let mut line_chars = 0u32;
        let mut line_u16 = 0u32;

        let mut first_line_chars = None;
        let mut first_line_utf16 = None;
        let mut longest_row = 0u32;
        let mut longest_row_chars = 0u32;

        for ch in s.chars() {
            let u16_len = ch.len_utf16();
            len_utf16 += u16_len;
            if ch == '\n' {
                if first_line_chars.is_none() {
                    first_line_chars = Some(line_chars);
                    first_line_utf16 = Some(line_u16);
                }
                if line_chars > longest_row_chars {
                    longest_row_chars = line_chars;
                    longest_row = row;
                }
                row += 1;
                line_bytes = 0;
                line_chars = 0;
                line_u16 = 0;
            } else {
                line_bytes += ch.len_utf8() as u32;
                line_chars += 1;
                line_u16 += u16_len as u32;
            }
        }

        if line_chars > longest_row_chars {
            longest_row_chars = line_chars;
            longest_row = row;
        }

        Self {
            len: s.len(),
            len_utf16: OffsetUtf16(len_utf16),
            lines: Point::new(row, line_bytes),
            lines_utf16: PointUtf16::new(row, line_u16),
            first_line_chars: first_line_chars.unwrap_or(line_chars),
            last_line_chars: line_chars,
            first_line_utf16: first_line_utf16.unwrap_or(line_u16),
            longest_row,
            longest_row_chars,
        }
    }
}

impl ContextLessSummary for TextSummary {
    fn zero() -> Self {
        Self::default()
    }

    fn add_summary(&mut self, other: &Self) {
        if other.len == 0 {
            return;
        }
        if self.len == 0 {
            *self = *other;
            return;
        }
        let boundary_row = self.lines.row;
        let boundary_chars = self.last_line_chars + other.first_line_chars;
        if boundary_chars > self.longest_row_chars {
            self.longest_row = boundary_row;
            self.longest_row_chars = boundary_chars;
        }
        if other.longest_row > 0 && other.longest_row_chars > self.longest_row_chars {
            self.longest_row = boundary_row + other.longest_row;
            self.longest_row_chars = other.longest_row_chars;
        }

        if self.lines.row == 0 {
            self.first_line_chars += other.first_line_chars;
            self.first_line_utf16 += other.first_line_utf16;
        }
        if other.lines.row == 0 {
            self.last_line_chars += other.last_line_chars;
            self.lines.column += other.lines.column;
            self.lines_utf16.column += other.lines_utf16.column;
        } else {
            self.last_line_chars = other.last_line_chars;
            self.lines.row += other.lines.row;
            self.lines.column = other.lines.column;
            self.lines_utf16.row += other.lines_utf16.row;
            self.lines_utf16.column = other.lines_utf16.column;
        }

        self.len += other.len;
        self.len_utf16 += other.len_utf16;
    }
}

#[derive(Clone, Debug)]
struct TextChunk {
    text: Arc<str>,
    summary: TextSummary,
}

impl TextChunk {
    fn new(text: impl AsRef<str>) -> Self {
        let arc: Arc<str> = Arc::from(text.as_ref());
        let summary = TextSummary::from_str(&arc);
        Self { text: arc, summary }
    }
}

impl Item for TextChunk {
    type Summary = TextSummary;

    fn summary(&self, (): ()) -> Self::Summary {
        self.summary
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ByteTarget(usize);

impl<'a> SeekTarget<'a, TextSummary, TextSummary> for ByteTarget {
    fn cmp(&self, cursor_location: &TextSummary, (): ()) -> Ordering {
        self.0.cmp(&cursor_location.len)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct U16Target(usize);

impl<'a> SeekTarget<'a, TextSummary, TextSummary> for U16Target {
    fn cmp(&self, cursor_location: &TextSummary, (): ()) -> Ordering {
        self.0.cmp(&cursor_location.len_utf16.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RowStartTarget(u32);

impl<'a> SeekTarget<'a, TextSummary, TextSummary> for RowStartTarget {
    fn cmp(&self, cursor_location: &TextSummary, (): ()) -> Ordering {
        Ord::cmp(&Point::new(self.0, 0), &cursor_location.lines)
    }
}

fn push_chunked(chunks: &mut Vec<TextChunk>, text: &str) {
    let mut rest = text;
    while rest.len() > CHUNK_SOFT_MAX {
        let mut split = CHUNK_SPLIT_AT;
        while split > 0 && !rest.is_char_boundary(split) {
            split -= 1;
        }
        if split == 0 {
            split = rest.chars().next().map_or(rest.len(), char::len_utf8);
        }
        chunks.push(TextChunk::new(&rest[..split]));
        rest = &rest[split..];
    }
    if !rest.is_empty() {
        chunks.push(TextChunk::new(rest));
    }
}

/// Persistent `SumTree`-backed UTF-8 text rope with `O(1)` structural clones.
#[derive(Clone)]
pub struct Rope {
    chunks: SumTree<TextChunk>,
}

impl Default for Rope {
    fn default() -> Self {
        Self {
            chunks: SumTree::new(()),
        }
    }
}

impl fmt::Debug for Rope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Rope")
            .field("len", &self.len())
            .field("rows", &(self.max_point().row + 1))
            .finish()
    }
}

impl fmt::Display for Rope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for chunk in self.chunks.iter() {
            f.write_str(&chunk.text)?;
        }
        Ok(())
    }
}

impl From<&str> for Rope {
    fn from(text: &str) -> Self {
        let mut chunks = Vec::new();
        push_chunked(&mut chunks, text);
        Self {
            chunks: SumTree::from_iter(chunks, ()),
        }
    }
}

impl From<String> for Rope {
    fn from(text: String) -> Self {
        Self::from(text.as_str())
    }
}

impl Rope {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn summary(&self) -> &TextSummary {
        self.chunks.summary()
    }

    pub fn len(&self) -> usize {
        self.chunks.summary().len
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn max_point(&self) -> Point {
        self.chunks.summary().lines
    }

    pub fn max_point_utf16(&self) -> PointUtf16 {
        self.chunks.summary().lines_utf16
    }

    pub fn push(&mut self, text: &str) {
        let end = self.len();
        self.replace(end..end, text);
    }

    /// Replaces UTF-8 byte `range` with `replacement`, preserving chunk granularity.
    pub fn replace(&mut self, range: Range<usize>, replacement: &str) {
        let total = self.len();
        let start = self.clip_offset(range.start.min(total), Bias::Left);
        let end = self.clip_offset(range.end.min(total).max(start), Bias::Right);

        let next = {
            let mut cursor = self.chunks.cursor::<TextSummary>(());
            let mut prefix = cursor.slice(&ByteTarget(start), Bias::Right);
            let mut mid_tail = String::new();
            if let Some(chunk) = cursor.item() {
                let rel_start = start.saturating_sub(cursor.start().len);
                if rel_start > 0 {
                    let left = &chunk.text[..rel_start];
                    if end <= cursor.start().len + chunk.text.len() {
                        let rel_end = end - cursor.start().len;
                        mid_tail.push_str(&chunk.text[rel_end..]);
                    }
                    prefix.push(TextChunk::new(left), ());
                } else if end < cursor.start().len + chunk.text.len() {
                    let rel_end = end - cursor.start().len;
                    mid_tail.push_str(&chunk.text[rel_end..]);
                }
                if end >= cursor.start().len + chunk.text.len() {
                    cursor.seek_forward(&ByteTarget(end), Bias::Right);
                    if let Some(end_chunk) = cursor.item() {
                        let rel_end = end.saturating_sub(cursor.start().len);
                        mid_tail.push_str(&end_chunk.text[rel_end..]);
                        cursor.next();
                    }
                } else {
                    cursor.next();
                }
            }

            let suffix = cursor.suffix();

            let mut replacement_chunks = Vec::new();
            if !replacement.is_empty()
                && !mid_tail.is_empty()
                && replacement.len() + mid_tail.len() <= CHUNK_SOFT_MAX
            {
                let mut merged = String::with_capacity(replacement.len() + mid_tail.len());
                merged.push_str(replacement);
                merged.push_str(&mid_tail);
                push_chunked(&mut replacement_chunks, &merged);
            } else {
                if !replacement.is_empty() {
                    push_chunked(&mut replacement_chunks, replacement);
                }
                if !mid_tail.is_empty() {
                    push_chunked(&mut replacement_chunks, &mid_tail);
                }
            }

            let mut combined = prefix;
            combined.extend(replacement_chunks, ());
            combined.append(suffix, ());
            combined
        };
        self.chunks = next;
    }

    pub fn slice(&self, range: Range<usize>) -> Self {
        let mut out = String::with_capacity(range.end.saturating_sub(range.start));
        for chunk in self.chunks_in_range(range) {
            out.push_str(chunk);
        }
        Self::from(out.as_str())
    }

    pub fn clip_offset(&self, offset: usize, bias: Bias) -> usize {
        if offset >= self.len() {
            return self.len();
        }
        let mut cursor = self.chunks.cursor::<TextSummary>(());
        cursor.seek(&ByteTarget(offset), Bias::Right);
        let Some(chunk) = cursor.item() else {
            return self.len();
        };
        let chunk_start = cursor.start().len;
        let rel = offset.saturating_sub(chunk_start).min(chunk.text.len());
        if chunk.text.is_char_boundary(rel) {
            return chunk_start + rel;
        }
        match bias {
            Bias::Left => {
                let mut r = rel;
                while r > 0 && !chunk.text.is_char_boundary(r) {
                    r -= 1;
                }
                chunk_start + r
            }
            Bias::Right => {
                let mut r = rel;
                while r < chunk.text.len() && !chunk.text.is_char_boundary(r) {
                    r += 1;
                }
                chunk_start + r
            }
        }
    }

    pub fn clip_point(&self, point: Point, bias: Bias) -> Point {
        let max_row = self.max_point().row;
        let row = point.row.min(max_row);
        let line_start = self.point_to_offset(Point::new(row, 0));
        let max_col = self.line_len(row);
        let col = point.column.min(max_col);
        let clipped = self.clip_offset(line_start + col as usize, bias);
        Point::new(row, (clipped - line_start) as u32)
    }

    pub fn offset_to_point(&self, offset: usize) -> Point {
        let target = self.clip_offset(offset.min(self.len()), Bias::Left);
        if target == 0 {
            return Point::zero();
        }
        let mut cursor = self.chunks.cursor::<TextSummary>(());
        cursor.seek(&ByteTarget(target), Bias::Right);
        let mut pt = cursor.start().lines;
        if let Some(chunk) = cursor.item() {
            let rel = target.saturating_sub(cursor.start().len).min(chunk.text.len());
            for (idx, seg) in chunk.text[..rel].split('\n').enumerate() {
                if idx == 0 {
                    pt.column += seg.len() as u32;
                } else {
                    pt.row += 1;
                    pt.column = seg.len() as u32;
                }
            }
        }
        pt
    }

    pub fn point_to_offset(&self, point: Point) -> usize {
        if point == Point::zero() {
            return 0;
        }
        let max_pt = self.max_point();
        let clamped_row = point.row.min(max_pt.row);
        let mut cursor = self.chunks.cursor::<TextSummary>(());
        cursor.seek(&RowStartTarget(clamped_row), Bias::Left);
        let mut cur_pt = cursor.start().lines;
        let mut byte_off = cursor.start().len;

        while let Some(chunk) = cursor.item() {
            if cur_pt.row > clamped_row {
                break;
            }
            for (idx, line) in chunk.text.split('\n').enumerate() {
                if idx > 0 {
                    cur_pt.row += 1;
                    cur_pt.column = 0;
                    byte_off += 1;
                }
                if cur_pt.row == clamped_row {
                    let target_col = if clamped_row == point.row {
                        point.column
                    } else {
                        u32::MAX
                    };
                    if target_col <= cur_pt.column + line.len() as u32 {
                        let rel = target_col.saturating_sub(cur_pt.column) as usize;
                        return self.clip_offset(byte_off + rel, Bias::Left);
                    }
                    byte_off += line.len();
                    cur_pt.column += line.len() as u32;
                } else if cur_pt.row < clamped_row {
                    byte_off += line.len();
                    cur_pt.column += line.len() as u32;
                } else {
                    break;
                }
            }
            cursor.next();
        }
        byte_off.min(self.len())
    }

    pub fn line_len(&self, row: u32) -> u32 {
        let max_row = self.max_point().row;
        if row > max_row {
            return 0;
        }
        let start = self.point_to_offset(Point::new(row, 0));
        let end = if row < max_row {
            self.point_to_offset(Point::new(row + 1, 0)).saturating_sub(1)
        } else {
            self.len()
        };
        end.saturating_sub(start) as u32
    }

    pub fn offset_to_offset_utf16(&self, offset: usize) -> OffsetUtf16 {
        let target = self.clip_offset(offset.min(self.len()), Bias::Left);
        if target == 0 {
            return OffsetUtf16(0);
        }
        let mut cursor = self.chunks.cursor::<TextSummary>(());
        cursor.seek(&ByteTarget(target), Bias::Right);
        let mut u16_off = cursor.start().len_utf16.0;
        if let Some(chunk) = cursor.item() {
            let rel = target.saturating_sub(cursor.start().len).min(chunk.text.len());
            u16_off += chunk.text[..rel].encode_utf16().count();
        }
        OffsetUtf16(u16_off)
    }

    pub fn offset_utf16_to_offset(&self, target: OffsetUtf16) -> usize {
        if target.0 == 0 {
            return 0;
        }
        let max_u16 = self.chunks.summary().len_utf16.0;
        let goal = target.0.min(max_u16);
        let mut cursor = self.chunks.cursor::<TextSummary>(());
        cursor.seek(&U16Target(goal), Bias::Right);
        let u16_start = cursor.start().len_utf16.0;
        let byte_start = cursor.start().len;
        let Some(chunk) = cursor.item() else {
            return self.len();
        };
        let mut acc_u16 = u16_start;
        for (rel_b, ch) in chunk.text.char_indices() {
            if acc_u16 >= goal {
                return byte_start + rel_b;
            }
            let ch_u16 = ch.len_utf16();
            if acc_u16 + ch_u16 > goal {
                return byte_start + rel_b;
            }
            acc_u16 += ch_u16;
        }
        (byte_start + chunk.text.len()).min(self.len())
    }

    pub fn point_utf16_to_offset_utf16(&self, point: PointUtf16) -> OffsetUtf16 {
        let max_pt = self.max_point_utf16();
        let row = point.row.min(max_pt.row);
        let row_start_byte = self.point_to_offset(Point::new(row, 0));
        let row_start_u16 = self.offset_to_offset_utf16(row_start_byte).0;
        let row_end_byte = if row < max_pt.row {
            self.point_to_offset(Point::new(row + 1, 0)).saturating_sub(1)
        } else {
            self.len()
        };
        let row_len_u16 = self.offset_to_offset_utf16(row_end_byte).0.saturating_sub(row_start_u16);
        OffsetUtf16(row_start_u16 + (point.column as usize).min(row_len_u16))
    }

    pub fn chunks_in_range(&self, range: Range<usize>) -> Chunks<'_> {
        let total = self.len();
        let start = self.clip_offset(range.start.min(total), Bias::Left);
        let end = self.clip_offset(range.end.min(total).max(start), Bias::Right);
        let mut cursor = self.chunks.cursor::<TextSummary>(());
        if start < end {
            cursor.seek(&ByteTarget(start), Bias::Right);
        } else {
            cursor.seek(&ByteTarget(total), Bias::Right);
        }
        Chunks { cursor, start, end }
    }

    pub fn bytes_in_range(&self, range: Range<usize>) -> BytesInRange<'_> {
        BytesInRange {
            inner: self.chunks_in_range(range),
        }
    }
}

pub struct Chunks<'a> {
    cursor: sum_tree::Cursor<'a, 'static, TextChunk, TextSummary>,
    start: usize,
    end: usize,
}

impl<'a> Iterator for Chunks<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        while self.start < self.end {
            let chunk = self.cursor.item()?;
            let c_start = self.cursor.start().len;
            let c_end = c_start + chunk.text.len();
            if c_end <= self.start {
                self.cursor.next();
                continue;
            }
            if c_start >= self.end {
                self.start = self.end;
                return None;
            }
            let rel_s = self.start.saturating_sub(c_start);
            let rel_e = (self.end - c_start).min(chunk.text.len());
            self.start = c_start + rel_e;
            self.cursor.next();
            if rel_s < rel_e {
                return Some(&chunk.text[rel_s..rel_e]);
            }
        }
        None
    }
}

pub struct BytesInRange<'a> {
    inner: Chunks<'a>,
}

impl<'a> Iterator for BytesInRange<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(str::as_bytes)
    }
}
