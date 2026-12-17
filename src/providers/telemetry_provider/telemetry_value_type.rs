use core::fmt;

use crate::providers::telemetry_provider::interface::{SharedMemoryObjectOut, TelemVect3};

#[derive(serde::Deserialize, serde::Serialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum TelemetryValueType {
    #[default]
    Rpm,
    Speed,
    Throttle,
    Brake,
    Delta,
    Gear,
    Steering,
}

impl TelemetryValueType {
    /// Number of recorded value types; the length of every per-type array.
    pub const COUNT: usize = Self::ALL.len();

    /// Every value type, in recording order (`ALL[t as usize] == t`).
    pub const ALL: [Self; 7] = [
        Self::Rpm,
        Self::Speed,
        Self::Throttle,
        Self::Brake,
        Self::Delta,
        Self::Gear,
        Self::Steering,
    ];
}

impl fmt::Display for TelemetryValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Rpm => "rpm",
            Self::Speed => "speed",
            Self::Throttle => "throttle",
            Self::Brake => "brake",
            Self::Delta => "delta",
            Self::Gear => "gear",
            Self::Steering => "steering",
        };
        f.write_str(s)
    }
}

impl TelemetryValueType {
    pub fn get_value(&self, t: &SharedMemoryObjectOut, driver: usize) -> f64 {
        let info = &t.telemetry.telemetry_info[driver];
        match self {
            Self::Rpm => info.m_engine_rpm,
            Self::Speed => -info.m_local_vel.z * 3.6,
            Self::Throttle => info.m_unfiltered_throttle,
            Self::Brake => info.m_unfiltered_brake,
            Self::Delta => info.m_delta_best,
            Self::Gear => info.m_gear as f64,
            Self::Steering => info.m_unfiltered_steering,
        }
    }

    pub fn get_unit(&self) -> &'static str {
        match self {
            Self::Rpm => "RPM",
            Self::Speed => "km/h",
            Self::Throttle | Self::Brake => "%",
            Self::Delta => "s",
            Self::Gear => "",
            Self::Steering => "deg",
        }
    }

    pub fn get_max_value(&self, t: &SharedMemoryObjectOut, car_num: usize) -> f64 {
        match self {
            Self::Rpm => t.telemetry.telemetry_info[car_num].m_engine_max_rpm,
            Self::Speed => 350.0,
            Self::Throttle => 1.0,
            Self::Brake => 1.0,
            Self::Delta => 10.0,
            Self::Gear => t.telemetry.telemetry_info[car_num].m_max_gears as f64,
            Self::Steering => 1.0,
        }
    }

    pub fn normalize(&self, v: f64, t: &SharedMemoryObjectOut, car_num: usize) -> f64 {
        match self {
            Self::Delta => v / (self.get_max_value(t, car_num) / 2.0) + 0.5,
            Self::Steering => v / self.get_max_value(t, car_num) + 0.5,
            _ => v / self.get_max_value(t, car_num),
        }
    }

    /// Labels for each gridline, from the top of the graph down.
    pub fn get_unit_labels(
        &self,
        telemetry: &SharedMemoryObjectOut,
        n_gridlines: i32,
        car_num: usize,
    ) -> Vec<String> {
        let max = self.get_max_value(telemetry, car_num);
        let unit = self.get_unit();

        (0..n_gridlines)
            .map(|i| {
                // Fraction of the way from the bottom (0.0) to the top (1.0) of the graph.
                let fraction = (n_gridlines - 1 - i) as f64 / (n_gridlines - 1) as f64;
                let value = match self {
                    Self::Throttle | Self::Brake => max * fraction * 100.0,
                    Self::Delta => max * fraction - max / 2.0,
                    Self::Steering => (max * fraction - 0.5) * 180.0,
                    _ => max * fraction,
                };
                format!("{value} {unit}")
            })
            .collect()
    }

    pub fn get_time_into_lap(t: &SharedMemoryObjectOut, car_num: usize) -> f64 {
        t.telemetry.telemetry_info[car_num].m_elapsed_time
            - t.telemetry.telemetry_info[car_num].m_lap_start_et
    }

    pub fn get_distance_into_lap(t: &SharedMemoryObjectOut, car_num: usize) -> f64 {
        t.scoring.veh_scoring_info[car_num].m_lap_dist
    }

    pub fn normalize_distance_into_lap(t: &SharedMemoryObjectOut, v: f64) -> f64 {
        v / t.scoring.scoring_info.m_lap_dist
    }

    pub fn get_pos(t: &SharedMemoryObjectOut, car_num: usize) -> TelemVect3 {
        t.telemetry.telemetry_info[car_num].m_pos
    }
}

#[cfg(test)]
mod tests {
    use super::TelemetryValueType;

    #[test]
    fn all_is_in_discriminant_order() {
        for (i, t) in TelemetryValueType::ALL.iter().enumerate() {
            assert_eq!(*t as usize, i);
        }
    }
}
