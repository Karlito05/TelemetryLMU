#[cfg(not(target_os = "windows"))]
use memmap2::Mmap;
#[cfg(target_os = "windows")]
use windows_sys::Win32::Foundation::CloseHandle;
#[cfg(target_os = "windows")]
use windows_sys::Win32::System::Memory::{
    FILE_MAP_READ, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile,
};

//##################################################################################################
//#                                                                                                #
//#                            Struct and Enums definitions for the Shm                            #
//#                                                                                                #
//##################################################################################################
const MAX_PATH: usize = 260;

/// Path of the shared memory file published by SIMple Bridge on Linux.
#[cfg(not(target_os = "windows"))]
const LMU_SHM_PATH: &str = "/dev/shm/LMU_Data";
/// Name of the file mapping the game publishes on Windows.
#[cfg(target_os = "windows")]
const LMU_SHM_NAME: &str = "LMU_Data";

const SNAPSHOT_SIZE: usize = size_of::<SharedMemoryObjectOut>();

/// Read-only access to the game's shared memory.
///
/// Every field of [`SharedMemoryObjectOut`] is a plain integer, float or byte array, so any bit
/// pattern the game (or a torn read) leaves behind is a valid value.
#[derive(Debug)]
pub struct Interface {
    #[cfg(not(target_os = "windows"))]
    mmap: Mmap,
}

impl Interface {
    /// Connects to the game's shared memory, or returns `None` if it isn't available.
    #[cfg(not(target_os = "windows"))]
    pub fn open() -> Option<Self> {
        let file = match std::fs::File::open(LMU_SHM_PATH) {
            Ok(file) => file,
            Err(e) => {
                eprintln!("Could not open telemetry file: {e}");
                return None;
            }
        };

        let len = match file.metadata() {
            Ok(m) => m.len(),
            Err(e) => {
                eprintln!("Could not stat telemetry file: {e}");
                return None;
            }
        };

        if len < SNAPSHOT_SIZE as u64 {
            // writer hasn't pre-sized/written the file yet — don't mmap a short file
            return None;
        }

        // SAFETY: the file is only ever read through `snapshot`, which copies it out with a
        // plain byte copy. The writer modifying it concurrently can only produce torn values,
        // which are still valid for the all-POD `SharedMemoryObjectOut`.
        match unsafe { Mmap::map(&file) } {
            Ok(mmap) => Some(Self { mmap }),
            Err(e) => {
                eprintln!("Could not mmap telemetry file: {e}");
                None
            }
        }
    }

    /// Connects to the game's shared memory, or returns `None` if it isn't available.
    ///
    /// On Windows the mapping is reopened for every snapshot, so this only checks that the game
    /// is publishing it right now.
    #[cfg(target_os = "windows")]
    pub fn open() -> Option<Self> {
        Self::with_mapped_view(|_| ()).map(|()| Self {})
    }

    /// Copies the current state of the shared memory to the heap.
    #[cfg(not(target_os = "windows"))]
    pub fn snapshot(&self) -> Option<Box<SharedMemoryObjectOut>> {
        if self.mmap.len() < SNAPSHOT_SIZE {
            return None;
        }
        // SAFETY: the mapping is at least SNAPSHOT_SIZE bytes long (checked above).
        Some(unsafe { copy_snapshot(self.mmap.as_ptr()) })
    }

    /// Copies the current state of the shared memory to the heap.
    #[cfg(target_os = "windows")]
    pub fn snapshot(&self) -> Option<Box<SharedMemoryObjectOut>> {
        // SAFETY: `with_mapped_view` only calls us with a view of SNAPSHOT_SIZE readable bytes.
        Self::with_mapped_view(|view| unsafe { copy_snapshot(view) })
    }

    /// Opens the game's file mapping, maps SNAPSHOT_SIZE bytes of it, runs `f` on the view and
    /// releases both the view and the handle again.
    #[cfg(target_os = "windows")]
    fn with_mapped_view<T>(f: impl FnOnce(*const u8) -> T) -> Option<T> {
        let name_wide: Vec<u16> = LMU_SHM_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        // SAFETY: `name_wide` is NUL terminated, and every handle and view opened here is
        // closed before returning.
        unsafe {
            let mapping_handle = OpenFileMappingW(FILE_MAP_READ, 0, name_wide.as_ptr());
            if mapping_handle.is_null() {
                return None;
            }

            let mapped_view = MapViewOfFile(mapping_handle, FILE_MAP_READ, 0, 0, SNAPSHOT_SIZE);
            if mapped_view.Value.is_null() {
                CloseHandle(mapping_handle);
                return None;
            }

            let result = f(mapped_view.Value as *const u8);

            UnmapViewOfFile(mapped_view);
            CloseHandle(mapping_handle);

            Some(result)
        }
    }

