use crate::{
    pages::car_info::car_info_main::{CarInfo, FuelInfo, Inputs, TireInfo},
    providers::telemetry_provider::interface::{
        IPVehicleClass, SharedMemoryObjectOut, c_str_to_string,
    },
};

pub(super) struct StaleDriverInfo {
    pub(super) name: String,
    pub(super) car: String,
    pub(super) car_class: IPVehicleClass,
    pub(super) index: usize,
}

pub(super) struct DynDriverInfo {
    pub(super) tires: [TireInfo; 4],
    pub(super) fuel: FuelInfo,
    pub(super) inputs: Inputs,
}

impl CarInfo {
    pub(super) fn get_stale_driver_info(
        &self,
        telemetry: &SharedMemoryObjectOut,
    ) -> Option<StaleDriverInfo> {
        let in_game_name = self.settings_provider.in_game_name.read().unwrap();

        let (index, driver) =
            telemetry
                .scoring
                .veh_scoring_info
                .iter()
                .enumerate()
                .find(|(_, car)| {
                    let name = c_str_to_string(&car.m_driver_name);
                    !name.is_empty() && name == *in_game_name
                })?;

        Some(StaleDriverInfo {
            name: c_str_to_string(&driver.m_driver_name),
            car: c_str_to_string(&driver.m_vehicle_name),
            car_class: IPVehicleClass::from_raw(
                telemetry.telemetry.telemetry_info[index].m_vehicle_class,
            ),
            index,
        })
    }

    pub(super) fn get_dyn_driver_info(&self, telemetry: &SharedMemoryObjectOut) -> DynDriverInfo {
        const KELVIN_OFFSET: f64 = 273.15;
        let info = &telemetry.telemetry.telemetry_info[self.driver_index];
        // Copy out of the packed struct instead of borrowing its (unaligned) fields.
        let wheels = info.m_wheel;

        let tires = wheels.map(|wheel| {
            let inner_temps = wheel.m_tire_inner_layer_temperature;
            let outer_temps = wheel.m_temperature;
            TireInfo {
                health_percent: wheel.m_wear as f32,
                inside_temp: (inner_temps.iter().sum::<f64>() / 3.0 - KELVIN_OFFSET) as f32,
                outside_temp: (outer_temps.iter().sum::<f64>() / 3.0 - KELVIN_OFFSET) as f32,
                brake_temp: (wheel.m_brake_temp - KELVIN_OFFSET) as f32,
            }
        });

        let fuel = FuelInfo {
            fuel_percent: if info.m_fuel_capacity > 0.0 {
                (info.m_fuel / info.m_fuel_capacity) as f32
            } else {
                0.0
            },
            fuel_liters: info.m_fuel as f32,
            virt_eng_percent: info.m_virtual_energy,
        };

        let inputs = Inputs {
            throttle: info.m_unfiltered_throttle as f32,
            brake: info.m_unfiltered_brake as f32,
            steering: info.m_unfiltered_steering as f32,
        };

        DynDriverInfo {
            tires,
            fuel,
            inputs,
        }
    }

    pub(super) fn update(&mut self) {
        let Some(telemetry) = self
            .telemetry_provider
            .as_ref()
            .as_ref()
            .and_then(|provider| provider.snapshot())
        else {
            return;
        };

        if self.name.is_empty()
            && let Some(info) = self.get_stale_driver_info(&telemetry)
        {
            self.name = info.name;
            self.car = info.car;
            self.car_class = info.car_class;
            self.driver_index = info.index;
        }

        if !self.name.is_empty() {
            let dyn_driver_info = self.get_dyn_driver_info(&telemetry);
            self.tires = dyn_driver_info.tires;
            self.fuel_info = dyn_driver_info.fuel;
            self.inputs = dyn_driver_info.inputs;
        }
    }
}
