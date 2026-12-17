use eframe::egui::*;

use crate::{
    pages::telemetry::telemetry_main::{GraphInfo, Lap},
    providers::telemetry_provider::{
        interface::SharedMemoryObjectOut, telemetry_value_type::TelemetryValueType,
    },
};

#[expect(clippy::too_many_arguments)]
pub(super) fn draw_lap(
    painter: &Painter,
    rect: Rect,
    lap: &Lap,
    graph_info: &GraphInfo,
    telemetry: &SharedMemoryObjectOut,
    margins: f32,
    stroke: Stroke,
    car_num: usize,
) {
    let mut size = rect.size();
    size.y -= margins;
    let pos = rect.min;
    let points: Vec<Pos2> = lap
        .values
        .iter()
        .zip(lap.distances)
        .map(|(&value, &distance)| {
            let x =
                TelemetryValueType::normalize_distance_into_lap(telemetry, distance as f64) as f32;
            let y = graph_info
                .ref_val_type
                .normalize(value as f64, telemetry, car_num) as f32;
            pos2(
                x * size.x + pos.x,
                (1.0 - y) * size.y + pos.y + margins / 2.0,
            )
        })
        .collect();

    painter.add(Shape::line(points, stroke));
}