    /// Names and slot indices of every driver in the session.
    pub fn get_drivers(&self) -> Vec<(String, i32)> {
        let Some(tel) = self.snapshot() else {
            return Vec::new();
        };

        tel.scoring
            .veh_scoring_info
            .iter()
            .enumerate()
            .map(|(i, driver)| (c_str_to_string(&driver.m_driver_name), i as i32))
            .filter(|(name, _)| !name.is_empty())
            .collect()
    }
}

/// Copies one `SharedMemoryObjectOut` from `src` straight into a heap allocation, so the
/// ~320 KB struct never passes through the stack.
///
/// # Safety
/// `src` must be valid for reads of `SNAPSHOT_SIZE` bytes.
unsafe fn copy_snapshot(src: *const u8) -> Box<SharedMemoryObjectOut> {
    let mut snapshot = Box::<SharedMemoryObjectOut>::new_uninit();
    // SAFETY: the caller guarantees `src` is readable for SNAPSHOT_SIZE bytes, the destination
    // is a fresh allocation of exactly that size, and every bit pattern is a valid
    // `SharedMemoryObjectOut` because it only contains integers, floats and byte arrays.
    unsafe {
        std::ptr::copy_nonoverlapping(src, snapshot.as_mut_ptr().cast::<u8>(), SNAPSHOT_SIZE);
        snapshot.assume_init()
    }
}

/// Converts a NUL-terminated C `char` buffer to a `String`, replacing invalid UTF-8.
pub fn c_str_to_string(buf: &[i8]) -> String {
    let bytes: Vec<u8> = buf
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as u8)
        .collect();

    String::from_utf8_lossy(&bytes).into_owned()
}

#[repr(u32)]
#[allow(dead_code)]
pub enum SharedMemoryEvent {
    Enter = 0,
    Exit,
    Startup,
    Shutdown,
    Load,
    Unload,
    StartSession,
    EndSession,
    EnterRealtime,
    ExitRealtime,
    UpdateScoring,
    UpdateTelemetry,
    InitApplication,
    UninitApplication,
    SetEnvironment,
    Ffb,
    Max,
}

/// Everything the game publishes in its `LMU_Data` mapping.
#[repr(C, packed(4))]
#[derive(PartialEq, Clone, Copy, Debug)]
pub struct SharedMemoryObjectOut {
    pub generic: SharedMemoryGeneric,
    pub paths: SharedMemoryPathData,
    pub scoring: SharedMemoryScoringData,
    pub telemetry: SharedMemoryTelemtryData,
}

#[repr(C, packed(4))]
#[derive(PartialEq, Clone, Copy, Debug)]
pub struct SharedMemoryGeneric {
    /// Events raised since the last update, one slot per [`SharedMemoryEvent`].
    ///
    /// In the C++ API this is declared as `SharedMemoryEvent events[SME_MAX]`. Reading raw
    /// bytes into a Rust enum is UB if the discriminant isn't valid, so it is kept as `u32`.
    pub events: [u32; SharedMemoryEvent::Max as usize],
    pub game_version: i32,
    /// Force feedback torque the game is sending to the wheel.
    pub ffb_torque: f32,
    pub app_info: ApplicationStateV01,
}

/// Folders the game uses, as NUL-terminated strings.
#[repr(C, packed(4))]
#[derive(PartialEq, Clone, Copy, Debug)]
pub struct SharedMemoryPathData {
    pub user_data: [i8; MAX_PATH],
    pub custom_variables: [i8; MAX_PATH],
    pub steward_results: [i8; MAX_PATH],
    pub player_profile: [i8; MAX_PATH],
    pub plugins_folder: [i8; MAX_PATH],
}

#[repr(C, packed(4))]
#[derive(PartialEq, Clone, Copy, Debug)]
pub struct SharedMemoryTelemtryData {
    /// How many entries of `telemetry_info` are filled in.
    pub active_vehicles: u8,
    /// Index into `telemetry_info` of the player's car.
    pub player_vehicle_idx: u8,
    /// C++ `bool`: whether the player currently has a car (and `player_vehicle_idx` is valid).
    pub player_has_vehicle: u8,
    pub telemetry_info: [TelemInfoV01; 104],
}

