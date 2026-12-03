//! Clean-room transactional [`Buffer`], [`BufferSnapshot`], [`Anchor`], [`LineEnding`],
//! [`BufferVersion`], and [`Patch`] built over [`Rope`].

use std::num::NonZeroU64;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

use sum_tree::Bias;

use super::rope::{OffsetUtf16, Point, PointUtf16, Rope};

static NEXT_STATE_ID: AtomicU64 = AtomicU64::new(2);

fn alloc_state_id() -> u64 {
    NEXT_STATE_ID.fetch_add(1, Ordering::Relaxed)
}

/// Actor identifier distinguishing local human edits from agent or remote peers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReplicaId(pub u16);

impl ReplicaId {
    pub const LOCAL: Self = Self(0);
    pub const AGENT: Self = Self(1);

    pub const fn new(id: u16) -> Self {
        Self(id)
    }
}

/// Unique non-zero identifier for an open text buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BufferId(NonZeroU64);

impl BufferId {
    pub fn new(raw: u64) -> Option<Self> {
        NonZeroU64::new(raw).map(Self)
    }
}

impl From<BufferId> for u64 {
    fn from(id: BufferId) -> Self {
        id.0.get()
    }
}

/// Identifier of an atomic undoable buffer transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TransactionId(pub u64);

/// Line ending style preserved across disk round-trips while keeping internal [`Rope`] `\n`-normalized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineEnding {
    #[default]
    Unix,
    Windows,
}

impl LineEnding {
    pub fn detect(raw: &str) -> Self {
        if raw.contains("\r\n") {
            Self::Windows
        } else {
            Self::Unix
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Unix => "\n",
            Self::Windows => "\r\n",
        }
    }

    pub fn normalize(text: &mut String) {
        if text.contains('\r') {
            *text = text.replace("\r\n", "\n").replace('\r', "\n");
        }
    }
}

/// Monotonic buffer revision paired with undo-restorable logical state tag (`state_id`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BufferVersion {
    pub buffer_id: u64,
    pub rev: u64,
    pub state_id: u64,
}

impl BufferVersion {
    pub fn changed_since(&self, other: &Self) -> bool {
        self.buffer_id != other.buffer_id || self.rev != other.rev
    }
}

/// Byte/coordinate replacement span transitioning from `old` to `new`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit<D> {
    pub old: Range<D>,
    pub new: Range<D>,
}

/// Ordered collection of edits returned by transactions or snapshot diffs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Patch<D> {
    edits: Vec<Edit<D>>,
}

impl<D> Patch<D> {
    pub fn new(edits: Vec<Edit<D>>) -> Self {
        Self { edits }
    }

    pub fn edits(&self) -> &[Edit<D>] {
        &self.edits
    }

    pub fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }
}

/// Generic directional selection descriptor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection<T> {
    pub id: usize,
    pub start: T,
    pub end: T,
    pub reversed: bool,
}

#[derive(Clone, Debug)]
struct CommittedRev {
    rev: u64,
    /// Ordered non-overlapping edits measured against the buffer *before* this revision,
    /// where `old` is byte range in `rev - 1` and `new` is byte range in `rev`.
    edits: Vec<Edit<usize>>,
}

/// Revision-stamped bias-aware position pinning content locations across concurrent edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Anchor {
    buffer_id: Option<u64>,
    rev: u64,
    offset_at_rev: usize,
    pub bias: Bias,
    kind: AnchorKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum AnchorKind {
    Normal,
    Min,
    Max,
}

impl Anchor {
    pub const MIN: Self = Self {
        buffer_id: None,
        rev: 0,
        offset_at_rev: 0,
        bias: Bias::Left,
        kind: AnchorKind::Min,
    };

    pub const MAX: Self = Self {
        buffer_id: None,
        rev: u64::MAX,
        offset_at_rev: usize::MAX,
        bias: Bias::Right,
        kind: AnchorKind::Max,
    };

