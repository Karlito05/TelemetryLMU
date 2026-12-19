use crate::pages::map::map_main::MapPage;
use eframe::egui::*;

impl MapPage {
    /// Draws the map background and applies pan/zoom input. Returns a painter clipped to the
    /// map for drawing lines with [`Self::paint_line`].
    pub(super) fn draw_map_view(&mut self, ui: &mut Ui, rect: Rect) -> Painter {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(24), Color32::from_rgb(22, 23, 28));
        let response = ui.allocate_rect(rect, Sense::click_and_drag());

        if response.dragged() {
            self.offset += response.drag_delta();
        }

        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let mouse = response.hover_pos().unwrap_or(rect.center());
                let world = self.to_world(rect, mouse);

                self.zoom = (self.zoom * (1.0 + scroll * 0.01)).clamp(0.1, 10.0);

                self.offset = mouse - rect.center() - world * self.zoom;
            }
        }

        ui.painter().with_clip_rect(rect)
    }

    /// Draws a polyline given in world coordinates.
    pub(super) fn paint_line(
        &self,
        painter: &Painter,
        rect: Rect,
        points: impl Iterator<Item = Pos2>,
        color: Color32,
    ) {
        let points: Vec<Pos2> = points.map(|p| self.to_screen(rect, p.to_vec2())).collect();
        painter.add(Shape::line(points, Stroke::new(0.5 * self.zoom, color)));
    }
}