#[repr(C, packed(4))]
#[derive(PartialEq, Clone, Copy, Debug)]
pub struct SharedMemoryScoringData {
    pub scoring_info: ScoringInfoV01,
    /// Length of `scoring_stream`. In C++ this is a `size_t` after 4 bytes of padding; kept as
    /// raw bytes (matching the working Python/ctypes mapping) to avoid ABI mismatches.
    pub scoring_stream_size: [u8; 12],
    /// One entry per car; only the first `scoring_info.m_num_vehicles` are valid.
    pub veh_scoring_info: [VehicleScoringInfoV01; 104],
    /// Newline-separated results text added since the last scoring update.
    pub scoring_stream: [i8; 65536],
}

/// State of the game window and its menus.
#[repr(C, packed(4))]
#[derive(PartialEq, Clone, Copy, Debug)]
pub struct ApplicationStateV01 {
    /// Window handle (`HWND`) of the game, meaningful only inside the game's process.
    pub m_app_window: u64,
    /// Screen width in pixels.
    pub m_width: u32,
    /// Screen height in pixels.
    pub m_height: u32,
    /// Display refresh rate in Hz.
    pub m_refresh_rate: u32,
    /// Non-zero when the game runs in a window rather than full screen.
    pub m_windowed: u32,
    /// Where the player is: 0 = main menu, 1 = loading a track, 2 = monitor (garage), 3 = driving.
    pub m_options_location: u8,
    /// Name of the menu page that is open.
    pub m_options_page: [i8; 31],
    /// Reserved by the game for future fields.
    pub m_expansion: [u8; 204],
}

/// A 3D vector of doubles; also used for the rows of an orientation matrix.
#[repr(C, packed(4))]
#[derive(PartialEq, Clone, Copy, Debug, serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
pub struct TelemVect3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// Telemetry of one car, updated at physics rate.
///
/// Coordinates: the world is left-handed with +y up. In the car's local frame +x points out of
/// the driver's left side, +y out of the roof and +z out of the back. Positive rotation about
/// +x pitches the nose up, about +y yaws right and about +z rolls right. To convert to ISO
/// vehicle axes (+x forward, +y right, +z up, right-handed), flip the signs of rotations and
/// torques as well as of the swapped axes.
#[repr(C, packed(4))]
#[derive(PartialEq, Clone, Copy, Debug)]
pub struct TelemInfoV01 {
    // ── Time ──
    /// Slot ID of the car. In multiplayer a slot can be reused after its driver leaves.
    pub m_id: i32,
    /// Seconds since the previous telemetry update.
    pub m_delta_time: f64,
    /// Session time in seconds.
    pub m_elapsed_time: f64,
    /// Lap the car is currently on.
    pub m_lap_number: i32,
    /// Session time at which the current lap began.
    pub m_lap_start_et: f64,
    /// Vehicle name, NUL-terminated.
    pub m_vehicle_name: [i8; 64],
    /// Track name, NUL-terminated.
    pub m_track_name: [i8; 64],

    // ── Position and derivatives ──
    /// World position in metres.
    pub m_pos: TelemVect3,
    /// Velocity in m/s, in local car coordinates.
    pub m_local_vel: TelemVect3,
    /// Acceleration in m/s², in local car coordinates.
    pub m_local_accel: TelemVect3,

    // ── Orientation and derivatives ──
    /// Rows of the orientation matrix. The dot product of a local vector with row 0, 1 or 2
    /// gives its world X, Y or Z component.
    pub m_ori: [TelemVect3; 3],
    /// Angular velocity in rad/s, in local car coordinates.
    pub m_local_rot: TelemVect3,
    /// Angular acceleration in rad/s², in local car coordinates.
    pub m_local_rot_accel: TelemVect3,

    // ── Vehicle status ──
    /// -1 = reverse, 0 = neutral, 1 and up = forward gears.
    pub m_gear: i32,
    pub m_engine_rpm: f64,
    /// Engine coolant temperature in °C.
    pub m_engine_water_temp: f64,
    /// Engine oil temperature in °C.
    pub m_engine_oil_temp: f64,
    pub m_clutch_rpm: f64,

    // ── Driver input, as the driver applies it ──
    /// 0.0 to 1.0.
    pub m_unfiltered_throttle: f64,
    /// 0.0 to 1.0.
    pub m_unfiltered_brake: f64,
    /// -1.0 (full left) to 1.0 (full right).
    pub m_unfiltered_steering: f64,
    /// 0.0 to 1.0.
    pub m_unfiltered_clutch: f64,

