use crate::pages::map::map_main::Track;

/// Embeds `public/tracks/<file>.json` for the track the game reports as `name`.
macro_rules! track {
    ($name:literal, $file:literal) => {
        (
            $name,
            include_bytes!(concat!("../../../../public/tracks/", $file, ".json")).as_slice(),
        )
    };
}

/// Track name as reported by the game, and the embedded outline of that track.
/// Where the game's spelling differs from the file name, the file name is accepted as well.
const TRACKS: &[(&str, &[u8])] = &[
    track!(
        "Algrave International Circuit",
        "Algarve International Circuit"
    ),
    track!(
        "Algarve International Circuit",
        "Algarve International Circuit"
    ),
    track!(
        "Autodromo Enzo e Dino Ferrari",
        "Autodromo Enzo e Dino Ferrari"
    ),
    track!("Autodromo Nazionale Monza", "Autodromo Nazionale Monza"),
    track!("Autodrómo José Carlos Pace", "Autódromo José Carlos Pace"),
    track!("Autódromo José Carlos Pace", "Autódromo José Carlos Pace"),
    track!("Bahrain Endurance Circuit", "Bahrain Endurance Circuit"),
    track!(
        "Bahrain International Circuit",
        "Bahrain International Circuit"
    ),
    track!("Bahrain Outer Circuit", "Bahrain Outer Circuit"),
    track!("Bahrain Paddock Circuit", "Bahrain Paddock Circuit"),
    track!("COTA National Circuit", "COTA National Circuit"),
    track!("Circuit de Barcelona", "Circuit de Barcelona"),
    track!(
        "Circuit de Spa-Francorchamps",
        "Circuit de Spa-Francorchamps"
    ),
    track!(
        "Circuit de la Sarthe Mulsanne",
        "Circuit de la Sarthe Mulsanne"
    ),
    track!("Circuit de la Sarthe", "Circuit de la Sarthe"),
    track!("Circuit of the Americas", "Circuit of the Americas"),
    track!(
        "Daytona International Speedway Road Course",
        "Daytona International Speedway Road Course"
    ),
    track!("Fuji Speedway", "Fuji Speedway"),
    track!("Fuji Speedway Classic", "Fuji Speedway Classic"),
    track!(
        "Lusail International Circuit",
        "Lusail International Circuit"
    ),
    track!("Lusail Short Circuit", "Lusail Short Circuit"),
    track!("Monza Curva Grande Circuit", "Monza Curva Grande Circuit"),
    track!("Paul Ricard - 1A-V2-Short", "Paul Ricard - 1A-V2-Short"),
    track!("Paul Ricard - 1A-V2", "Paul Ricard - 1A-V2"),
    track!("Paul Ricard - 1A", "Paul Ricard - 1A"),
    track!("Paul Ricard - 3A", "Paul Ricard - 3A"),
    track!("Paul Ricard - ELMS", "Paul Ricard - ELMS"),
    track!(
        "Sebring International Raceway",
        "Sebring International Raceway"
    ),
    track!("Sebring School Circuit", "Sebring School Circuit"),
    track!(
        "Silverstone Grand Prix Circuit - WEC",
        "Silverstone Grand Prix Circuit - WEC"
    ),
    track!(
        "Silverstone International Circuit",
        "Silverstone International Circuit"
    ),
    track!(
        "Silverstone National Circuit",
        "Silverstone National Circuit"
    ),
    track!(
        "WeatherTech Raceway Laguna Seca",
        "WeatherTech Raceway Laguna Seca"
    ),
];

/// The outline of `track`, or `None` if we don't have one for it.
pub fn get_track_reference(track: &str) -> Option<Track> {
    let Some((_, bytes)) = TRACKS.iter().find(|(name, _)| *name == track) else {
        eprintln!("No track reference for {track:?}");
        return None;
    };

    match serde_json::from_slice(bytes) {
        Ok(track) => Some(track),
        Err(e) => {
            eprintln!("Track reference for {track:?} is invalid: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_track_parses() {
        for (name, bytes) in TRACKS {
            assert!(
                serde_json::from_slice::<Track>(bytes).is_ok(),
                "{name} failed to parse"
            );
        }
    }
}
