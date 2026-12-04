//! Undo / redo of this session's changes (SPEC.md §8.2): create, move, resize, delete and
//! field edits, from the UI or MCP clients. In memory, 20 steps.
//!
//! Each step is stored as the action that reverts it; running it yields the step that
//! reverts *that* (pushed onto the other stack).

use crate::model::{Draft, Patch, Span};

pub const MAX_STEPS: usize = 20;

// At most 20 steps are kept, so the variants' sizes don't matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Delete the event (reverts a create).
    Delete { id: String, draft: Draft },
    /// Create the event again (reverts a delete).
    Create { draft: Draft },
    /// Apply `patch` (reverts an edit that `inverse` re-applies).
    Patch {
        id: String,
        patch: Patch,
        inverse: Patch,
        span: Span,
    },
}

impl Step {
    /// What the user sees after undoing / redoing it, e.g. "Undo Delete".
    pub fn label(&self) -> &'static str {
        match self {
            Step::Delete { .. } => "Delete",
            Step::Create { .. } => "Create",
            Step::Patch { .. } => "Edit",
        }
    }
}

#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
}

fn push(stack: &mut Vec<Step>, step: Step) {
    stack.push(step);
    if stack.len() > MAX_STEPS {
        stack.remove(0);
    }
}

impl History {
    /// Records a new change; whatever could be redone is forgotten.
    pub fn record(&mut self, step: Step) {
        push(&mut self.undo, step);
        self.redo.clear();
    }

    pub fn take_undo(&mut self) -> Option<Step> {
        self.undo.pop()
    }

    pub fn take_redo(&mut self) -> Option<Step> {
        self.redo.pop()
    }

    /// After running an undo step, the step that redoes it.
    pub fn undone(&mut self, inverse: Step) {
        push(&mut self.redo, inverse);
    }

    /// After running a redo step, the step that undoes it again.
    pub fn redone(&mut self, inverse: Step) {
        push(&mut self.undo, inverse);
    }

    /// Steps naming an event id that changed (its start moved) are updated to the new id.
    pub fn rename(&mut self, old: &str, new: &str) {
        for step in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            match step {
                Step::Delete { id, .. } | Step::Patch { id, .. } if id == old => {
                    new.clone_into(id);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delete(id: &str) -> Step {
        Step::Delete {
            id: id.into(),
            draft: Draft::default(),
        }
    }

    #[test]
    fn record_clears_redo_and_caps() {
        let mut h = History::default();
        for i in 0..25 {
            h.record(delete(&i.to_string()));
        }
        let mut n = 0;
        while h.take_undo().is_some() {
            n += 1;
        }
        assert_eq!(n, MAX_STEPS);
        h.record(delete("a"));
        let step = h.take_undo().unwrap();
        h.undone(Step::Create {
            draft: Draft::default(),
        });
        assert!(h.take_redo().is_some());
        h.undone(Step::Create {
            draft: Draft::default(),
        });
        assert_eq!(step, delete("a"));
        h.record(delete("b"));
        assert!(h.take_redo().is_none());
    }

    #[test]
    fn rename_follows_moved_events() {
        let mut h = History::default();
        h.record(delete("x@1"));
        h.rename("x@1", "x@2");
        assert_eq!(h.take_undo(), Some(delete("x@2")));
    }
}
