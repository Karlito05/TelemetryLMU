// FIXME: Add right to left versions for display functions.

use crate::pages::map::map_main::{Dp, MapPage};
use eframe::egui::*;

impl MapPage {
    pub(in crate::pages::map::controls) fn draw_input_row(&mut self, ui: &mut Ui) {
        // What to show when no lap is loaded: no pedals, wheel centred.
        let idle = Dp {
            steering: 0.5,
            ..Default::default()
        };
        let current = |car: &[Dp], cur_dp: Option<usize>| {
            cur_dp.and_then(|i| car.get(i)).copied().unwrap_or(idle)
        };
        let dp_1 = current(&self.car_1, self.cur_dp_1);
        let dp_2 = current(&self.car_2, self.cur_dp_2);

        let row_rect = ui
            .add_sized(
                vec2(ui.available_width(), ui.available_height()),
                |ui: &mut Ui| {
                    ui.horizontal_centered(|ui| {
                        self.draw_dp(ui, &dp_1, false);

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            self.draw_dp(ui, &dp_2, true);
                        })
                    })
                    .response
                },
            )
            .rect;

        self.draw_delta(ui, &row_rect);
    }

    /// Pedals, wheel, speed and gear of one car. In a right-to-left layout the widgets come out
    /// mirrored.
    fn draw_dp(&self, ui: &mut Ui, dp: &Dp, rtl: bool) {
        self.draw_pedal_inputs(ui, dp.throttle, dp.brake);
        ui.add_space(8.0);
        self.draw_wheel_input(ui, dp.steering);
        ui.separator();
        self.draw_speed(ui, dp.speed, rtl);
        ui.separator();
        self.draw_gear(ui, dp.gear);
    }
}
