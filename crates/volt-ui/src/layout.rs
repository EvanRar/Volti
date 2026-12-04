//! Flat control table shared across painting, hit-testing, and keyboard focus navigation.

use volt_model::{ControlState, PointF, RectF};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HitId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Button,
    IconButton,
    Toggle,
    DeviceRow,
    Tab,
    Pill,
    Static,
}

#[derive(Debug, Clone)]
pub struct LayoutNode {
    pub id: HitId,
    pub kind: NodeKind,
    pub rect: RectF,
    pub enabled: bool,
    pub focusable: bool,
}

#[derive(Debug, Default)]
pub struct InteractionState {
    pub hovered: Option<HitId>,
    pub pressed: Option<HitId>,
    pub focused: Option<HitId>,
    pub nodes: Vec<LayoutNode>,
}

impl InteractionState {
    pub fn begin_layout(&mut self) {
        self.nodes.clear();
    }

    pub fn push(&mut self, id: HitId, kind: NodeKind, rect: RectF, enabled: bool, focusable: bool) {
        self.nodes.push(LayoutNode {
            id,
            kind,
            rect: rect.sanitize(),
            enabled,
            focusable,
        });
    }

    /// Reverse-order hit test so topmost overlay/control wins.
    pub fn hit_test(&self, pt: PointF) -> Option<HitId> {
        self.nodes
            .iter()
            .rev()
            .find(|n| n.enabled && n.kind != NodeKind::Static && n.rect.contains(pt))
            .map(|n| n.id)
    }

    pub fn state_for(&self, id: HitId, enabled: bool, selected: bool) -> ControlState {
        if !enabled {
            return ControlState::Disabled;
        }
        if self.pressed == Some(id) && self.hovered == Some(id) {
            return ControlState::Pressed;
        }
        if selected {
            return ControlState::Selected;
        }
        if self.hovered == Some(id) {
            return ControlState::Hover;
        }
        if self.focused == Some(id) {
            return ControlState::Focused;
        }
        ControlState::Normal
    }

    pub fn focus_next(&mut self, reverse: bool) -> bool {
        let focusables: Vec<HitId> = self
            .nodes
            .iter()
            .filter(|n| n.enabled && n.focusable)
            .map(|n| n.id)
            .collect();
        if focusables.is_empty() {
            self.focused = None;
            return false;
        }

        let next = match self.focused.and_then(|cur| focusables.iter().position(|&id| id == cur)) {
            Some(idx) => {
                if reverse {
                    if idx == 0 {
                        focusables[focusables.len() - 1]
                    } else {
                        focusables[idx - 1]
                    }
                } else {
                    focusables[(idx + 1) % focusables.len()]
                }
            }
            None => {
                if reverse {
                    focusables[focusables.len() - 1]
                } else {
                    focusables[0]
                }
            }
        };
        let changed = self.focused != Some(next);
        self.focused = Some(next);
        changed
    }
}
