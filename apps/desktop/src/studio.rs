//! Session-only tabs keyed by immutable article ID, never by catalog position.
use super::*;
use std::cell::Cell;

#[derive(Default)]
struct Tabs {
    open: Vec<slint::SharedString>,
    closed: Vec<slint::SharedString>,
    positions: BTreeMap<slint::SharedString, f32>,
    active: slint::SharedString,
}

impl Tabs {
    fn activate(&mut self, id: slint::SharedString, position: f32) -> f32 {
        if self.active == id {
            return position;
        }
        if !self.active.is_empty() {
            self.positions.insert(self.active.clone(), position);
        }
        self.closed.retain(|v| v != &id);
        if !self.open.contains(&id) {
            self.open.push(id.clone());
        }
        self.active = id;
        self.positions
            .get(&self.active)
            .copied()
            .unwrap_or_default()
    }
    fn close(&mut self, id: &str) -> Option<slint::SharedString> {
        let i = self.open.iter().position(|v| v == id)?;
        self.closed.push(self.open.remove(i));
        self.open
            .get(i.min(self.open.len().saturating_sub(1)))
            .cloned()
    }
    fn display(&self, ui: &Desktop) {
        ui.set_tabs(model(self.open.clone()));
        ui.set_can_reopen(!self.closed.is_empty());
    }
}

// Use measured logical pixels, including wrapped lines and scaled images.
#[derive(Default)]
struct Layout {
    rows: BTreeMap<i32, f32>,
    blocks: BTreeMap<i32, f32>,
}
impl Layout {
    fn project(
        &self,
        lines: impl Iterator<Item = i32>,
        pos: f32,
        source: f32,
        phone: f32,
        back: bool,
    ) -> f32 {
        let swap = |a, b| if back { (b, a) } else { (a, b) };
        let end = swap(source, phone);
        let mut last = (0., 0.);
        for (i, line) in lines.enumerate() {
            let (Some(&x), Some(&y)) = (self.rows.get(&line), self.blocks.get(&(i as i32))) else {
                continue;
            };
            let point = swap(x, y);
            if point.0 <= last.0 || point.1 <= last.1 || point.0 >= end.0 || point.1 >= end.1 {
                continue;
            }
            if pos <= point.0 {
                return interpolate(last, point, pos);
            }
            last = point;
        }
        interpolate(last, end, pos)
    }
}
fn interpolate(a: (f32, f32), b: (f32, f32), x: f32) -> f32 {
    if b.0 <= a.0 {
        return a.1;
    }
    a.1 + (b.1 - a.1) * ((x - a.0) / (b.0 - a.0)).clamp(0., 1.)
}
pub fn connect(ui: &Desktop) {
    let tabs = Rc::new(RefCell::new(Tabs::default()));
    let store = tabs.clone();
    let weak = ui.as_weak();
    ui.on_activate_tab(move |id| {
        let ui = weak.unwrap();
        if id.is_empty() {
            return;
        }
        let mut t = store.borrow_mut();
        if t.active == id {
            return;
        }
        let position = t.activate(id.clone(), ui.get_scroll_ratio());
        t.display(&ui);
        ui.set_scroll_ratio(position);
        // Binding new text resets the native caret and scroll offset. Restore only
        // once Slint has committed that change, and never after another switch.
        let weak = ui.as_weak();
        let tabs = store.clone();
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            if let Some(ui) = weak.upgrade()
                && ui.get_page() == 1
                && tabs.borrow().active == id
            {
                ui.set_scroll_ratio(position);
            }
        });
        ui.set_offset(0);
    });
    let weak = ui.as_weak();
    ui.on_tab_action(move |id, close| {
        let ui = weak.unwrap();
        if !ui.invoke_flush() || ui.get_save_failed() {
            return;
        }
        let mut t = tabs.borrow_mut();
        let Some(id) = (if id.is_empty() {
            t.closed.last().cloned()
        } else {
            Some(id)
        }) else {
            return;
        };
        let next = if close {
            let next = t.close(&id);
            t.display(&ui);
            if id != t.active {
                return;
            }
            let Some(next) = next else {
                t.positions.insert(id, ui.get_scroll_ratio());
                t.active = Default::default();
                ui.set_page(5);
                return;
            };
            next
        } else {
            id
        };
        drop(t);
        if let Some(i) = ui
            .get_stories()
            .iter()
            .position(|s| s.local && s.id == next)
        {
            ui.invoke_choose(i as i32);
        } else {
            ui.set_status("文章已不可用，请检查文章库".into());
        }
    });
    let layout = Rc::new(RefCell::new(Layout::default()));
    let geo = layout.clone();
    let weak = ui.as_weak();
    let queued = Rc::new(Cell::new(false));
    ui.on_measure_row(move |phone, i, y| {
        let mut l = geo.borrow_mut();
        let rows = if phone { &mut l.blocks } else { &mut l.rows };
        if rows.insert(i, y) == Some(y) || queued.replace(true) {
            return;
        }
        let weak = weak.clone();
        let queued = queued.clone();
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            queued.set(false);
            if let Some(ui) = weak.upgrade() {
                ui.set_layout_tick(ui.get_layout_tick().wrapping_add(1));
            }
        });
    });
    let weak = ui.as_weak();
    ui.on_project(move |pos, src, dst, back, _| {
        let ui = weak.unwrap();
        layout
            .borrow()
            .project(ui.get_blocks().iter().map(|b| b.row), pos, src, dst, back)
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tab_roundtrip() {
        let mut tabs = Tabs::default();
        tabs.activate("A".into(), 0.);
        tabs.activate("B".into(), 0.4);
        assert_eq!(tabs.close("B").unwrap(), "A");
        assert_eq!(tabs.activate("A".into(), 0.7), 0.4);
        assert_eq!(tabs.activate("B".into(), 0.5), 0.7);
        assert!(tabs.closed.is_empty());
    }
    #[test]
    fn tall_image_and_reflow() {
        let mut layout = Layout {
            rows: BTreeMap::from([(3, 60.), (5, 100.)]),
            blocks: BTreeMap::from([(0, 80.), (1, 480.)]),
        };
        for (x, y) in [(0., 0.), (80., 280.), (100., 480.), (200., 600.)] {
            assert_eq!(layout.project([3, 5].into_iter(), x, 200., 600., false), y);
            assert_eq!(layout.project([3, 5].into_iter(), y, 200., 600., true), x);
        }
        layout.blocks.insert(1, 360.);
        assert_eq!(
            layout.project([3, 5].into_iter(), 100., 200., 600., false),
            360.
        );
    }
}
