use super::*;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
pub fn current(ui: &Desktop) -> Result<String> {
    Ok(ui
        .get_stories()
        .row_data(ui.get_current() as usize)
        .filter(|s| s.local)
        .context("请先选择本地文章")?
        .id
        .into())
}
fn feedback(ui: &Desktop, result: Result<()>) {
    ui.set_message(
        result
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default()
            .into(),
    );
}
pub fn connect(ui: &Desktop, state: Rc<RefCell<State>>) {
    let weak = ui.as_weak();
    let data = state.clone();
    ui.on_media_action(move |op| {
        let ui = weak.unwrap();
        feedback(
            &ui,
            (|| {
                let id = current(&ui)?;
                match op {
                    0 => assets::list(&data.borrow(), &ui, &id),
                    1 | 2 | 5 | 6 => {
                        let key = ui
                            .get_media()
                            .row_data(ui.get_asset_index() as usize)
                            .context("请选择图片")?
                            .key;
                        if op >= 5 {
                            let mut data = data.borrow_mut();
                            let article = assets::article(
                                &data.library,
                                &data.drafts,
                                &data.docs[&id].draft,
                            )?;
                            let bytes = if let Some(uri) = article.assets.get(key.as_str()) {
                                assets::crop(uri, op == 6)?
                            } else {
                                assets::crop(&assets::uri(&data.drafts, &key)?, op == 6)?
                            };
                            ui.set_asset_query("".into());
                            ui.set_asset_filter("全部".into());
                            let k = assets::store(&data.drafts, &bytes, false)?;
                            assets::attach(&mut data, &ui, &id, &k, 0)
                        } else {
                            assets::attach(&mut data.borrow_mut(), &ui, &id, &key, op)
                        }
                    }
                    _ => {
                        let bytes = assets::pick(op == 4)?;
                        assets::import(&mut data.borrow_mut(), &ui, &id, &bytes)
                    }
                }
            })(),
        );
    });
    let weak = ui.as_weak();
    let data = state.clone();
    ui.window().on_winit_window_event(move |_, event| {
        use winit::event::WindowEvent as Event;
        if let Some(ui) = weak.upgrade()
            && matches!(
                event,
                Event::MouseInput { .. }
                    | Event::MouseWheel { .. }
                    | Event::KeyboardInput { .. }
                    | Event::Touch(_)
                    | Event::Ime(_)
            )
        {
            ui.set_restoring(false);
        }
        if let winit::event::WindowEvent::DroppedFile(path) = event
            && let Some(ui) = weak.upgrade()
            && ui.get_page() == 9
        {
            feedback(
                &ui,
                (|| {
                    assets::import(
                        &mut data.borrow_mut(),
                        &ui,
                        &current(&ui)?,
                        &assets::file_bytes(path)?,
                    )
                })(),
            );
        }
        EventResult::Propagate
    });
    let weak = ui.as_weak();
    let data = state.clone();
    ui.on_history_action(move |op, key| {
        let ui = weak.unwrap();
        feedback(
            &ui,
            current(&ui).and_then(|id| history::action(&mut data.borrow_mut(), &ui, &id, op, &key)),
        );
    });
    remote::connect(ui, state);
}