    // ── Driver input after the car's aids and limiters (TC, rev/speed limiting, auto-clutch…) ──
    /// 0.0 to 1.0.
    pub m_filtered_throttle: f64,
    /// 0.0 to 1.0.
    pub m_filtered_brake: f64,
    /// -1.0 (full left) to 1.0 (full right).
    pub m_filtered_steering: f64,
    /// 0.0 to 1.0.
    pub m_filtered_clutch: f64,

    // ── Misc ──
    /// Torque around the steering shaft (the basis for force feedback).
    pub m_steering_shaft_torque: f64,
    /// Deflection of the front third spring.
    pub m_front_3rd_deflection: f64,
    /// Deflection of the rear third spring.
    pub m_rear_3rd_deflection: f64,

    // ── Aerodynamics ──
    pub m_front_wing_height: f64,
    pub m_front_ride_height: f64,
    pub m_rear_ride_height: f64,
    pub m_drag: f64,
    pub m_front_downforce: f64,
    pub m_rear_downforce: f64,

    // ── State and damage ──
    /// Fuel in the tank, in litres.
    pub m_fuel: f64,
    /// Rev limit.
    pub m_engine_max_rpm: f64,
    /// Number of pit stops planned.
    pub m_scheduled_stops: u8,
    /// C++ `bool`: the overheating warning is showing.
    pub m_overheating: u8,
    /// C++ `bool`: some part other than a wheel has come off.
    pub m_detached: u8,
    /// C++ `bool`: headlights are on.
    pub m_headlights: u8,
    /// Damage at 8 points around the body: 0 = none, 1 = some, 2 = more.
    pub m_dent_severity: [u8; 8],
    /// Session time of the last impact.
    pub m_last_impact_et: f64,
    /// Strength of the last impact.
    pub m_last_impact_magnitude: f64,
    /// Where the last impact happened.
    pub m_last_impact_pos: TelemVect3,

    // ── Expanded ──
    /// Engine torque, including any added (hybrid) torque.
    pub m_engine_torque: f64,
    /// Zero-based sector; the sign bit is set while in the pit lane (e.g. 0x80000002 when
    /// entering the pits from sector 3).
    pub m_current_sector: i32,
    /// Speed limiter is on.
    pub m_speed_limiter: u8,
    /// Number of forward gears.
    pub m_max_gears: u8,
    /// Front tyre compound, as an index within the tyre brand.
    pub m_front_tire_compound_index: u8,
    /// Rear tyre compound, as an index within the tyre brand.
    pub m_rear_tire_compound_index: u8,
    /// Fuel tank capacity in litres.
    pub m_fuel_capacity: f64,
    /// Front flap is open.
    pub m_front_flap_activated: u8,
    /// Rear flap (DRS) is open.
    pub m_rear_flap_activated: u8,
    /// 0 = not allowed, 1 = conditions met but not allowed yet, 2 = allowed.
    pub m_rear_flap_legal_status: u8,
    /// 0 = off, 1 = ignition, 2 = ignition and starter.
    pub m_ignition_starter: u8,

    /// Front tyre compound name, NUL-terminated.
    pub m_front_tire_compound_name: [u8; 18],
    /// Rear tyre compound name, NUL-terminated.
    pub m_rear_tire_compound_name: [u8; 18],

    /// The car has a speed limiter.
    pub m_speed_limiter_available: u8,
    /// Hard anti-stall has kicked in.
    pub m_anti_stall_activated: u8,
    pub m_unused: [u8; 2],
    /// Rotation range of the steering wheel shown in the cockpit.
    pub m_visual_steering_wheel_range: f32,

    /// Fraction of braking on the rear axle.
    pub m_rear_brake_bias: f64,
    /// Turbo boost pressure, when the car has one.
    pub m_turbo_boost_pressure: f64,
    /// Offset from the static centre of gravity to the centre of the 3D model.
    pub m_physics_to_graphics_offset: [f32; 3],
    /// Rotation range of the physical steering wheel.
    pub m_physical_steering_wheel_range: f32,

    /// Time delta to the best lap.
    pub m_delta_best: f64,

    /// Battery charge, 0.0 to 1.0.
    pub m_battery_charge_fraction: f64,

