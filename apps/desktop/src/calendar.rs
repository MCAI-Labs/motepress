use crate::{Day, Desktop, Story, model};
use slint::Model;
use time::{Date, Month, macros::format_description};

pub fn parse(iso: &str) -> Option<Date> {
    Date::parse(iso, format_description!("[year]-[month]-[day]")).ok()
}
fn month(first: Date, delta: i32) -> Option<Date> {
    let index = first.year() * 12 + first.month() as i32 - 1 + delta;
    Date::from_calendar_date(
        index.div_euclid(12),
        Month::try_from((index.rem_euclid(12) + 1) as u8).ok()?,
        1,
    )
    .ok()
}
fn days(date: Date, today: &str, stories: &[Story]) -> Vec<Day> {
    let mut cur = month(date, 0).unwrap();
    let mut result = vec![Day::default(); cur.weekday().number_days_from_monday() as usize];
    loop {
        let iso = cur.to_string();
        result.push(Day {
            today: today == iso,
            booked: stories.iter().any(|s| s.at.starts_with(&iso)),
            iso: iso.into(),
            label: cur.day().to_string().into(),
        });
        let Some(next) = cur.next_day().filter(|next| next.month() == date.month()) else {
            break;
        };
        cur = next;
    }
    result
}
pub fn select(ui: &Desktop, date: Date, delta: i32) {
    let Some(date) = (if delta == 0 {
        Some(date)
    } else {
        month(date, delta)
    }) else {
        return;
    };
    let iso = date.to_string();
    let stories: Vec<_> = ui.get_stories().iter().collect();
    ui.set_month(format!("{} 年  {} 月", date.year(), date.month() as u8).into());
    ui.set_days(model(days(date, &ui.get_now()[..10], &stories)));
    let list = stories
        .iter()
        .filter(|s| s.at.starts_with(&iso))
        .map(|s| format!("{}    {}\n{}", &s.at[11..], s.id, s.title))
        .collect::<Vec<_>>()
        .join("\n\n");
    ui.set_agenda(if list.is_empty() {
        "暂无本地排期".into()
    } else {
        list.into()
    });
    ui.set_selected(iso.into());
}

#[test]
fn monday_first_and_year_rollover() {
    let d = parse("2024-02-29").unwrap();
    let grid = days(
        d,
        "2024-02-29",
        &[Story {
            at: "2024-02-29 20:00".into(),
            ..Default::default()
        }],
    );
    assert_eq!(grid.len(), 32);
    assert!(grid[31].booked && grid[31].today);
    assert_eq!(month(d, -2).unwrap().to_string(), "2023-12-01");
    assert_eq!(month(d, 11).unwrap().to_string(), "2025-01-01");
}
