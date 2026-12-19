use eframe::egui::*;

use crate::pages::telemetry::telemetry_main::{
    DynGraphData, Lap, TelemetryPage, stacked_graph_style,
};

use super::graph::graph_main::graph;

impl TelemetryPage {
    pub(in crate::pages::telemetry::normal_mode) fn draw_graphs_normal(
        &self,
        ui: &mut Ui,
        graphs_rect: Rect,
    ) {
        let Some(provider) = self.telemetry_provider.as_ref().as_ref() else {
            return;
        };
        // One snapshot per frame, shared by all graphs. If the game has closed there is
        // nothing to scale the graphs against, so skip drawing them.
        let Some(telemetry) = provider.snapshot() else {
            return;
        };
        let cur_lap_guard = provider.cur_lap.lock().unwrap();
        let best_lap_guard = provider.best_lap.lock().unwrap();

        let car_num = self.cur_driver.1 as usize;
        let cur = &cur_lap_guard[car_num];
        let best = self
            .ref_lap_override
            .as_ref()
            .unwrap_or(&best_lap_guard[car_num]);

        let graphs = &self.layouts[self.cur_layout_index].graphs;

        ui.put(graphs_rect, |ui: &mut Ui| {
            ui.vertical(|ui| {
                let margins = 64.0;
                for (i, graph_info) in graphs.iter().enumerate() {
                    let value_index = graph_info.ref_val_type as usize;
                    let dyn_graph_data = DynGraphData {
                        cur_lap: Lap {
                            values: &cur.datapoints[value_index],
                            distances: &cur.distances,
                        },
                        ref_lap: Lap {
                            values: &best.datapoints[value_index],
                            distances: &best.distances,
                        },
                    };

                    let (corner_radius, height_adjust) = stacked_graph_style(i, graphs.len());
                    graph(
                        ui,
                        graph_info,
                        &dyn_graph_data,
                        car_num,
                        vec2(
                            graphs_rect.width(),
                            graph_info.size_percent * graphs_rect.height() + height_adjust,
                        ),
                        corner_radius,
                        margins,
                        &telemetry,
                    );
                }
            })
            .response
        });
    }
}
