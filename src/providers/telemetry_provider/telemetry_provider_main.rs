use std::{
    fs,
    io::{BufWriter, Write},
    mem,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use chrono::Local;

use crate::providers::{
    settings_provider::SettingsProvider,
    telemetry_provider::{
        interface::{
            IPVehicleClass, Interface, SharedMemoryObjectOut, TelemVect3, c_str_to_string,
        },
        telemetry_value_type::TelemetryValueType,
    },
};

/// Number of vehicle slots in the shared memory.
pub const MAX_CARS: usize = 104;

/// How often the shared memory is sampled (~60 Hz).
const POLL_INTERVAL: Duration = Duration::from_millis(16);

/// How long to wait after a lap ends before the game has published its lap time.
const LAPTIME_SETTLE_DELAY: Duration = Duration::from_millis(100);

pub type Laps = Arc<Mutex<[Lap; MAX_CARS]>>;

#[derive(Debug)]
pub struct Telemetry {
    pub cur_lap: Laps,
    pub best_lap: Laps,
    interface: Arc<Interface>,
    running: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

#[derive(Default, Clone, Debug)]
pub struct Lap {
    pub datapoints: [Vec<f32>; TelemetryValueType::COUNT],
    pub distances: Vec<f32>,
    pub positions: Vec<TelemVect3>,
    pub times: Vec<f32>,
    pub laptime: Option<f32>,
}

/// One sample of a single car.
struct Sample {
    values: [f64; TelemetryValueType::COUNT],
    distance: f64,
    position: TelemVect3,
    time: f64,
}

impl Sample {
    fn read(t: &SharedMemoryObjectOut, car: usize) -> Self {
        Self {
            values: TelemetryValueType::ALL.map(|value_type| value_type.get_value(t, car)),
            distance: TelemetryValueType::get_distance_into_lap(t, car),
            position: TelemetryValueType::get_pos(t, car),
            time: TelemetryValueType::get_time_into_lap(t, car),
        }
    }
}

impl Lap {
    /// Cap on samples kept per lap: 6 minutes at ~60 Hz.
    const MAX_SAMPLES: usize = 21_600;
    /// Samples dropped at once when the cap is reached, so the buffers are shifted once every
    /// ~10 s instead of on every sample.
    const TRIM_CHUNK: usize = 600;

    fn push_sample(&mut self, sample: &Sample) {
        if self.distances.len() >= Self::MAX_SAMPLES {
            // All buffers are pushed in lockstep, so they have the same length.
            let n = Self::TRIM_CHUNK;
            for values in &mut self.datapoints {
                values.drain(..n);
            }
            self.distances.drain(..n);
            self.positions.drain(..n);
            self.times.drain(..n);
        }

        for (values, value) in self.datapoints.iter_mut().zip(sample.values) {
            values.push(value as f32);
        }
        self.distances.push(sample.distance as f32);
        self.positions.push(sample.position);
        self.times.push(sample.time as f32);
    }
}

impl Telemetry {
    /// Connects to the game and starts sampling it on a background thread.
    pub fn new(settings_provider: Arc<SettingsProvider>) -> Result<Self, String> {
        let interface = Arc::new(
            Interface::open().ok_or("Could not start telemetry. Check if the game is running!")?,
        );

        let cur_lap: Laps = Arc::new(Mutex::new(std::array::from_fn(|_| Lap::default())));
        let best_lap: Laps = Arc::new(Mutex::new(std::array::from_fn(|_| Lap::default())));
        let running = Arc::new(AtomicBool::new(true));

        let poller = Poller {
            interface: Arc::clone(&interface),
            settings_provider,
            cur_lap: Arc::clone(&cur_lap),
            best_lap: Arc::clone(&best_lap),
            lap_numbers: [0; MAX_CARS],
        };
        let thread_running = Arc::clone(&running);

        let handle = thread::Builder::new()
            .name("telemetry-poller".to_owned())
            .spawn(move || poller.run(&thread_running))
            .map_err(|e| format!("Could not start the telemetry thread: {e}"))?;

        Ok(Self {
            cur_lap,
            best_lap,
            interface,
            running,
            handle: Some(handle),
        })
    }

    pub fn get_drivers(&self) -> Vec<(String, i32)> {
        self.interface.get_drivers()
    }

    /// A copy of the current shared memory, or `None` if the game stopped publishing it.
    pub fn snapshot(&self) -> Option<Box<SharedMemoryObjectOut>> {
        self.interface.snapshot()
    }
}

impl Drop for Telemetry {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// State owned by the background sampling thread.
struct Poller {
    interface: Arc<Interface>,
    settings_provider: Arc<SettingsProvider>,
    cur_lap: Laps,
    best_lap: Laps,
    /// Last lap number seen for each car.
    lap_numbers: [i32; MAX_CARS],
}

impl Poller {
    fn run(mut self, running: &AtomicBool) {
        while running.load(Ordering::Relaxed) {
            // The game may have closed; keep polling so we pick it up again when it returns.
            if let Some(snapshot) = self.interface.snapshot() {
                self.tick(&snapshot);
            }
            thread::sleep(POLL_INTERVAL);
        }
    }

    fn tick(&mut self, snapshot: &SharedMemoryObjectOut) {
        let mut cur_lap = self.cur_lap.lock().unwrap();

        for car in 0..MAX_CARS {
            let driver = &snapshot.scoring.veh_scoring_info[car];
            // Empty slots have no driver name; skip them so they don't record (and eventually
            // shift) a full buffer of zeros every tick.
            if driver.m_driver_name[0] == 0 {
                continue;
            }

            let lap_number = snapshot.telemetry.telemetry_info[car].m_lap_number;
            let distance = TelemetryValueType::get_distance_into_lap(snapshot, car);

            if self.lap_numbers[car] != lap_number && distance < 100.0 {
                self.lap_numbers[car] = lap_number;
                let finished = mem::take(&mut cur_lap[car]);
                self.spawn_lap_finisher(finished, car, &c_str_to_string(&driver.m_driver_name));
            }

            cur_lap[car].push_sample(&Sample::read(snapshot, car));
        }
    }

    /// Hands a completed lap to a short-lived thread that waits for the game to publish its lap
    /// time, then saves it (if enabled) and updates the best lap.
    fn spawn_lap_finisher(&self, lap: Lap, car: usize, driver_name: &str) {
        let settings = &self.settings_provider;
        let should_save = *settings.record_laps.read().unwrap()
            && (*settings.log_all_cars.read().unwrap()
                || driver_name == *settings.in_game_name.read().unwrap());
        let save_dir = should_save
            .then(|| PathBuf::from(&*settings.record_save_path.read().unwrap()))
            .filter(|dir| !dir.as_os_str().is_empty());

        let interface = Arc::clone(&self.interface);
        let best_lap = Arc::clone(&self.best_lap);

        let spawned = thread::Builder::new()
            .name("lap-finisher".to_owned())
            .spawn(move || finish_lap(lap, car, &interface, &best_lap, save_dir.as_deref()));
        if let Err(e) = spawned {
            eprintln!("Could not process the finished lap: {e}");
        }
    }
}

fn finish_lap(
    mut lap: Lap,
    car: usize,
    interface: &Interface,
    best_lap: &Mutex<[Lap; MAX_CARS]>,
    save_dir: Option<&Path>,
) {
    thread::sleep(LAPTIME_SETTLE_DELAY);

    let Some(snapshot) = interface.snapshot() else {
        return;
    };
    lap.laptime = Some(snapshot.scoring.veh_scoring_info[car].m_last_lap_time as f32);

    if let Some(dir) = save_dir
        && let Err(e) = save(&lap, &snapshot, car, dir)
    {
        eprintln!("Could not save lap: {e}");
    }

    set_best(best_lap, car, lap);
}

fn set_best(best_lap: &Mutex<[Lap; MAX_CARS]>, car: usize, lap: Lap) {
    // The game reports a non-positive time for laps without a valid time.
    let Some(laptime) = lap.laptime.filter(|t| *t > 0.0) else {
        return;
    };

    let mut best_lap = best_lap.lock().unwrap();
    let is_new_best = best_lap[car]
        .laptime
        .is_none_or(|best_laptime| laptime < best_laptime);
    if is_new_best {
        best_lap[car] = lap;
    }
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
pub struct SaveData {
    pub date: String,
    pub track: String,
    pub driver_name: String,
    pub car: String,
    pub car_class: IPVehicleClass,
    pub distances: Vec<f32>,
    pub positions: Vec<TelemVect3>,
    pub times: Vec<f32>,
    pub lap_time: f32,
    // Conditions
    pub lap_data: [Vec<f32>; TelemetryValueType::COUNT],
}

impl SaveData {
    /// Reads a lap saved by [`save`]. Logs and returns `None` if the file can't be read or
    /// isn't a valid lap file.
    pub fn load(path: &Path) -> Option<Self> {
        let parsed = fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|e| e.to_string()));
        match parsed {
            Ok(save_data) => Some(save_data),
            Err(e) => {
                eprintln!("Could not load lap file {}: {e}", path.display());
                None
            }
        }
    }
}

/// Borrowed twin of [`SaveData`] for writing a lap without cloning its buffers.
/// Field names and order must stay identical to `SaveData`.
#[derive(serde::Serialize)]
struct SaveDataRef<'a> {
    date: &'a str,
    track: &'a str,
    driver_name: &'a str,
    car: &'a str,
    car_class: IPVehicleClass,
    distances: &'a [f32],
    positions: &'a [TelemVect3],
    times: &'a [f32],
    lap_time: f32,
    lap_data: &'a [Vec<f32>; TelemetryValueType::COUNT],
}

/// Writes `lap` to `dir` as JSON if it is a complete lap worth keeping.
fn save(
    lap: &Lap,
    telemetry: &SharedMemoryObjectOut,
    car: usize,
    dir: &Path,
) -> std::io::Result<()> {
    let Some(lap_time) = lap.laptime.filter(|t| *t > 0.0) else {
        return Ok(());
    };
    // The recording must start near the line (not mid-lap) and last at least a second.
    let starts_near_line = lap.distances.first().is_some_and(|&d| {
        TelemetryValueType::normalize_distance_into_lap(telemetry, d as f64) < 0.5
    });
    if !starts_near_line || lap.datapoints[0].len() <= 60 {
        return Ok(());
    }

    let track = c_str_to_string(&telemetry.scoring.scoring_info.m_track_name);
    let car_name = c_str_to_string(&telemetry.scoring.veh_scoring_info[car].m_vehicle_name);
    let driver_name = c_str_to_string(&telemetry.scoring.veh_scoring_info[car].m_driver_name);
    let car_class =
        IPVehicleClass::from_raw(telemetry.telemetry.telemetry_info[car].m_vehicle_class);

    let now = Local::now();
    let date = now.format("%d-%m-%Y-%H-%M-%S").to_string();
    // No ':' in the file name: it is not allowed in Windows file names.
    let file_name = format!(
        "{}-{}-{}.json",
        sanitize_file_name(&track),
        now.format("%d.%m.%Y %H-%M-%S"),
        sanitize_file_name(&driver_name),
    );

    let save_data = SaveDataRef {
        date: &date,
        track: &track,
        driver_name: &driver_name,
        car: &car_name,
        car_class,
        distances: &lap.distances,
        positions: &lap.positions,
        times: &lap.times,
        lap_time,
        lap_data: &lap.datapoints,
    };

    let mut writer = BufWriter::new(fs::File::create(dir.join(file_name))?);
    serde_json::to_writer(&mut writer, &save_data)?;
    writer.flush()
}

/// Replaces characters that are not allowed in file names on Windows or Linux, so track and
/// driver names can't produce an invalid path or escape the save folder.
fn sanitize_file_name(name: &str) -> String {
    let sanitized: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    // Windows silently strips trailing dots and spaces.
    sanitized.trim_end_matches(['.', ' ']).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_file_name_removes_path_and_reserved_characters() {
        assert_eq!(sanitize_file_name("Le Mans"), "Le Mans");
        assert_eq!(sanitize_file_name("../evil/name"), ".._evil_name");
        assert_eq!(sanitize_file_name("a:b*c?\"d\""), "a_b_c__d_");
        assert_eq!(sanitize_file_name("trailing. "), "trailing");
    }

    #[test]
    fn save_data_ref_serializes_like_save_data() {
        let lap = Lap {
            distances: vec![1.0, 2.0],
            positions: vec![TelemVect3::default(); 2],
            times: vec![0.1, 0.2],
            ..Default::default()
        };
        let owned = SaveData {
            date: "d".into(),
            track: "t".into(),
            driver_name: "n".into(),
            car: "c".into(),
            car_class: IPVehicleClass::Gt3,
            distances: lap.distances.clone(),
            positions: lap.positions.clone(),
            times: lap.times.clone(),
            lap_time: 90.0,
            lap_data: lap.datapoints.clone(),
        };
        let borrowed = SaveDataRef {
            date: "d",
            track: "t",
            driver_name: "n",
            car: "c",
            car_class: IPVehicleClass::Gt3,
            distances: &lap.distances,
            positions: &lap.positions,
            times: &lap.times,
            lap_time: 90.0,
            lap_data: &lap.datapoints,
        };
        assert_eq!(
            serde_json::to_string(&owned).unwrap(),
            serde_json::to_string(&borrowed).unwrap()
        );
    }

    #[test]
    fn push_sample_trims_in_chunks_at_capacity() {
        let mut lap = Lap::default();
        let sample = Sample {
            values: [0.0; TelemetryValueType::COUNT],
            distance: 0.0,
            position: TelemVect3::default(),
            time: 0.0,
        };
        for _ in 0..Lap::MAX_SAMPLES {
            lap.push_sample(&sample);
        }
        assert_eq!(lap.distances.len(), Lap::MAX_SAMPLES);
        lap.push_sample(&sample);
        assert_eq!(lap.distances.len(), Lap::MAX_SAMPLES - Lap::TRIM_CHUNK + 1);
        assert!(
            lap.datapoints
                .iter()
                .all(|v| v.len() == lap.distances.len())
        );
    }
}