    // ── Electric boost motor ──
    /// Motor torque; negative while regenerating.
    pub m_electric_boost_motor_torque: f64,
    pub m_electric_boost_motor_rpm: f64,
    pub m_electric_boost_motor_temperature: f64,
    /// Temperature of the motor's cooling water, or 0 if it has none.
    pub m_electric_boost_water_temperature: f64,
    /// 0 = unavailable, 1 = inactive, 2 = propulsion, 3 = regeneration.
    pub m_electric_boost_motor_state: u8,

    /// C++ `bool`: the current lap no longer counts.
    pub m_lap_invalidated: u8,
    /// C++ `bool`: ABS is intervening.
    pub m_abs_active: u8,
    /// C++ `bool`: traction control is intervening.
    pub m_tc_active: u8,
    /// C++ `bool`: speed limiter is engaged.
    pub m_speed_limiter_active: u8,
    pub m_wiper_state: u8,
    // Driver-adjustable settings, each with the highest value it can take.
    pub m_tc: u8,
    pub m_tc_max: u8,
    pub m_tc_slip: u8,
    pub m_tc_slip_max: u8,
    pub m_tc_cut: u8,
    pub m_tc_cut_max: u8,
    pub m_abs: u8,
    pub m_abs_max: u8,
    pub m_motor_map: u8,
    pub m_motor_map_max: u8,
    pub m_migration: u8,
    pub m_migration_max: u8,
    pub m_front_anti_sway: u8,
    pub m_front_anti_sway_max: u8,
    pub m_rear_anti_sway: u8,
    pub m_rear_anti_sway_max: u8,
    pub m_lift_and_coast_progress: u8,
    /// Track limit points in steps: points × `ScoringInfoV01::m_track_limits_steps_per_point`.
    pub m_track_limits_steps: u8,
    /// Regeneration power in kW.
    pub m_regen: f32,
    /// Battery state of charge.
    pub m_so_cl: f32,
    pub m_virtual_energy: f32,
    pub m_time_gap_car_ahead: f32,
    pub m_time_gap_car_behind: f32,
    pub m_time_gap_place_ahead: f32,
    pub m_time_gap_place_behind: f32,
    /// Car model name, NUL-terminated.
    pub m_vehicle_model: [u8; 30],
    /// An [`IPVehicleClass`], kept raw: unknown values would be UB in a Rust enum.
    pub m_vehicle_class: u8,
    /// An [`IPVehicleChampionship`], kept raw for the same reason.
    pub m_vehicle_championship: u8,

    /// Reserved by the game for future fields.
    pub m_expansion: [u8; 20],

    /// Front left, front right, rear left, rear right.
    pub m_wheel: [TelemWheelV01; 4],
}

/// Telemetry of one wheel and tyre.
#[repr(C, packed(4))]
#[derive(PartialEq, Clone, Copy, Debug)]
pub struct TelemWheelV01 {
    /// Suspension deflection in metres.
    pub m_suspension_deflection: f64,
    /// Ride height in metres.
    pub m_ride_height: f64,
    /// Pushrod load in newtons.
    pub m_susp_force: f64,
    /// Brake temperature in °C.
    pub m_brake_temp: f64,
    /// Brake pressure, for now as 0.0 to 1.0 from pedal input and brake balance (planned to
    /// become kPa).
    pub m_brake_pressure: f64,

    /// Wheel speed in rad/s.
    pub m_rotation: f64,
    /// Sideways speed of the contact patch.
    pub m_lateral_patch_vel: f64,
    /// Forward speed of the contact patch.
    pub m_longitudinal_patch_vel: f64,
    /// Sideways speed of the ground under the contact patch.
    pub m_lateral_ground_vel: f64,
    /// Forward speed of the ground under the contact patch.
    pub m_longitudinal_ground_vel: f64,
    /// Camber in radians; positive leans the top outwards (left on left wheels, right on right).
    pub m_camber: f64,
    /// Lateral force in newtons.
    pub m_lateral_force: f64,
    /// Longitudinal force in newtons.
    pub m_longitudinal_force: f64,
    /// Load on the tyre in newtons.
    pub m_tire_load: f64,

    /// Roughly the fraction of the contact patch that is sliding.
    pub m_grip_fract: f64,
    /// Tyre pressure in kPa.
    pub m_pressure: f64,
    /// Tread temperature in kelvin across the tyre: left, centre, right (not inside/outside).
    pub m_temperature: [f64; 3],
    /// Wear, 0.0 to 1.0 of the maximum. Not directly proportional to grip loss.
    pub m_wear: f64,
    /// Material prefix of the surface under the tyre, from the track's TDF file.
    pub m_terrain_name: [i8; 16],
    /// 0 = dry, 1 = wet, 2 = grass, 3 = dirt, 4 = gravel, 5 = rumble strip, 6 = special.
    pub m_surface_type: u8,
    /// C++ `bool`: the tyre is flat.
    pub m_flat: u8,
    /// C++ `bool`: the wheel has come off.
    pub m_detached: u8,
    /// Tyre radius in centimetres.
    pub m_static_undeflected_radius: u8,

