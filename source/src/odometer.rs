//! Total distance of every driven vehicle, identified by model and number plate.
use std::{collections::HashMap, fs, io::ErrorKind, path::PathBuf};

pub type Key = (u64, String);

#[derive(Default)]
pub struct Garage {
    path: Option<PathBuf>,
    saved: HashMap<Key, f64>,
    /// The vehicle being driven, if its plate could be read.
    pub current: Option<Key>,
    unsaved_m: f64,
}

fn parse(text: &str) -> Option<HashMap<Key, f64>> {
    text.lines()
        .map(|line| {
            let mut p = line.splitn(3, '\t');
            let model = u64::from_str_radix(p.next()?, 16).ok()?;
            let meters: f64 = p.next()?.parse().ok()?;
            let plate = p.next()?.to_owned();
            (meters.is_finite() && meters >= 0.).then_some(((model, plate), meters))
        })
        .collect()
}

impl Garage {
    /// A file that exists but cannot be understood is never overwritten:
    /// saving stays off and `false` is returned.
    pub fn load(&mut self, path: PathBuf) -> bool {
        let saved = match fs::read_to_string(&path) {
            Ok(text) => parse(&text),
            Err(e) if e.kind() == ErrorKind::NotFound => Some(HashMap::new()),
            Err(_) => None,
        };
        let Some(saved) = saved else { return false };
        self.saved = saved;
        self.path = Some(path);
        true
    }
    /// Zero for a vehicle that has not moved yet, `None` without a plate.
    pub fn meters(&self) -> Option<f64> {
        let key = self.current.as_ref()?;
        Some(self.saved.get(key).copied().unwrap_or(0.))
    }
    /// A vehicle gets its line in the file once it moves.
    pub fn add(&mut self, meters: f64) {
        let Some(key) = &self.current else { return };
        if meters <= 0. {
            return;
        }
        match self.saved.get_mut(key) {
            Some(total) => *total += meters,
            None => {
                self.saved.insert(key.clone(), meters);
            }
        }
        self.unsaved_m += meters;
        // Limits the loss after a crash without writing on every frame.
        if self.unsaved_m >= 100. {
            self.flush();
        }
    }
    pub fn flush(&mut self) -> bool {
        let Some(path) = &self.path else { return false };
        if self.unsaved_m == 0. {
            return true;
        }
        let text: String = self
            .saved
            .iter()
            .map(|((model, plate), m)| format!("{model:016x}\t{m:.1}\t{plate}\n"))
            .collect();
        let tmp = path.with_extension("tmp");
        let ok = fs::write(&tmp, text)
            .and_then(|()| fs::rename(&tmp, path))
            .is_ok();
        if ok {
            self.unsaved_m = 0.;
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_vehicle_keeps_its_own_distance_across_restarts() {
        let path = std::env::temp_dir().join(format!("gth-odo-{}.txt", std::process::id()));
        let _ = fs::remove_file(&path);
        let mut g = Garage::default();
        assert!(g.load(path.clone()));
        assert_eq!(g.meters(), None);
        g.current = Some((7, "BOB RU".into()));
        g.add(0.);
        assert_eq!(g.meters(), Some(0.));
        assert!(g.saved.is_empty());
        g.add(1500.);
        g.current = Some((7, "AH3  76Y".into()));
        assert_eq!(g.meters(), Some(0.));
        g.add(40.);
        assert!(g.flush());
        let mut again = Garage::default();
        assert!(again.load(path.clone()));
        again.current = Some((7, "BOB RU".into()));
        assert_eq!(again.meters(), Some(1500.));
        again.current = Some((7, "AH3  76Y".into()));
        assert_eq!(again.meters(), Some(40.));
        fs::write(&path, "broken").unwrap();
        let mut broken = Garage::default();
        assert!(!broken.load(path.clone()));
        broken.current = again.current.clone();
        broken.add(500.);
        assert!(!broken.flush());
        assert_eq!(fs::read_to_string(&path).unwrap(), "broken");
        fs::remove_file(path).unwrap();
    }
}
