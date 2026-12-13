//! Read-only companion progress. Names, instructions, planet membership and totals come from the disc.
use super::{Data, PageMenu};
use crate::{game_state::GameState, menus::MenuAssets};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skill {
    /// Original list index, also the saved skill-point byte. Never renumber after planet filtering.
    pub id: usize,
    pub level: i32,
    pub name: String,
    pub instruction: String,
}

#[derive(Clone, Debug, Default)]
pub struct Catalog { pub skills: Vec<Skill>, pub gold_totals: Vec<i32> }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress<'a> {
    pub gold_found: usize,
    pub gold_total: usize,
    pub skills: Vec<(&'a Skill, bool)>,
}

pub fn plain_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).chars().filter_map(|c| {
        if matches!(c, '\n' | '\r' | '\t') { Some(' ') }
        else if c.is_control() { None } else { Some(c) }
    }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Catalog {
    pub fn read(menu: &PageMenu, assets: &MenuAssets) -> Self {
        let mut result = Self { skills: Vec::new(), gold_totals: menu.map.tables.gold_totals.clone() };
        // Find the original Skill Points page by its widget type, so relocated overlays work too.
        let Some(page) = menu.pages.values().find(|p| p.widgets.iter().any(|id|
            menu.widgets.get(id).is_some_and(|w| matches!(w.data, Data::Skill)))) else { return result };
        let list = page.widgets.iter().filter_map(|id| menu.widgets.get(id)).find_map(|w| match &w.data {
            Data::List(l) if l.flags & 0x200 != 0 => Some(l), _ => None,
        });
        let label = page.widgets.iter().filter_map(|id| menu.widgets.get(id)).find_map(|w| match &w.data {
            Data::Label(l) if l.flags & 0x800 != 0 => Some(l), _ => None,
        });
        let (Some(list), Some(label)) = (list, label) else { return result };
        for (id, item) in list.items.iter().take(30).enumerate() {
            let address = label.id.checked_add((id as u32).saturating_mul(label.stride));
            let message = label.table.as_ref().and_then(|t| t.get(id)).copied()
                .or_else(|| address.and_then(|a| assets.overlay.u32(a)));
            if let Some(message) = message {
                result.skills.push(Skill { id, level: item.arg as i32,
                    name: plain_text(assets.msg(item.label as i32)), instruction: plain_text(assets.msg(message as i32)) });
            }
        }
        result
    }

    pub fn progress<'a>(&'a self, level: i32, gs: &GameState) -> Progress<'a> {
        let Ok(index) = usize::try_from(level) else { return Progress::default() };
        let Some(saved) = gs.levels.get(index) else { return Progress::default() };
        let gold_total = self.gold_totals.get(index).copied().unwrap_or(0).clamp(0, 4) as usize;
        Progress { gold_total,
            gold_found: saved.gold_bolts.iter().filter(|&&b| b != 0).count().min(gold_total),
            skills: self.skills.iter().filter(|s| s.level == level)
                .map(|s| (s, gs.global.skill_points.get(s.id).is_some_and(|&b| b != 0))).collect(),
        }
    }
}