    pub fn to_offset(&self, snapshot: &BufferSnapshot) -> usize {
        match self.kind {
            AnchorKind::Min => 0,
            AnchorKind::Max => snapshot.len(),
            AnchorKind::Normal => {
                if let Some(bid) = self.buffer_id
                    && bid != snapshot.version.buffer_id
                {
                    return self.offset_at_rev.min(snapshot.len());
                }
                let mut pos = self.offset_at_rev;
                if self.rev < snapshot.version.rev {
                    for committed in snapshot.history.iter() {
                        if committed.rev <= self.rev {
                            continue;
                        }
                        if committed.rev > snapshot.version.rev {
                            break;
                        }
                        pos = transform_offset_across_edits(pos, self.bias, &committed.edits);
                    }
                }
                snapshot.rope.clip_offset(pos.min(snapshot.len()), self.bias)
            }
        }
    }

    pub fn to_point(&self, snapshot: &BufferSnapshot) -> Point {
        snapshot.offset_to_point(self.to_offset(snapshot))
    }
}

fn transform_offset_across_edits(mut pos: usize, bias: Bias, edits: &[Edit<usize>]) -> usize {
    for edit in edits {
        let old_len = edit.old.end - edit.old.start;
        let new_len = edit.new.end - edit.new.start;
        let delta = new_len as isize - old_len as isize;
        // Shift against `edit.old` adjusted to the post-previous-edit coordinate frame
        let adj_shift = edit.new.start as isize - edit.old.start as isize;
        let cur_start = (edit.old.start as isize + adj_shift) as usize;
        let cur_end = cur_start + old_len;

        if pos < cur_start {
            break;
        } else if pos == cur_start {
            match bias {
                Bias::Left => break,
                Bias::Right => {
                    if old_len == 0 {
                        pos = pos + new_len;
                    } else {
                        pos = edit.new.end;
                    }
                    break;
                }
            }
        } else if pos < cur_end {
            pos = match bias {
                Bias::Left => edit.new.start,
                Bias::Right => edit.new.end,
            };
            break;
        } else if pos == cur_end {
            pos = match bias {
                Bias::Left => (pos as isize + delta) as usize,
                Bias::Right => edit.new.end,
            };
        } else {
            pos = (pos as isize + delta) as usize;
        }
    }
    pos
}

/// Trait converting buffer coordinate types (`usize`, `Point`, `Anchor`) into byte offsets.
pub trait ToOffset {
    fn to_offset(&self, snapshot: &BufferSnapshot) -> usize;
}

impl ToOffset for usize {
    fn to_offset(&self, snapshot: &BufferSnapshot) -> usize {
        snapshot.clip_offset((*self).min(snapshot.len()), Bias::Left)
    }
}

impl ToOffset for Point {
    fn to_offset(&self, snapshot: &BufferSnapshot) -> usize {
        snapshot.point_to_offset(*self)
    }
}

impl ToOffset for Anchor {
    fn to_offset(&self, snapshot: &BufferSnapshot) -> usize {
        Anchor::to_offset(self, snapshot)
    }
}

impl<T: ToOffset> ToOffset for &T {
    fn to_offset(&self, snapshot: &BufferSnapshot) -> usize {
        (*self).to_offset(snapshot)
    }
}

/// Trait converting buffer coordinate types into 0-based UTF-8 [`Point`].
pub trait ToPoint {
    fn to_point(&self, snapshot: &BufferSnapshot) -> Point;
}

impl ToPoint for Point {
    fn to_point(&self, snapshot: &BufferSnapshot) -> Point {
        snapshot.clip_point(*self, Bias::Left)
    }
}

impl ToPoint for usize {
    fn to_point(&self, snapshot: &BufferSnapshot) -> Point {
        snapshot.offset_to_point(*self)
    }
}

impl ToPoint for Anchor {
    fn to_point(&self, snapshot: &BufferSnapshot) -> Point {
        Anchor::to_point(self, snapshot)
    }
}

