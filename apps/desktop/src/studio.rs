//! Workspace tabs keyed by immutable article ID, never by catalog position.
use super::*;
use std::cell::Cell;

#[derive(Default)]
struct Tabs {
    pinned: usize,
    carets: BTreeMap<slint::SharedString, (i32, i32)>,
    open: Vec<slint::SharedString>,
    closed: Vec<slint::SharedString>,
    positions: BTreeMap<slint::SharedString, f32>,
    active: slint::SharedString,
}

impl Tabs {
    fn arrange(&mut self, id: &str, delta: i32) {
        let Some(i) = self.open.iter().position(|v| v == id) else {
            return;
        };
        let target = if delta == 0 {
            if i < self.pinned {
                self.pinned -= 1;
                self.pinned
            } else {
                self.pinned += 1;
                self.pinned - 1
            }
        } else {
            let (min, max) = if i < self.pinned {
                (0, self.pinned - 1)
            } else {
                (self.pinned, self.open.len() - 1)
            };
            i.saturating_add_signed(delta as isize).clamp(min, max)
        };
        let item = self.open.remove(i);
        self.open.insert(target, item);
    }
    fn remember(&mut self, ui: &Desktop) {
        if !self.active.is_empty() {
            self.carets
                .insert(self.active.clone(), (ui.get_mark(), ui.get_point()));
            self.positions
                .insert(self.active.clone(), ui.get_scroll_ratio());
        }
    }
    fn snapshot(&self) -> session::Session {
        session::Session {
            open: self.open.iter().map(ToString::to_string).collect(),
            active: self.active.to_string(),
            pinned: self.pinned,
            positions: self
                .open
                .iter()
                .map(|k| {
                    let (a, b) = self.carets.get(k).copied().unwrap_or_default();
                    (
                        k.to_string(),
                        (self.positions.get(k).copied().unwrap_or_default(), a, b),
                    )
                })
                .collect(),
        }
    }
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
        if i < self.pinned {
            return None;
        }
        self.closed.push(self.open.remove(i));
        self.open
            .get(i.min(self.open.len().saturating_sub(1)))
            .cloned()
    }
    fn display(&self, ui: &Desktop) {
        ui.set_pinned(self.pinned as i32);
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
        // Both directions must use the same strictly monotone anchors.
        // A collapsed pane has no invertible mapping during reflow.
        if source <= 0. || phone <= 0. || !pos.is_finite() {
            return 0.;
        }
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
pub fn connect(ui: &Desktop, dir: &Path) -> Result<()> {
    let path = catalog::file(dir, "settings/studio-session.json")?;
    let saved = session::Session::read(&path, |id| {
        ui.get_stories().iter().any(|s| s.local && s.id == id)
    });
    let writable = saved.is_ok();
    if !writable {
        ui.set_status("会话文件异常，保留原件，本次不写入会话".into());
    }
    let saved = saved.unwrap_or_default();
    let mut initial = Tabs {
        open: saved.ids(),
        pinned: saved.pinned,
        ..Default::default()
    };
    for (id, &(ratio, a, b)) in &saved.positions {
        initial
            .positions
            .insert(id.as_str().into(), ratio.clamp(0., 1.));
        initial.carets.insert(id.as_str().into(), (a, b));
    }
    initial.display(ui);
    let tabs = Rc::new(RefCell::new(initial));
    let state = tabs.clone();
    let weak = ui.as_weak();
    let mut last = saved;
    let restore = last.active.clone();
    ui.on_checkpoint(move || {
        let ui = weak.unwrap();
        // The backup helper hashes the entire copy directory before and after
        // copying. Defer navigation changes until its transaction has ended.
        if ui.get_maintenance_busy() {
            return;
        }
        let mut t = state.borrow_mut();
        t.remember(&ui);
        let next = t.snapshot();
        if writable && next != last {
            if next.save(&path).is_ok() {
                last = next;
            } else {
                ui.set_status("会话位置保存失败，正文独立保存".into());
            }
        }
    });
    let state = tabs.clone();
    let weak = ui.as_weak();
    ui.on_arrange(move |id, delta| {
        let mut t = state.borrow_mut();
        t.arrange(&id, delta);
        t.display(&weak.unwrap());
    });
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
        t.remember(&ui);
        let (a, b) = t.carets.get(&id).copied().unwrap_or_default();
        ui.set_mark(a);
        ui.set_point(b);
        let position = t.activate(id.clone(), ui.get_scroll_ratio());
        t.display(&ui);
        ui.set_scroll_ratio(position);
        // The first frame commits wrapped text and native selection geometry.
        ui.set_restore_frame(ui.get_restore_frame().wrapping_add(1));
        ui.set_restoring(true);

        ui.set_offset(0);
    });
    let weak = ui.as_weak();
    ui.on_tab_measured(move || {
        let ui = weak.unwrap();
        let tick = ui.get_restore_frame();
        let weak = ui.as_weak();
        // Let the text binding and selection callbacks finish first. Stale
        // measurements cannot override input or a more recent tab.
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            if let Some(ui) = weak.upgrade()
                && ui.get_restoring()
                && ui.get_restore_frame() == tick
            {
                ui.set_restore_frame(tick.wrapping_add(1));
                ui.set_restoring(false);
            }
        });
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
            if t.open.iter().take(t.pinned).any(|k| k == &id) {
                return;
            }
            t.remember(&ui);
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
    if !restore.is_empty() {
        ui.invoke_tab_action(restore.into(), false);
    }
    Ok(())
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
    fn order_and_pins() {
        let mut t = Tabs::default();
        for k in ["a", "b", "c"] {
            t.activate(k.into(), 0.);
        }
        t.arrange("c", 0);
        t.arrange("b", -5);
        t.close("c");
        assert_eq!(t.snapshot().open, ["c", "b", "a"]);
        t.arrange("c", 0);
        t.close("c");
        assert_eq!(t.open.len(), 2);
    }
    #[test]
    fn round_trip_skips_missing_and_repeated_anchors() {
        let layout = Layout {
            rows: BTreeMap::from([(0, 0.), (1, 24.), (2, 64.), (3, 90.)]),
            blocks: BTreeMap::from([(0, 0.), (1, 120.), (2, 120.), (3, 240.), (4, 310.)]),
        };
        let project = |x, back| layout.project([0, 1, 2, 99, 3].into_iter(), x, 100., 350., back);
        for i in 0..=1000 {
            let x = i as f32 / 10.;
            assert!((project(project(x, false), true) - x).abs() < 0.001);
        }
        assert_eq!(project(-3., true), 0.);
        assert_eq!(project(121., false), 350.);
        assert_eq!(layout.project([1].into_iter(), 24., 0., 350., false), 0.);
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
