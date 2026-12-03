//! Bounded undo/redo timeline [`History<T>`] with coalescing key support for smooth text/drag edits.

use std::collections::VecDeque;

/// Bounded undo/redo state container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct History<T> {
    current: T,
    undo_stack: VecDeque<T>,
    redo_stack: Vec<T>,
    max_undo: usize,
    last_coalesce_key: Option<u64>,
}

impl<T: Clone> History<T> {
    /// Creates a history initialized at `initial` retaining up to `max_undo` snapshots.
    pub fn new(initial: T, max_undo: usize) -> Self {
        Self {
            current: initial,
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            max_undo: max_undo.max(1),
            last_coalesce_key: None,
        }
    }

    pub fn current(&self) -> &T {
        &self.current
    }

    /// Mutates current state without pushing an undo snapshot (e.g. viewport cursor state).
    pub fn mutate_untracked(&mut self) -> &mut T {
        &mut self.current
    }

    /// Pushes `next` as a new discrete undo step and clears redo history.
    pub fn push(&mut self, next: T) {
        let prev = std::mem::replace(&mut self.current, next);
        if self.undo_stack.len() >= self.max_undo {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(prev);
        self.redo_stack.clear();
        self.last_coalesce_key = None;
    }

    /// Coalesces continuous updates sharing `coalesce_key` (e.g. typing word or slider drag)
    /// into a single undo entry while starting a fresh entry whenever `coalesce_key` changes.
    pub fn push_coalesced(&mut self, next: T, coalesce_key: u64) {
        if self.last_coalesce_key == Some(coalesce_key) && !self.undo_stack.is_empty() {
            self.current = next;
            self.redo_stack.clear();
        } else {
            self.push(next);
            self.last_coalesce_key = Some(coalesce_key);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop_back() else {
            return false;
        };
        let cur = std::mem::replace(&mut self.current, prev);
        self.redo_stack.push(cur);
        self.last_coalesce_key = None;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let cur = std::mem::replace(&mut self.current, next);
        if self.undo_stack.len() >= self.max_undo {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(cur);
        self.last_coalesce_key = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_supports_push_coalescing_capacity_undo_and_redo() {
        let mut h = History::new(0, 3);
        h.push_coalesced(1, 42);
        h.push_coalesced(2, 42);
        h.push_coalesced(3, 42);
        assert_eq!(*h.current(), 3);
        assert_eq!(h.undo_len(), 1);

        h.push(10);
        h.push(20);
        h.push(30); // Evicts oldest snapshot (0) because max_undo=3
        assert_eq!(h.undo_len(), 3);
        assert!(h.undo());
        assert_eq!(*h.current(), 20);
        assert!(h.redo());
        assert_eq!(*h.current(), 30);

        assert!(h.undo());
        h.push(99);
        assert!(!h.can_redo());
        assert_eq!(*h.current(), 99);
    }
}
