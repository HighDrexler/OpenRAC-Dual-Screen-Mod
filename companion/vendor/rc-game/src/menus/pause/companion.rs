//! Dual-screen presentation only. The original widgets still own navigation, actions and hit tests.
use super::{Data, PageMenu};
use crate::menus::MenuDraw;

impl PageMenu {
    /// Controls occupy the companion; passive artwork and descriptions belong on the main display.
    /// Keep paired controls (equipment grid + assignment ring, for example) together.
    pub fn companion_controls(&self) -> Vec<[i32; 4]> {
        if !self.active || self.trans != 0 || self.target != 0 { return Vec::new(); }
        let grid = self.companion_grid_widgets();
        if !grid.is_empty() { return grid.iter().map(|id| self.widgets[id].rect).collect(); }
        let Some(page) = self.pages.get(&self.current) else { return Vec::new() };
        page.widgets.iter().filter_map(|id| self.widgets.get(id)).filter(|w| {
            w.dflags & 4 == 0 && w.draw != 0 && w.rect[2] > 8 && w.rect[3] > 8
                && w.rect[0] < 512 && w.rect[1] < 416 && w.rect[0]+w.rect[2] > 0 && w.rect[1]+w.rect[3] > 0
                && match &w.data {
                    Data::List(_) => w.update != 0,
                    Data::Toggle(_) | Data::Camera(_) | Data::Sound { .. }
                    | Data::Quit | Data::Confirm | Data::Missions(_) | Data::Scroller(_)
                    | Data::Port(_) | Data::Grid(_) | Data::Controls { .. } | Data::Slots { .. }
                    | Data::IconList(_) | Data::Skill => true,
                    Data::Map { passive } => !passive,
                    // Save-slot and confirmation widgets have their own callbacks.
                    Data::Other => w.update != 0,
                    _ => false,
                }
        }).map(|w| w.rect).collect()
    }
}

/// Partition complete panel blocks, retaining their local coordinates and image references.
/// Outside-panel modal draws remain on the companion, so save/confirmation dialogs take precedence.
pub fn split_panels(draws: &[MenuDraw], controls: &[[i32; 4]]) -> (Vec<MenuDraw>, Vec<MenuDraw>) {
    let (mut lower, mut upper) = (Vec::new(), Vec::new());
    let mut panel = None;
    for draw in draws {
        match draw {
            MenuDraw::PanelBegin { x, y, w, h, .. } => {
                panel = Some(controls.contains(&[*x,*y,*w,*h]));
            }
            MenuDraw::PanelEnd => {
                match panel.take() {
                    Some(true) => lower.push(draw.clone()),
                    Some(false) => upper.push(draw.clone()),
                    None => {}
                }
                continue;
            }
            // The companion has its own frames; discard the old empty panels and screen noise.
            MenuDraw::Static(_) | MenuDraw::Snapshot | MenuDraw::Darken { .. } if panel.is_none() => continue,
            MenuDraw::Rect { rgba: 0x8010_0808, .. } if panel.is_none() => continue,
            _ => {}
        }
        match panel {
            Some(false) => upper.push(draw.clone()),
            _ => lower.push(draw.clone()),
        }
    }
    (lower, upper)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_preserves_panel_coordinates_and_modal_content() {
        let control=MenuDraw::PanelBegin{x:270,y:120,w:180,h:220,clear:0x80100808};
        let art=MenuDraw::PanelBegin{x:20,y:30,w:220,h:100,clear:0x80100808};
        let body=MenuDraw::Rect{x0:1,y0:2,x1:50,y1:20,rgba:0x80ffffff};
        let modal=MenuDraw::Rect{x0:32,y0:80,x1:480,y1:300,rgba:0x80000000};
        let draws=vec![MenuDraw::Snapshot,art.clone(),body.clone(),MenuDraw::PanelEnd,
            control.clone(),body.clone(),MenuDraw::PanelEnd,modal.clone()];
        let (lower,upper)=split_panels(&draws,&[[270,120,180,220]]);
        assert_eq!(lower,vec![control,body.clone(),MenuDraw::PanelEnd,modal]);
        assert_eq!(upper,vec![art,body,MenuDraw::PanelEnd]);
    }
}