impl<T: ToPoint> ToPoint for &T {
    fn to_point(&self, snapshot: &BufferSnapshot) -> Point {
        (*self).to_point(snapshot)
    }
}

pub trait OffsetRangeExt {
    fn to_offset(&self, snapshot: &BufferSnapshot) -> Range<usize>;
}

impl<T: ToOffset> OffsetRangeExt for Range<T> {
    fn to_offset(&self, snapshot: &BufferSnapshot) -> Range<usize> {
        let start = self.start.to_offset(snapshot);
        let end = self.end.to_offset(snapshot).max(start);
        start..end
    }
}

/// Immutable `O(1)` snapshot of a [`Buffer`].
#[derive(Clone)]
pub struct BufferSnapshot {
    rope: Rope,
    remote_id: BufferId,
    replica_id: ReplicaId,
    line_ending: LineEnding,
    version: BufferVersion,
    history: Arc<Vec<CommittedRev>>,
}

impl BufferSnapshot {
    pub fn as_rope(&self) -> &Rope {
        &self.rope
    }

    pub fn len(&self) -> usize {
        self.rope.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rope.is_empty()
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    pub fn text_for_range<T: ToOffset>(&self, range: Range<T>) -> impl Iterator<Item = &str> {
        let byte_range = range.to_offset(self);
        self.rope.chunks_in_range(byte_range)
    }

    pub fn bytes_in_range<T: ToOffset>(&self, range: Range<T>) -> impl Iterator<Item = &[u8]> {
        let byte_range = range.to_offset(self);
        self.rope.bytes_in_range(byte_range)
    }

    pub fn row_count(&self) -> u32 {
        self.rope.max_point().row + 1
    }

    pub fn max_point(&self) -> Point {
        self.rope.max_point()
    }

    pub fn max_point_utf16(&self) -> PointUtf16 {
        self.rope.max_point_utf16()
    }

    pub fn line_len(&self, row: u32) -> u32 {
        self.rope.line_len(row)
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    pub fn remote_id(&self) -> BufferId {
        self.remote_id
    }

    pub fn replica_id(&self) -> ReplicaId {
        self.replica_id
    }

    pub fn version(&self) -> &BufferVersion {
        &self.version
    }

    /// Returns `true` when content state differs from `other_version`
    /// (clears cleanly when undoing back to a saved state).
    pub fn has_edits_since(&self, other: &BufferVersion) -> bool {
        self.version.buffer_id != other.buffer_id || self.version.state_id != other.state_id
    }

    /// Yields edits performed strictly after `other.rev` through `self.version.rev`.
    pub fn edits_since<D: EditCoord>(&self, other: &BufferVersion) -> impl Iterator<Item = Edit<D>> {
        let mut out = Vec::new();
        if other.rev < self.version.rev {
            for committed in self.history.iter() {
                if committed.rev <= other.rev || committed.rev > self.version.rev {
                    continue;
                }
                for e in &committed.edits {
                    out.push(Edit {
                        old: D::from_byte(e.old.start)..D::from_byte(e.old.end),
                        new: D::from_byte(e.new.start)..D::from_byte(e.new.end),
                    });
                }
            }
        }
        out.into_iter()
    }

    pub fn offset_to_point(&self, offset: usize) -> Point {
        self.rope.offset_to_point(offset)
    }

    pub fn point_to_offset(&self, point: Point) -> usize {
        self.rope.point_to_offset(point)
    }

    pub fn clip_offset(&self, offset: usize, bias: Bias) -> usize {
        self.rope.clip_offset(offset, bias)
    }

    pub fn clip_point(&self, point: Point, bias: Bias) -> Point {
        self.rope.clip_point(point, bias)
    }

    pub fn point_utf16_to_offset_utf16(&self, pt: PointUtf16) -> OffsetUtf16 {
        self.rope.point_utf16_to_offset_utf16(pt)
    }

    pub fn offset_utf16_to_offset(&self, off: OffsetUtf16) -> usize {
        self.rope.offset_utf16_to_offset(off)
    }

    pub fn offset_to_offset_utf16(&self, off: usize) -> OffsetUtf16 {
        self.rope.offset_to_offset_utf16(off)
    }

    pub fn anchor_before<T: ToOffset>(&self, pos: T) -> Anchor {
        Anchor {
            buffer_id: Some(self.version.buffer_id),
            rev: self.version.rev,
            offset_at_rev: pos.to_offset(self),
            bias: Bias::Left,
            kind: AnchorKind::Normal,
        }
    }

    pub fn anchor_after<T: ToOffset>(&self, pos: T) -> Anchor {
        Anchor {
            buffer_id: Some(self.version.buffer_id),
            rev: self.version.rev,
            offset_at_rev: pos.to_offset(self),
            bias: Bias::Right,
            kind: AnchorKind::Normal,
        }
    }
}

pub trait EditCoord {
    fn from_byte(b: usize) -> Self;
}

impl EditCoord for usize {
    fn from_byte(b: usize) -> Self {
        b
    }
}

#[derive(Clone, Debug)]
struct UndoEntry {
    tx_id: TransactionId,
    /// Inverse patches: replace `new` (post-edit) back with `old_text` (pre-edit).
    steps: Vec<(Range<usize>, String)>,
    pre_state_id: u64,
    post_state_id: u64,
    created_at: Instant,
    finalized: bool,
}

/// Mutable transactional text buffer supporting 300ms interactive coalescing and `O(1)` snapshots.
pub struct Buffer {
    snapshot: BufferSnapshot,
    history_vec: Vec<CommittedRev>,
    undo_stack: Vec<UndoEntry>,
    redo_stack: Vec<UndoEntry>,
    active_tx: Option<UndoEntry>,
    next_tx_id: u64,
}

impl Buffer {
    pub fn new(replica_id: ReplicaId, buffer_id: BufferId, base_text: impl Into<String>) -> Self {
        let mut text = base_text.into();
        let line_ending = LineEnding::detect(&text);
        LineEnding::normalize(&mut text);
        let rope = Rope::from(text.as_str());
        let state_id = alloc_state_id();
        let version = BufferVersion {
            buffer_id: u64::from(buffer_id),
            rev: 0,
            state_id,
        };
        let history = Arc::new(Vec::new());
        Self {
            snapshot: BufferSnapshot {
                rope,
                remote_id: buffer_id,
                replica_id,
                line_ending,
                version,
                history,
            },
            history_vec: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_tx: None,
            next_tx_id: 1,
        }
    }

    pub fn branch(&self) -> Self {
        Self {
            snapshot: self.snapshot.clone(),
            history_vec: self.history_vec.clone(),
            undo_stack: self.undo_stack.clone(),
            redo_stack: self.redo_stack.clone(),
            active_tx: self.active_tx.clone(),
            next_tx_id: self.next_tx_id,
        }
    }

    pub fn snapshot(&self) -> &BufferSnapshot {
        &self.snapshot
    }

    pub fn version(&self) -> BufferVersion {
        self.snapshot.version.clone()
    }

    pub fn len(&self) -> usize {
        self.snapshot.len()
    }

    pub fn row_count(&self) -> u32 {
        self.snapshot.row_count()
    }

    pub fn line_ending(&self) -> LineEnding {
        self.snapshot.line_ending
    }

    pub fn set_line_ending(&mut self, line_ending: LineEnding) {
        self.snapshot.line_ending = line_ending;
    }

    pub fn anchor_before<T: ToOffset>(&self, pos: T) -> Anchor {
        self.snapshot.anchor_before(pos)
    }

    pub fn anchor_after<T: ToOffset>(&self, pos: T) -> Anchor {
        self.snapshot.anchor_after(pos)
    }

    pub fn finalize_last_transaction(&mut self) {
        if let Some(last) = self.undo_stack.last_mut() {
            last.finalized = true;
        }
    }

    pub fn start_transaction(&mut self) -> Option<TransactionId> {
        let tx_id = TransactionId(self.next_tx_id);
        self.next_tx_id += 1;
        let state_id = self.snapshot.version.state_id;
        self.active_tx = Some(UndoEntry {
            tx_id,
            steps: Vec::new(),
            pre_state_id: state_id,
            post_state_id: state_id,
            created_at: Instant::now(),
            finalized: false,
        });
        Some(tx_id)
    }

    pub fn end_transaction(&mut self) -> Option<(TransactionId, BufferVersion)> {
        let mut entry = self.active_tx.take()?;
        if entry.steps.is_empty() {
            return None;
        }
        entry.post_state_id = self.snapshot.version.state_id;
        let tx_id = entry.tx_id;
        if let Some(prev) = self.undo_stack.last_mut()
            && !prev.finalized
            && entry.created_at.duration_since(prev.created_at) <= Duration::from_millis(300)
        {
            prev.steps.extend(entry.steps);
            prev.post_state_id = entry.post_state_id;
            prev.created_at = entry.created_at;
        } else {
            self.undo_stack.push(entry);
        }
        self.redo_stack.clear();
        Some((tx_id, self.snapshot.version.clone()))
    }

    pub fn edit<R, I, S, T>(&mut self, edits: R)
    where
        R: IntoIterator<IntoIter = I>,
        I: ExactSizeIterator<Item = (Range<S>, T)>,
        S: ToOffset,
        T: Into<Arc<str>>,
    {
        let mut resolved: Vec<(usize, usize, Arc<str>)> = edits
            .into_iter()
            .map(|(r, repl)| {
                let br = r.to_offset(&self.snapshot);
                (br.start, br.end, repl.into())
            })
            .collect();
        if resolved.is_empty() {
            return;
        }
        resolved.sort_by_key(|(s, e, _)| (*s, *e));

        let mut rope = self.snapshot.rope.clone();
        let mut committed_edits = Vec::with_capacity(resolved.len());
        let mut tx_steps = Vec::with_capacity(resolved.len());
        let mut cum_delta = 0isize;

        for (orig_start, orig_end, raw_repl) in resolved {
            let mut normalized = raw_repl.to_string();
            LineEnding::normalize(&mut normalized);
            let adj_start = ((orig_start as isize) + cum_delta).max(0) as usize;
            let adj_end = ((orig_end as isize) + cum_delta).max(adj_start as isize) as usize;
            let cur_len = rope.len();
            let s = adj_start.min(cur_len);
            let e = adj_end.min(cur_len).max(s);
            let old_text: String = rope.chunks_in_range(s..e).collect();
            let old_len = e - s;
            let new_len = normalized.len();
            rope.replace(s..e, &normalized);

            let new_start = s;
            let new_end = s + new_len;
            tx_steps.push((new_start..new_end, old_text));
            committed_edits.push(Edit {
                old: orig_start..orig_end,
                new: new_start..new_end,
            });
            cum_delta += new_len as isize - old_len as isize;
        }

        let next_rev = self.snapshot.version.rev + 1;
        let next_state = alloc_state_id();
        self.history_vec.push(CommittedRev {
            rev: next_rev,
            edits: committed_edits,
        });
        self.snapshot.rope = rope;
        self.snapshot.version.rev = next_rev;
        self.snapshot.version.state_id = next_state;
        self.snapshot.history = Arc::new(self.history_vec.clone());

        if let Some(active) = &mut self.active_tx {
            active.steps.extend(tx_steps);
            active.post_state_id = next_state;
        } else {
            let tx_id = TransactionId(self.next_tx_id);
            self.next_tx_id += 1;
            self.undo_stack.push(UndoEntry {
                tx_id,
                steps: tx_steps,
                pre_state_id: next_state.saturating_sub(1),
                post_state_id: next_state,
                created_at: Instant::now(),
                finalized: true,
            });
            self.redo_stack.clear();
        }
    }

    pub fn peek_undo_stack(&self) -> Option<TransactionId> {
        self.undo_stack.last().map(|e| e.tx_id)
    }

    pub fn peek_redo_stack(&self) -> Option<TransactionId> {
        self.redo_stack.last().map(|e| e.tx_id)
    }

    pub fn undo(&mut self) -> Option<(TransactionId, BufferVersion)> {
        let mut entry = self.undo_stack.pop()?;
        entry.finalized = true;
        let mut rope = self.snapshot.rope.clone();
        let mut committed = Vec::with_capacity(entry.steps.len());
        let mut redo_steps = Vec::with_capacity(entry.steps.len());

        for (post_range, old_text) in entry.steps.iter().rev() {
            let s = post_range.start.min(rope.len());
            let e = post_range.end.min(rope.len()).max(s);
            let cur_slice: String = rope.chunks_in_range(s..e).collect();
            rope.replace(s..e, old_text);
            let restored_end = s + old_text.len();
            redo_steps.push((s..restored_end, cur_slice));
            committed.push(Edit {
                old: s..e,
                new: s..restored_end,
            });
        }

        let next_rev = self.snapshot.version.rev + 1;
        self.history_vec.push(CommittedRev {
            rev: next_rev,
            edits: committed,
        });
        self.snapshot.rope = rope;
        self.snapshot.version.rev = next_rev;
        self.snapshot.version.state_id = entry.pre_state_id;
        self.snapshot.history = Arc::new(self.history_vec.clone());

        let tx_id = entry.tx_id;
        self.redo_stack.push(UndoEntry {
            tx_id,
            steps: redo_steps,
            pre_state_id: entry.pre_state_id,
            post_state_id: entry.post_state_id,
            created_at: Instant::now(),
            finalized: true,
        });
        Some((tx_id, self.snapshot.version.clone()))
    }

    pub fn redo(&mut self) -> Option<(TransactionId, BufferVersion)> {
        let entry = self.redo_stack.pop()?;
        let mut rope = self.snapshot.rope.clone();
        let mut committed = Vec::with_capacity(entry.steps.len());
        let mut undo_steps = Vec::with_capacity(entry.steps.len());

        for (pre_range, new_text) in entry.steps.iter().rev() {
            let s = pre_range.start.min(rope.len());
            let e = pre_range.end.min(rope.len()).max(s);
            let prev_slice: String = rope.chunks_in_range(s..e).collect();
            rope.replace(s..e, new_text);
            let new_end = s + new_text.len();
            undo_steps.push((s..new_end, prev_slice));
            committed.push(Edit {
                old: s..e,
                new: s..new_end,
            });
        }

        let next_rev = self.snapshot.version.rev + 1;
        self.history_vec.push(CommittedRev {
            rev: next_rev,
            edits: committed,
        });
        self.snapshot.rope = rope;
        self.snapshot.version.rev = next_rev;
        self.snapshot.version.state_id = entry.post_state_id;
        self.snapshot.history = Arc::new(self.history_vec.clone());

        let tx_id = entry.tx_id;
        self.undo_stack.push(UndoEntry {
            tx_id,
            steps: undo_steps,
            pre_state_id: entry.pre_state_id,
            post_state_id: entry.post_state_id,
            created_at: Instant::now(),
            finalized: true,
        });
        Some((tx_id, self.snapshot.version.clone()))
    }

    pub fn edited_ranges_for_transaction_id<D: EditCoord>(&self, tx_id: TransactionId) -> Vec<Range<D>> {
        if let Some(last) = self.history_vec.last()
            && (self.undo_stack.last().is_some_and(|e| e.tx_id == tx_id)
                || self.redo_stack.last().is_some_and(|e| e.tx_id == tx_id))
        {
            return last
                .edits
                .iter()
                .map(|e| D::from_byte(e.new.start)..D::from_byte(e.new.end))
                .collect();
        }
        Vec::new()
    }
}