    /// How far the tyre is compressed from its speed-dependent radius.
    pub m_vertical_tire_deflection: f64,
    /// Height of the wheel relative to the car.
    pub m_wheel_y_location: f64,
    /// Toe angle relative to the car.
    pub m_toe: f64,

    /// Approximate carcass temperature in kelvin.
    pub m_tire_carcass_temperature: f64,
    /// Approximate temperature of the innermost rubber layer in kelvin: left, centre, right.
    pub m_tire_inner_layer_temperature: [f64; 3],

    /// Optimal temperature of the fitted compound.
    pub m_optimal_temp: f32,
    pub m_compound_index: u8,
    pub m_compound_type: u8,
    /// Reserved by the game for future fields.
    pub m_expansion: [u8; 18],
}

/// Standings and timing of one car, updated at scoring rate (a few times a second).
#[repr(C, packed(4))]
#[derive(PartialEq, Clone, Copy, Debug)]
pub struct VehicleScoringInfoV01 {
    /// Slot ID; matches `TelemInfoV01::m_id`. Can be reused in multiplayer.
    pub m_id: i32,
    pub m_driver_name: [i8; 32],
    pub m_vehicle_name: [i8; 64],
    /// Laps completed.
    pub m_total_laps: i16,
    /// 0 = sector 3, 1 = sector 1, 2 = sector 2.
    pub m_sector: i8,
    /// 0 = none, 1 = finished, 2 = DNF, 3 = disqualified.
    pub m_finish_status: i8,
    /// Distance travelled around the current lap.
    pub m_lap_dist: f64,
    /// Sideways position relative to a very rough track centre line.
    pub m_path_lateral: f64,
    /// Distance of the track edge from that centre line, on the car's side.
    pub m_track_edge: f64,

    /// Best sector 1 time.
    pub m_best_sector1: f64,
    /// Best sector 2 time, cumulative (includes sector 1).
    pub m_best_sector2: f64,
    pub m_best_lap_time: f64,
    /// Sector 1 time of the last lap.
    pub m_last_sector1: f64,
    /// Sector 2 time of the last lap, cumulative.
    pub m_last_sector2: f64,
    pub m_last_lap_time: f64,
    /// Sector 1 time of the current lap, if set.
    pub m_cur_sector1: f64,
    /// Sector 2 time of the current lap, cumulative, if set. There is no current lap time:
    /// it becomes `m_last_lap_time` as soon as the lap ends.
    pub m_cur_sector2: f64,

    pub m_num_pitstops: i16,
    /// Penalties still to be served.
    pub m_num_penalties: i16,
    /// C++ `bool`: this is the player's car.
    pub m_is_player: u8,

    /// Who drives: -1 = nobody, 0 = local player, 1 = local AI, 2 = remote, 3 = replay.
    pub m_control: i8,
    /// C++ `bool`: between pit entry and pit exit (unreliable for remote cars).
    pub m_in_pits: u8,
    /// 1-based race position.
    pub m_place: u8,
    pub m_vehicle_class: [i8; 32],

    // ── Gaps ──
    /// Time behind the car one place ahead.
    pub m_time_behind_next: f64,
    /// Laps behind the car one place ahead.
    pub m_laps_behind_next: i32,
    pub m_time_behind_leader: f64,
    pub m_laps_behind_leader: i32,
    /// Session time at which the current lap began.
    pub m_lap_start_et: f64,

    // ── Position and derivatives (see `TelemInfoV01` for the axes) ──
    pub m_pos: TelemVect3,
    pub m_local_vel: TelemVect3,
    pub m_local_accel: TelemVect3,

    // ── Orientation and derivatives ──
    pub m_ori: [TelemVect3; 3],
    pub m_local_rot: TelemVect3,
    pub m_local_rot_accel: TelemVect3,

