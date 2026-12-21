//! A portable preset contains only bounded choices. No CSS, paths or article data.
use super::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub size: u8,
    pub gap: u8,
    pub palette: u8,
    pub portrait: bool,
    pub sans: bool,
}
impl Default for Preset {
    fn default() -> Self {
        Self {
            size: 17,
            gap: 20,
            palette: 0,
            portrait: true,
            sans: false,
        }
    }
}
impl Preset {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (15..=20).contains(&self.size)
                && [12, 16, 20, 24].contains(&self.gap)
                && self.palette <= 2,
            "模板参数超出范围"
        );
        Ok(())
    }
    pub fn show(&self, ui: &Desktop) {
        ui.set_size_choice(i32::from(self.size) - 15);
        ui.set_gap_choice((i32::from(self.gap) - 12) / 4);
        ui.set_tint(i32::from(self.palette));
        ui.set_portrait_on(self.portrait);
        ui.set_sans(self.sans);
    }
    pub fn from_ui(ui: &Desktop) -> Result<Self> {
        let p = Self {
            size: (ui.get_size_choice() + 15).try_into()?,
            gap: (ui.get_gap_choice() * 4 + 12).try_into()?,
            palette: ui.get_tint().try_into()?,
            portrait: ui.get_portrait_on(),
            sans: ui.get_sans(),
        };
        p.validate()?;
        Ok(p)
    }
    pub fn apply(&self, theme: &mut motepress_theme::Theme) -> Result<()> {
        self.validate()?;
        if self == &Self::default() {
            return Ok(());
        }
        if self.palette != 0 && theme.paper != "#0c1827" {
            theme.accent = if self.palette == 1 {
                "#074f91"
            } else {
                "#156553"
            }
            .into();
        }
        let family = if self.sans {
            "font-family:sans-serif;"
        } else {
            ""
        };
        theme.style.push_str(&format!(
            "article{{font-size:{}px;{family}}}article p{{margin-bottom:{}px}}",
            self.size, self.gap
        ));
        Ok(())
    }
}
pub fn connect(ui: &Desktop) {
    let weak = ui.as_weak();
    ui.on_customize(move |op| {
        let ui = weak.unwrap();
        let result = (|| -> Result<()> {
            let preset = match op {
                0 => Preset::default(),
                1 => {
                    let value = ui.get_preset_json();
                    ensure!(value.len() <= 512, "模板文件过长");
                    serde_json::from_str(&value).context("请检查模板 JSON")?
                }
                _ => Preset::from_ui(&ui)?,
            };
            preset.validate()?;
            ui.set_preset_json(serde_json::to_string(&preset)?.into());
            if op != 2 {
                preset.show(&ui);
                ui.invoke_edit();
                ui.invoke_flush();
            }
            Ok(())
        })();
        ui.set_preset_status(match result {
            Ok(()) => if op == 2 {
                "复制下面的 JSON 即可分享样式"
            } else {
                "已应用至当前副本，请检查保存状态"
            }
            .into(),
            Err(e) => e.to_string().into(),
        });
    });
}

#[test]
fn portable_styles() -> Result<()> {
    let p = Preset {
        size: 18,
        palette: 1,
        ..Default::default()
    };
    let q: Preset = serde_json::from_str(&serde_json::to_string(&p)?)?;
    assert_eq!(q, p);
    let mut t = motepress_theme::find("paper-letter")?;
    p.apply(&mut t)?;
    assert!(t.style.contains("18px"));
    assert!(Preset { size: 50, ..p }.validate().is_err());
    Ok(())
}
