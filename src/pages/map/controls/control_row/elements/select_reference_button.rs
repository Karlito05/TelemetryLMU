use std::sync::Arc;

use crate::{
    components::button::button,
    pages::map::{
        map_main::{CarInfo, Dp, MapPage},
        utils::track_reference::get_track_reference,
    },
    providers::{
        settings_provider::SettingsProvider,
        telemetry_provider::{
            interface::TelemVect3, telemetry_provider_main::SaveData,
            telemetry_value_type::TelemetryValueType,
        },
    },
};
use eframe::egui::*;

impl MapPage {
    #[expect(clippy::too_many_arguments)]
    pub(in crate::pages::map::controls::control_row) fn draw_select_reference_button(
        ui: &mut Ui,
        cur_dp: &mut Option<usize>,
        car: &mut Vec<Dp>,
        car_info: &mut Option<CarInfo>,
        car_info_other: &Option<CarInfo>,
        settings: Arc<SettingsProvider>,
        track_reference: &mut Option<(Vec<Pos2>, Vec<Pos2>)>,
        show_track_not_same_popup: &mut bool,
    ) {
        let clicked = button(
            ui,
            vec2(140.0, 32.0),
            CornerRadius::same(8),
            Color32::from_rgb(19, 141, 241),
            "Select Reference",
            FontId::new(14.0, FontFamily::Proportional),
            Color32::WHITE,
        )
        .clicked();
        if !clicked {
            return;
        }

        let Some(path) = rfd::FileDialog::new()
            .set_title("Select a reference file")
            .set_directory(&*settings.record_save_path.read().unwrap())
            .add_filter("JSON files", &["json"])
            .pick_file()
        else {
            return;
        };
        let Some(save_data) = SaveData::load(&path) else {
            return;
        };

        if car_info_other
            .as_ref()
            .is_some_and(|other| other.track != save_data.track)
        {
            *show_track_not_same_popup = true;
            return;
        }

        if let Some(track) = get_track_reference(&save_data.track) {
            *track_reference = Some((to_map(&track.line1), to_map(&track.line2)));
        }

        *cur_dp = None;
        *car = data_points(&save_data);
        *car_info = Some(CarInfo {
            class: save_data.car_class,
            car: save_data.car,
            driver: save_data.driver_name,
            laptime: save_data.lap_time,
            track: save_data.track,
        });
    }
}

/// Projects world positions onto the map plane.
fn to_map(line: &[TelemVect3]) -> Vec<Pos2> {
    line.iter()
        .map(|tv| pos2(tv.x as f32, -tv.z as f32))
        .collect()
}

/// Builds the replay samples of a saved lap. Stops at the shortest of the recorded buffers, so
/// a truncated or inconsistent file can't cause an out-of-bounds panic.
fn data_points(save_data: &SaveData) -> Vec<Dp> {
    let values = |value_type: TelemetryValueType| &save_data.lap_data[value_type as usize];
    let len = [
        save_data.positions.len(),
        save_data.distances.len(),
        save_data.times.len(),
    ]
    .into_iter()
    .chain(save_data.lap_data.iter().map(Vec::len))
    .min()
    .unwrap_or(0);

    (0..len)
        .map(|i| {
            let position = save_data.positions[i];
            Dp {
                pos: pos2(position.x as f32, -position.z as f32),
                distance: save_data.distances[i],
                time_since_lap_start: save_data.times[i],
                speed: values(TelemetryValueType::Speed)[i],
                gear: values(TelemetryValueType::Gear)[i] as i32,
                throttle: values(TelemetryValueType::Throttle)[i],
                brake: values(TelemetryValueType::Brake)[i],
                steering: values(TelemetryValueType::Steering)[i] + 0.5,
            }
        })
        .collect()
}