    pub m_headlights: u8,
    /// 0 = none, 1 = requested, 2 = entering, 3 = stopped, 4 = exiting.
    pub m_pit_state: u8,
    /// Whether the server scores this car (may be off in qualifying or race heats).
    pub m_server_scored: u8,
    /// Game phase for this car (see `ScoringInfoV01::m_game_phase`), plus 9 = after formation,
    /// 10 = under yellow, 11 = under blue (unused).
    pub m_individual_phase: u8,

    /// 1-based qualifying position, -1 if not set.
    pub m_qualification: i32,

    /// Estimated time into the current lap.
    pub m_time_into_lap: f64,
    /// Estimated lap time used to compute the gaps and `m_time_into_lap`.
    pub m_estimated_lap_time: f64,

    /// Pit group; the team name unless a pit box is shared.
    pub m_pit_group: [i8; 24],
    /// Flag shown to the car; currently only 0 = green or 6 = blue.
    pub m_flag: u8,
    /// C++ `bool`: the car has taken the full-course yellow at the start/finish line.
    pub m_under_yellow: u8,
    /// 0 = lap and time don't count, 1 = lap counts but not time, 2 = both count.
    pub m_count_lap_flag: u8,
    /// C++ `bool`: the car seems to be in its own garage stall.
    pub m_in_garage_stall: u8,

    /// Encoded upgrades.
    pub m_upgrade_pack: [u8; 16],
    /// Lap distance at which the car's pit box is.
    pub m_pit_lap_dist: f32,

    /// Sector 1 time of the best lap (not necessarily the best sector 1).
    pub m_best_lap_sector1: f32,
    /// Sector 2 time of the best lap (not necessarily the best sector 2).
    pub m_best_lap_sector2: f32,

    /// Steam ID of the current driver, if any.
    pub m_steam_id: u64,

    /// File name of the `.veh` file that identifies the car.
    pub m_veh_filename: [i8; 32],

    pub m_attack_mode: i16,

    /// Fuel or battery left: 0x00 = 0 %, 0xFF = 100 %.
    pub m_fuel_fraction: u8,

    /// C++ `bool`: rear flap (DRS) is open.
    pub m_drs_state: u8,

    /// Reserved by the game for future fields.
    pub m_expansion: [u8; 4],
}

/// Session-wide scoring, updated at scoring rate.
#[repr(C, packed(4))]
#[derive(PartialEq, Clone, Copy, Debug)]
pub struct ScoringInfoV01 {
    pub m_track_name: [i8; 64],
    /// 0 = test day, 1–4 = practice, 5–8 = qualifying, 9 = warm-up, 10–13 = race.
    pub m_session: i32,
    /// Current session time.
    pub m_current_et: f64,
    /// Session time at which the session ends.
    pub m_end_et: f64,
    /// Maximum number of laps.
    pub m_max_laps: i32,
    /// Length of a lap.
    pub m_lap_dist: f64,
    /// Pointer in the game's process; not valid here. Read `SharedMemoryScoringData::scoring_stream`.
    pub m_results_stream: [u8; 8],

    /// Number of cars in the session (valid entries of `veh_scoring_info`).
    pub m_num_vehicles: i32,

    /// 0 = before the session, 1 = reconnaissance laps, 2 = grid walk, 3 = formation lap,
    /// 4 = start light countdown, 5 = green flag, 6 = full-course yellow / safety car,
    /// 7 = session stopped, 8 = session over, 9 = paused.
    /// Phases 1–4 only happen in races.
    pub m_game_phase: u8,
    /// Full-course yellow state: -1 = invalid, 0 = none, 1 = pending, 2 = pits closed,
    /// 3 = pit lead lap, 4 = pits open, 5 = last lap, 6 = resume, 7 = race halt (unused).
    pub m_yellow_flag_state: i8,
    /// Whether there are local yellows in each sector. Which index is the first sector is
    /// not documented; check before relying on it.
    pub m_sector_flag: [i8; 3],
    /// Current frame of the start lights (count depends on the track).
    pub m_start_light: u8,
    /// Number of red lights in the start sequence.
    pub m_num_red_lights: u8,
    /// C++ `bool`: the player is driving rather than in the monitor (garage) screen.
    pub m_in_realtime: u8,
    /// Player name, including a multiplayer override if any.
    pub m_player_name: [i8; 32],
    /// Player file name, possibly encoded to be a valid file name.
    pub m_plr_file_name: [i8; 64],

