//! Independent native process probe. Only writes inside a fresh --verify-ui directory.
use super::*;
use session::Session;

pub fn prepare(state: &State, prior: &Path) -> Result<Session> {
    let mut ids: Vec<_> = state.docs.keys().cloned().collect();
    ids.sort();
    ensure!(
        ids.len() == 3 && state.remote.is_none(),
        "need exactly three offline articles"
    );
    let mut positions = BTreeMap::new();
    for (i, id) in ids.iter().enumerate() {
        let md = &state.docs[id].draft.markdown;
        let end = md.char_indices().nth(5).context("short fixture")?.0;
        positions.insert(id.clone(), ([0.28, 0.47, 0.63][i], end as i32, 0));
    }
    let mut seed = Session {
        active: ids[0].clone(),
        open: ids,
        pinned: 1,
        positions,
    };
    if prior != Path::new("-") {
        let saved = Session::read(prior, |id| state.docs.contains_key(id))?;
        ensure!(
            seed.open == saved.open && saved.pinned == 1 && saved.positions.len() == 3,
            "lost tabs"
        );
        seed.active = saved.active;
        for (id, &(ratio, a, b)) in &saved.positions {
            let expected = seed.positions[id];
            ensure!(
                (ratio - expected.0).abs() < 0.01 && (a, b) == (expected.1, expected.2),
                "checkpoint drift"
            );
        }
        seed.positions = saved.positions;
    }
    seed.save(&state.drafts.join("settings/studio-session.json"))?;
    Ok(seed)
}

pub fn run(ui: &Desktop, seed: Session) -> Result<()> {
    let weak = ui.as_weak();
    let timer = slint::Timer::default();
    let result = Rc::new(RefCell::new(Err(anyhow::anyhow!("probe interrupted"))));
    let status = result.clone();
    let index = seed
        .open
        .iter()
        .position(|id| id == &seed.active)
        .context("missing tab")?;
    let mut probe = Probe {
        seed,
        index,
        switches: 0,
        polls: 0,
    };
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(80),
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let step = probe.check(&ui);
            if !matches!(step, Ok(false)) {
                *status.borrow_mut() = step.map(|_| ());
                let _ = slint::quit_event_loop();
            }
        },
    );
    ui.run()?;
    result.replace(Ok(()))
}

struct Probe {
    seed: Session,
    index: usize,
    switches: usize,
    polls: usize,
}
impl Probe {
    fn check(&mut self, ui: &Desktop) -> Result<bool> {
        self.polls += 1;
        let id = &self.seed.open[self.index];
        let (ratio, a, b) = self.seed.positions[id];
        let source = ui.get_source_progress();
        let drift = ui.get_preview_error();
        ensure!(
            self.polls < 50,
            "switch {}: ratio {ratio} actual {source}, preview error {drift}, pending {}",
            self.switches,
            ui.get_restoring()
        );
        if ui.get_restoring() || self.polls < 2 || (source - ratio).abs() > 0.01 || drift > 1.0 {
            return Ok(false);
        }
        let article = ui
            .get_stories()
            .row_data(ui.get_current() as usize)
            .context("missing article")?;
        ensure!(
            ui.get_page() == 1
                && ui.get_pinned() == 1
                && ui.get_tabs().row_count() == 3
                && article.id == id.as_str(),
            "active tab mismatch"
        );
        ensure!(
            (ui.get_mark(), ui.get_point()) == (a, b),
            "selection drift at switch {}",
            self.switches
        );
        ensure!(ui.get_preview_progress() > 0., "empty preview");
        if self.switches == 10 {
            ui.invoke_checkpoint();
            return Ok(true);
        }
        self.index = (self.index + 1) % 3;
        self.switches += 1;
        self.polls = 0;
        ui.invoke_tab_action(self.seed.open[self.index].as_str().into(), false);
        Ok(false)
    }
}
