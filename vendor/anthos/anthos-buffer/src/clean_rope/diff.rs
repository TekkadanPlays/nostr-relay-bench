//! Clean-room `MIT OR Apache-2.0` character and line diff engine replacing GPL `streaming_diff`.

use crate::buffer_diff::diff_line_slices;

use super::rope::Rope;

/// Character-level diff operation relative to the base document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CharOperation {
    Keep { bytes: usize },
    Delete { bytes: usize },
    Insert { text: String },
}

/// Line-level diff operation aligning `old_rope` lines with the proposed document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineOperation {
    Keep { lines: u32 },
    Delete { lines: u32 },
    Insert { lines: u32 },
}

/// Incremental character differ emitting [`CharOperation`] chunks as text streams in.
pub struct StreamingDiff {
    old: String,
    old_cursor: usize,
    pending_new: String,
}

impl StreamingDiff {
    pub fn new(old: String) -> Self {
        Self {
            old,
            old_cursor: 0,
            pending_new: String::new(),
        }
    }

    /// Feeds the next chunk of the replacement text.
    pub fn push_new(&mut self, chunk: &str) -> Vec<CharOperation> {
        if chunk.is_empty() {
            return Vec::new();
        }
        self.pending_new.push_str(chunk);

        // Emit leading identical prefix immediately while streaming so incremental previews show progress.
        let remaining_old = &self.old[self.old_cursor..];
        let common_prefix = remaining_old
            .char_indices()
            .zip(self.pending_new.char_indices())
            .take_while(|((_, a), (_, b))| a == b)
            .last()
            .map(|((idx, ch), _)| idx + ch.len_utf8())
            .unwrap_or(0);

        if common_prefix > 0 {
            self.old_cursor += common_prefix;
            self.pending_new.drain(..common_prefix);
            vec![CharOperation::Keep {
                bytes: common_prefix,
            }]
        } else {
            Vec::new()
        }
    }

    /// Completes the stream and emits minimal remaining line-anchored operations.
    pub fn finish(mut self) -> Vec<CharOperation> {
        let mut ops = Vec::new();
        let rem_old = &self.old[self.old_cursor..];
        let rem_new = self.pending_new.as_str();

        if rem_old.is_empty() && rem_new.is_empty() {
            return ops;
        }
        if rem_old.is_empty() {
            ops.push(CharOperation::Insert {
                text: std::mem::take(&mut self.pending_new),
            });
            return ops;
        }
        if rem_new.is_empty() {
            ops.push(CharOperation::Delete {
                bytes: rem_old.len(),
            });
            return ops;
        }

        // Line-aligned diff over remaining tails preserves unchanged lines cleanly for `LineDiff`.
        let old_lines = split_preserving_newlines(rem_old);
        let new_lines = split_preserving_newlines(rem_new);
        let old_refs: Vec<&str> = old_lines.iter().copied().collect();
        let new_refs: Vec<&str> = new_lines.iter().copied().collect();
        let changed_hunks = diff_line_slices(&old_refs, &new_refs);

        let mut o_idx = 0usize;
        let mut n_idx = 0usize;

        for (old_span, new_span) in changed_hunks {
            if o_idx < old_span.start {
                let keep_bytes: usize = old_lines[o_idx..old_span.start].iter().map(|s| s.len()).sum();
                if keep_bytes > 0 {
                    ops.push(CharOperation::Keep { bytes: keep_bytes });
                }
            }
            if !old_span.is_empty() {
                let del_bytes: usize = old_lines[old_span.clone()].iter().map(|s| s.len()).sum();
                if del_bytes > 0 {
                    ops.push(CharOperation::Delete { bytes: del_bytes });
                }
            }
            if !new_span.is_empty() {
                let mut ins = String::new();
                for s in &new_lines[new_span.clone()] {
                    ins.push_str(s);
                }
                if !ins.is_empty() {
                    ops.push(CharOperation::Insert { text: ins });
                }
            }
            o_idx = old_span.end;
            n_idx = new_span.end;
        }

        if o_idx < old_lines.len() {
            let keep_bytes: usize = old_lines[o_idx..].iter().map(|s| s.len()).sum();
            if keep_bytes > 0 {
                ops.push(CharOperation::Keep { bytes: keep_bytes });
            }
        }
        if n_idx < new_lines.len() && o_idx >= old_lines.len() && new_lines.len() - n_idx > old_lines.len() - o_idx {
            let mut ins = String::new();
            for s in &new_lines[n_idx..] {
                ins.push_str(s);
            }
            if !ins.is_empty() {
                ops.push(CharOperation::Insert { text: ins });
            }
        }

        ops
    }
}