    // ── Weather ──
    /// Cloud darkness, 0.0 to 1.0.
    pub m_dark_cloud: f64,
    /// Rain intensity, 0.0 to 1.0.
    pub m_raining: f64,
    /// Air temperature in °C.
    pub m_ambient_temp: f64,
    /// Track temperature in °C.
    pub m_track_temp: f64,
    /// Wind speed.
    pub m_wind: TelemVect3,
    /// Driest point on the racing line, 0.0 to 1.0.
    pub m_min_path_wetness: f64,
    /// Wettest point on the racing line, 0.0 to 1.0.
    pub m_max_path_wetness: f64,

    // ── Multiplayer ──
    /// 1 = server, 2 = client, 3 = both.
    pub m_game_mode: u8,
    /// C++ `bool`: the server needs a password.
    pub m_is_password_protected: u8,
    pub m_server_port: u16,
    /// Public IPv4 address of the server.
    pub m_server_public_ip: u32,
    /// Most cars the session can hold.
    pub m_max_players: i32,
    pub m_server_name: [i8; 32],
    /// Start time of the event, in seconds since midnight.
    pub m_start_et: f32,

    /// Average wetness on the racing line, 0.0 to 1.0.
    pub m_avg_path_wetness: f64,
    pub m_session_time_remaining: f32,
    pub m_time_of_day: f32,
    /// C++ `bool`: the session enforces a fixed setup.
    pub m_is_fixed_setup: u8,
    pub m_track_grip_level: u8,
    pub m_cloud_coverage: u8,
    /// Track limit steps that add up to one penalty.
    pub m_track_limits_steps_per_penalty: u8,
    /// Track limit steps that add up to one point.
    pub m_track_limits_steps_per_point: u8,

    /// Reserved by the game for future fields.
    pub m_expansion: [u8; 187],

    /// Pointer in the game's process; not valid here. Read `SharedMemoryScoringData::veh_scoring_info`.
    pub m_vehicle: [u8; 8],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    pub fn sizes_match_python_mapping() {
        // Values printed by `python3 -c 'import ctypes; ... ctypes.sizeof(...)'`
        // in `pyLMUSharedMemory/lmu_data.py`.
        assert_eq!(size_of::<SharedMemoryGeneric>(), 332);
        assert_eq!(size_of::<ScoringInfoV01>(), 548);
        assert_eq!(size_of::<SharedMemoryScoringData>(), 126_832);
        assert_eq!(size_of::<SharedMemoryTelemtryData>(), 196_356);
        assert_eq!(size_of::<SharedMemoryObjectOut>(), 324_820);
        assert_eq!(size_of::<TelemWheelV01>(), 260);
        assert_eq!(size_of::<VehicleScoringInfoV01>(), 584);
    }

    #[test]
    pub fn new_fields_sit_where_the_sdk_puts_them() {
        // Offsets from the 2025-12 SDK headers (pack 4): the new fields were carved out of the
        // old expansion arrays, so the surrounding layout must not have moved.
        assert_eq!(std::mem::offset_of!(TelemWheelV01, m_optimal_temp), 236);
        assert_eq!(std::mem::offset_of!(TelemWheelV01, m_expansion), 242);
        assert_eq!(std::mem::offset_of!(ScoringInfoV01, m_session_time_remaining), 340);
        assert_eq!(std::mem::offset_of!(ScoringInfoV01, m_expansion), 353);
        assert_eq!(std::mem::offset_of!(ScoringInfoV01, m_vehicle), 540);
    }
}

#[repr(u8)]
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IPVehicleClass {
    Hypercar = 0x00,
    Lmp2Elms = 0x02,
    Lmp2 = 0x03,
    Lmp3 = 0x04,
    Gte = 0x05,
    Gt3 = 0x06,
    Innovative = 0x07,
    PaceCar = 0x08,
    #[default]
    Unknown = 0xFF,
}

impl IPVehicleClass {
    /// Maps the raw byte from shared memory to a class; anything unrecognised is `Unknown`.
    pub fn from_raw(value: u8) -> Self {
        match value {
            0x00 => Self::Hypercar,
            0x02 => Self::Lmp2Elms,
            0x03 => Self::Lmp2,
            0x04 => Self::Lmp3,
            0x05 => Self::Gte,
            0x06 => Self::Gt3,
            0x07 => Self::Innovative,
            0x08 => Self::PaceCar,
            _ => Self::Unknown,
        }
    }
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(unused)]
pub enum IPVehicleChampionship {
    Wec2023 = 0x00,
    Wec2024 = 0x01,
    Wec2025 = 0x02,
    Wec2026 = 0x03,

    Elms2025 = 0x10,
    Elms2026 = 0x11,

    Unknown = 0xFF,
}