fn split_preserving_newlines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut start = 0usize;
    for (idx, ch) in text.char_indices() {
        if ch == '\n' {
            lines.push(&text[start..=idx]);
            start = idx + 1;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// Converts a sequence of [`CharOperation`]s back into coalesced [`LineOperation`] hunks.
#[derive(Default)]
pub struct LineDiff {
    ops: Vec<LineOperation>,
    pending_keep: u32,
    pending_del: u32,
    pending_ins: u32,
    old_offset: usize,
    old_partial_dirty: bool,
    new_partial_dirty: bool,
}

impl LineDiff {
    pub fn push_char_operations(&mut self, char_ops: &[CharOperation], old_rope: &Rope) {
        let old_text = old_rope.to_string();
        for op in char_ops {
            match op {
                CharOperation::Keep { bytes } => {
                    let end = (self.old_offset + *bytes).min(old_text.len());
                    let slice = &old_text[self.old_offset..end];
                    self.old_offset = end;
                    for seg in slice.split_inclusive('\n') {
                        if seg.ends_with('\n') {
                            if self.old_partial_dirty || self.new_partial_dirty {
                                self.pending_del += 1;
                                self.pending_ins += 1;
                                self.old_partial_dirty = false;
                                self.new_partial_dirty = false;
                            } else {
                                self.flush_edits();
                                self.pending_keep += 1;
                            }
                        } else if self.old_partial_dirty || self.new_partial_dirty {
                            // Remain in modified partial line until `\n` completes.
                        }
                    }
                }
                CharOperation::Delete { bytes } => {
                    self.flush_keeps();
                    let end = (self.old_offset + *bytes).min(old_text.len());
                    let slice = &old_text[self.old_offset..end];
                    self.old_offset = end;
                    for seg in slice.split_inclusive('\n') {
                        if seg.ends_with('\n') {
                            self.pending_del += 1;
                            self.old_partial_dirty = false;
                        } else if !seg.is_empty() {
                            self.old_partial_dirty = true;
                        }
                    }
                }
                CharOperation::Insert { text } => {
                    self.flush_keeps();
                    for seg in text.split_inclusive('\n') {
                        if seg.ends_with('\n') {
                            self.pending_ins += 1;
                            self.new_partial_dirty = false;
                        } else if !seg.is_empty() {
                            self.new_partial_dirty = true;
                        }
                    }
                }
            }
        }
    }

    pub fn finish(&mut self, old_rope: &Rope) {
        if self.old_partial_dirty || (self.pending_ins > 0 && self.old_offset == old_rope.len() && self.old_partial_dirty) {
            self.pending_del += 1;
            self.old_partial_dirty = false;
        }
        if self.new_partial_dirty {
            self.pending_ins += 1;
            self.new_partial_dirty = false;
        }
        self.flush_keeps();
        self.flush_edits();
    }

    pub fn line_operations(&self) -> &[LineOperation] {
        &self.ops
    }

    fn flush_keeps(&mut self) {
        if self.pending_keep > 0 {
            match self.ops.last_mut() {
                Some(LineOperation::Keep { lines }) => *lines += self.pending_keep,
                _ => self.ops.push(LineOperation::Keep {
                    lines: self.pending_keep,
                }),
            }
            self.pending_keep = 0;
        }
    }

    fn flush_edits(&mut self) {
        if self.pending_del > 0 {
            self.ops.push(LineOperation::Delete {
                lines: self.pending_del,
            });
            self.pending_del = 0;
        }
        if self.pending_ins > 0 {
            self.ops.push(LineOperation::Insert {
                lines: self.pending_ins,
            });
            self.pending_ins = 0;
        }
    }
}
