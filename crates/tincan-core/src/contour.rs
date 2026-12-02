//! Contours: measured deviations of a headphone from its target, shown under the combined
//! response as a guide for manual EQ (DESIGN.md, Contours). Display only; never heard.

use crate::store::{FileStamp, Store, StoreError, Stored, check_format};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const FORMAT_VERSION: u32 = 1;

/// Width of each end of the measured range whose level is held beyond it, in octaves.
const HOLD_SPAN: f64 = 1.0 / 3.0;
/// Width over which the curve eases from its last measured point to the held level, in
/// octaves.
pub const EASE_SPAN: f64 = 1.0 / 6.0;
/// Smallest SD used for weighting, in dB, so an SD of 0 doesn't divide by zero.
const MIN_SD: f64 = 0.01;

#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    pub name: String,
    /// Strictly increasing, in Hz.
    pub frequency: Vec<f64>,
    /// Per ear (left, right), in dB, one per frequency.
    pub gain: [Vec<f64>; 2],
    /// Per ear standard deviations, in dB, if known.
    pub sd: Option<[Vec<f64>; 2]>,
    /// Keys and tables TinCan doesn't use (e.g. Flatiron's provenance), kept on rewrite.
    pub extra: toml::Table,
}

#[derive(Serialize, Deserialize)]
struct ContourFile {
    format: u32,
    name: String,
    frequency: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gain: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sd: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    left: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    right: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    left_sd: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    right_sd: Option<Vec<f64>>,
    #[serde(flatten)]
    extra: toml::Table,
}

pub type ContourStore = Store<Contour>;

fn invalid(message: impl ToString) -> StoreError {
    StoreError::invalid(Contour::KIND, message)
}

impl Contour {
    /// Build a contour, checking that it is usable.
    pub fn new(
        name: String,
        frequency: Vec<f64>,
        gain: [Vec<f64>; 2],
        sd: Option<[Vec<f64>; 2]>,
    ) -> Result<Contour, StoreError> {
        if frequency.len() < 2 {
            return Err(invalid("it needs at least two frequencies"));
        }
        if frequency.iter().any(|f| !f.is_finite() || *f <= 0.0) || frequency.windows(2).any(|w| w[0] >= w[1]) {
            return Err(invalid("frequencies must be positive and strictly increasing"));
        }
        let n = frequency.len();
        for g in &gain {
            if g.len() != n {
                return Err(invalid(format!("there are {n} frequencies but {} gains", g.len())));
            }
            if g.iter().any(|v| !v.is_finite()) {
                return Err(invalid("gains must be finite numbers"));
            }
        }
        if let Some(sd) = &sd {
            for s in sd {
                if s.len() != n {
                    return Err(invalid(format!("there are {n} frequencies but {} SDs", s.len())));
                }
                if s.iter().any(|v| !v.is_finite() || *v < 0.0) {
                    return Err(invalid("SDs must be zero or positive"));
                }
            }
        }
        Ok(Contour { name, frequency, gain, sd, extra: toml::Table::new() })
    }

    /// Read a CSV measurement (DESIGN.md, Contours, CSV import): frequency and gain, or
    /// frequency, left and right. Lines that aren't all numbers are skipped.
    pub fn from_csv(text: &str, name: &str) -> Result<Contour, StoreError> {
        let mut rows: Vec<Vec<f64>> = Vec::new();
        for line in text.lines() {
            let fields: Vec<&str> =
                line.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|f| !f.is_empty()).collect();
            let Ok(values) = fields.iter().map(|f| f.parse::<f64>()).collect::<Result<Vec<_>, _>>() else {
                continue;
            };
            if values.is_empty() {
                continue;
            }
            if !matches!(values.len(), 2 | 3) {
                return Err(invalid(format!(
                    "a row has {} columns; expected frequency and gain, or frequency, left and right",
                    values.len()
                )));
            }
            if rows.first().is_some_and(|r| r.len() != values.len()) {
                return Err(invalid("rows have different numbers of columns"));
            }
            rows.push(values);
        }
        if rows.is_empty() {
            return Err(invalid("no rows of numbers found"));
        }
        let column = |i: usize| rows.iter().map(|r| r[i]).collect::<Vec<_>>();
        let gain = if rows[0].len() == 2 { [column(1), column(1)] } else { [column(1), column(2)] };
        Contour::new(name.trim().to_string(), column(0), gain, None)
    }

    /// The curves to display on `grid` (DESIGN.md, Contours, Display): each ear interpolated,
    /// both shifted by one offset so their average over the measured range is 0 dB, and
    /// extended flat beyond it at the level held at each end.
    pub fn display(&self, grid: &[f64]) -> [Vec<f64>; 2] {
        let x: Vec<f64> = self.frequency.iter().map(|f| f.log2()).collect();
        // Trapezoid weights in octaves, for averages with equal weight per octave.
        let width = |i: usize| {
            let lo = if i == 0 { x[0] } else { (x[i - 1] + x[i]) / 2.0 };
            let hi = if i + 1 == x.len() { x[i] } else { (x[i] + x[i + 1]) / 2.0 };
            hi - lo
        };
        let mean = |indices: &mut dyn Iterator<Item = usize>, precision: bool| {
            let (mut sum, mut total) = (0.0, 0.0);
            for i in indices {
                for ear in 0..2 {
                    let mut w = width(i);
                    if precision && let Some(sd) = &self.sd {
                        let sd = sd[ear][i].max(MIN_SD);
                        w /= sd * sd;
                    }
                    sum += w * self.gain[ear][i];
                    total += w;
                }
            }
            if total > 0.0 { sum / total } else { 0.0 }
        };
        let n = x.len();
        let offset = mean(&mut (0..n), false);
        let (x0, x1) = (x[0], x[n - 1]);
        let low_hold = mean(&mut (0..n).filter(|&i| x[i] <= x0 + HOLD_SPAN), true) - offset;
        let high_hold = mean(&mut (0..n).filter(|&i| x[i] >= x1 - HOLD_SPAN), true) - offset;
        let ease = |edge: f64, hold: f64, beyond: f64| {
            let t = (beyond / EASE_SPAN).min(1.0);
            edge + (hold - edge) * (1.0 - (std::f64::consts::PI * t).cos()) / 2.0
        };
        let curve = |g: &[f64]| -> Vec<f64> {
            grid.iter()
                .map(|f| {
                    let xf = f.log2();
                    if xf <= x0 {
                        ease(g[0] - offset, low_hold, x0 - xf)
                    } else if xf >= x1 {
                        ease(g[n - 1] - offset, high_hold, xf - x1)
                    } else {
                        interpolate(&x, g, xf) - offset
                    }
                })
                .collect()
        };
        [curve(&self.gain[0]), curve(&self.gain[1])]
    }

    /// Each ear's SD on `grid`, interpolated like the gains (and kept from dipping below 0), if the contour has SDs. Beyond
    /// the measured range, where the SD isn't known, it tapers from its end value to 0 over
    /// EASE_SPAN, with the same raised cosine the curve eases with, so a band drawn from it
    /// closes off smoothly.
    pub fn display_sd(&self, grid: &[f64]) -> Option<[Vec<f64>; 2]> {
        let sd = self.sd.as_ref()?;
        let x: Vec<f64> = self.frequency.iter().map(|f| f.log2()).collect();
        let (x0, x1) = (x[0], x[x.len() - 1]);
        let taper = |beyond: f64| (1.0 + (std::f64::consts::PI * (beyond / EASE_SPAN).min(1.0)).cos()) / 2.0;
        let curve = |s: &[f64]| {
            grid.iter()
                .map(|f| {
                    let xf = f.log2();
                    interpolate(&x, s, xf.clamp(x0, x1)).max(0.0) * taper((x0 - xf).max(xf - x1).max(0.0))
                })
                .collect()
        };
        Some([curve(&sd[0]), curve(&sd[1])])
    }

    /// The measured range, in Hz.
    pub fn range(&self) -> (f64, f64) {
        (self.frequency[0], self.frequency[self.frequency.len() - 1])
    }
}

/// Smooth (cubic Hermite) interpolation of `values` at `xf`, which lies within `x`
/// (increasing). It passes through every point, with slopes from the neighbouring points
/// (second-order differences inside, one-sided at the ends), so the curve has no corners: a
/// filter's smooth curve added to it doesn't scallop between the points, as it does on
/// straight segments.
fn interpolate(x: &[f64], values: &[f64], xf: f64) -> f64 {
    let n = x.len();
    let slope = |i: usize| {
        if i == 0 {
            (values[1] - values[0]) / (x[1] - x[0])
        } else if i == n - 1 {
            (values[n - 1] - values[n - 2]) / (x[n - 1] - x[n - 2])
        } else {
            let (h0, h1) = (x[i] - x[i - 1], x[i + 1] - x[i]);
            (h0 * h0 * values[i + 1] - h1 * h1 * values[i - 1] + (h1 * h1 - h0 * h0) * values[i])
                / (h0 * h1 * (h0 + h1))
        }
    };
    let i = x.partition_point(|&v| v <= xf).clamp(1, n - 1);
    let h = x[i] - x[i - 1];
    let t = (xf - x[i - 1]) / h;
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * values[i - 1]
        + (t3 - 2.0 * t2 + t) * h * slope(i - 1)
        + (-2.0 * t3 + 3.0 * t2) * values[i]
        + (t3 - t2) * h * slope(i)
}

impl Stored for Contour {
    const KIND: &'static str = "measurement";

    fn parse(text: &str) -> Result<Contour, StoreError> {
        check_format(Self::KIND, text, FORMAT_VERSION)?;
        let file: ContourFile = toml::from_str(text).map_err(invalid)?;
        let gain = match (file.gain, file.left, file.right) {
            (Some(g), None, None) => [g.clone(), g],
            (None, Some(l), Some(r)) => [l, r],
            _ => return Err(invalid("give either `gain`, or both `left` and `right`")),
        };
        let sd = match (file.sd, file.left_sd, file.right_sd) {
            (None, None, None) => None,
            (Some(s), None, None) => Some([s.clone(), s]),
            (None, Some(l), Some(r)) => Some([l, r]),
            _ => return Err(invalid("give either `sd`, or both `left_sd` and `right_sd`")),
        };
        let mut contour = Contour::new(file.name, file.frequency, gain, sd)?;
        contour.extra = file.extra;
        Ok(contour)
    }

    fn to_toml(&self) -> String {
        let [left, right] = self.gain.clone();
        let same = left == right && self.sd.as_ref().is_none_or(|[l, r]| l == r);
        let mut file = ContourFile {
            format: FORMAT_VERSION,
            name: self.name.clone(),
            frequency: self.frequency.clone(),
            gain: None,
            sd: None,
            left: None,
            right: None,
            left_sd: None,
            right_sd: None,
            extra: self.extra.clone(),
        };
        if same {
            file.gain = Some(left);
            file.sd = self.sd.clone().map(|[l, _]| l);
        } else {
            (file.left, file.right) = (Some(left), Some(right));
            (file.left_sd, file.right_sd) = self.sd.clone().map(|[l, r]| (Some(l), Some(r))).unwrap_or_default();
        }
        toml::to_string(&file).expect("contours always serialize")
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn set_name(&mut self, name: String) {
        self.name = name;
    }
}

/// What [`ContourLibrary::check_disk`] found.
#[derive(Debug, Default)]
pub struct ContourChanges {
    /// The selected contour's file changed and was reloaded.
    pub reloaded: bool,
    /// The selected contour's file was deleted, by name. Nothing is selected now.
    pub removed: Option<String>,
    /// The selected contour's file changed but couldn't be read. The previous version stays.
    pub error: Option<(String, StoreError)>,
}

/// The stored contours, the selected one and whether contour view is on.
pub struct ContourLibrary {
    store: ContourStore,
    selected: Option<(String, Contour)>,
    view: bool,
    stamps: HashMap<String, FileStamp>,
}

impl ContourLibrary {
    /// Restore the selection; a contour that no longer loads is dropped and returned as an
    /// error.
    pub fn new(store: ContourStore, selected: Option<&str>, view: bool) -> (ContourLibrary, Option<StoreError>) {
        let stamps = store.stamps();
        let mut library = ContourLibrary { store, selected: None, view: false, stamps };
        let error = selected.and_then(|id| library.select(Some(id)).err());
        library.view = view && library.selected.is_some();
        (library, error)
    }

    pub fn store(&self) -> &ContourStore {
        &self.store
    }

    pub fn selected(&self) -> Option<(&str, &Contour)> {
        self.selected.as_ref().map(|(id, c)| (id.as_str(), c))
    }

    /// Select a stored contour, or none. Selecting none turns contour view off.
    pub fn select(&mut self, id: Option<&str>) -> Result<(), StoreError> {
        match id {
            Some(id) => self.selected = Some((id.to_string(), self.store.load(id)?)),
            None => {
                self.selected = None;
                self.view = false;
            }
        }
        Ok(())
    }

    /// Whether contour view is on. It can't be while nothing is selected.
    pub fn view(&self) -> bool {
        self.view
    }

    pub fn set_view(&mut self, on: bool) {
        self.view = on && self.selected.is_some();
    }

    /// The selected contour, if contour view is on.
    pub fn shown(&self) -> Option<&Contour> {
        self.selected.as_ref().filter(|_| self.view).map(|(_, c)| c)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<String, StoreError> {
        let new_id = self.store.rename(id, name)?;
        if let Some((sel, contour)) = &mut self.selected
            && sel == id
        {
            *sel = new_id.clone();
            contour.name = name.trim().to_string();
        }
        Ok(new_id)
    }

    pub fn delete(&mut self, id: &str) -> Result<(), StoreError> {
        self.store.delete(id)?;
        if self.selected.as_ref().is_some_and(|(sel, _)| sel == id) {
            self.select(None)?;
        }
        Ok(())
    }

    /// Store an imported contour (see [`Store::add`]); a replaced selected contour is reloaded.
    pub fn add(&mut self, contour: Contour, name: Option<&str>, replace: bool) -> Result<String, StoreError> {
        let id = self.store.add(contour, name, replace)?;
        if self.selected.as_ref().is_some_and(|(sel, _)| *sel == id) {
            self.select(Some(&id))?;
        }
        Ok(id)
    }

    /// Pick up contour files other programs (e.g. Flatiron) added, changed or deleted since
    /// the last check. Returns `None` if nothing in the folder changed; otherwise the list of
    /// contours may have changed, and the result says what happened to the selected one.
    pub fn check_disk(&mut self) -> Option<ContourChanges> {
        let stamps = self.store.stamps();
        if stamps == self.stamps {
            return None;
        }
        let old = std::mem::replace(&mut self.stamps, stamps);
        let mut changes = ContourChanges::default();
        let Some((id, contour)) = &self.selected else {
            return Some(changes);
        };
        let stamp = self.stamps.get(id);
        if stamp == old.get(id) {
            return Some(changes);
        }
        if stamp.is_none() {
            changes.removed = Some(contour.name.clone());
            self.selected = None;
            self.view = false;
            return Some(changes);
        }
        match self.store.load(id) {
            Ok(new) => {
                changes.reloaded = new != *contour;
                self.selected = Some((id.clone(), new));
            }
            Err(e) => changes.error = Some((contour.name.clone(), e)),
        }
        Some(changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Contour {
        Contour::new(
            "Sundara".into(),
            vec![1000.0, 2000.0, 4000.0, 8000.0],
            [vec![0.0, 2.0, -2.0, 4.0], vec![1.0, 3.0, -1.0, 5.0]],
            Some([vec![0.5; 4], vec![1.0; 4]]),
        )
        .unwrap()
    }

    #[test]
    fn format_round_trip_and_extra_keys() {
        let mut c = sample();
        c.extra.insert("flatiron".into(), toml::Value::Table(toml::toml! { profile = "me/sundara" }));
        let text = c.to_toml();
        assert!(text.contains("left_sd") && text.contains("[flatiron]"));
        assert_eq!(Contour::parse(&text).unwrap(), c);

        let both = Contour::parse("format = 1\nname = \"x\"\nfrequency = [100.0, 200.0]\ngain = [1.0, 2.0]").unwrap();
        assert_eq!(both.gain[0], both.gain[1]);
        assert!(both.sd.is_none() && both.extra.is_empty());
        assert!(both.to_toml().contains("gain = "));

        let bad = |doc: &str| Contour::parse(doc).unwrap_err().to_string();
        assert!(bad("format = 2\nname = \"x\"").contains("newer"));
        assert!(bad("format = 1\nname = \"x\"\nfrequency = [200.0, 100.0]\ngain = [1.0, 2.0]").contains("increasing"));
        assert!(bad("format = 1\nname = \"x\"\nfrequency = [100.0, 200.0]\ngain = [1.0]").contains("2 frequencies"));
        assert!(bad("format = 1\nname = \"x\"\nfrequency = [100.0, 200.0]\nleft = [1.0, 2.0]").contains("both"));
    }

    #[test]
    fn csv_import() {
        let c = Contour::from_csv("frequency,raw\n# comment\n100, 1.5\n200;2.5\n400\t-1\n", "Mine").unwrap();
        assert_eq!(c.frequency, vec![100.0, 200.0, 400.0]);
        assert_eq!(c.gain[0], c.gain[1]);
        let c = Contour::from_csv("100 1 2\n200 3 4\n", "LR").unwrap();
        assert_eq!(c.gain, [vec![1.0, 3.0], vec![2.0, 4.0]]);
        assert!(Contour::from_csv("100,1,2,3\n200,1,2,3", "x").is_err());
        assert!(Contour::from_csv("100,1\n200,1,2", "x").is_err());
        assert!(Contour::from_csv("hello", "x").is_err());
    }

    #[test]
    fn display_normalises_and_extends() {
        // Flat, with the right ear 2 dB above the left: the balance is kept where measured and
        // the mean is 0. Beyond the range both ears go to one held level, their average.
        let c = Contour::new("x".into(), vec![1000.0, 2000.0, 4000.0], [vec![-1.0; 3], vec![1.0; 3]], None).unwrap();
        let [l, r] = c.display(&[100.0, 1000.0, 3000.0, 20000.0]);
        assert_eq!(l, vec![0.0, -1.0, -1.0, 0.0]);
        assert_eq!(r, vec![0.0, 1.0, 1.0, 0.0]);

        // SDs are interpolated smoothly in log frequency (slopes 2 and 1 at the first two
        // points give 2.125 midway), and taper to 0 beyond the measured range.
        let sd = Some([vec![1.0, 3.0, 3.0], vec![2.0; 3]]);
        let c = Contour::new("x".into(), vec![1000.0, 2000.0, 4000.0], [vec![0.0; 3], vec![0.0; 3]], sd).unwrap();
        let half = 4000.0 * 2f64.powf(EASE_SPAN / 2.0);
        let [l, r] = c.display_sd(&[100.0, 1000.0 * 2f64.sqrt(), 4000.0, half, 20000.0]).unwrap();
        assert!((l[1] - 2.125).abs() < 1e-9 && l[0] == 0.0 && l[2] == 3.0 && l[4] == 0.0);
        assert!((l[3] - 1.5).abs() < 1e-9 && (r[3] - 1.0).abs() < 1e-9);

        // The curve has no corner at a point: its slope is the same either side.
        let c = Contour::new("x".into(), vec![1000.0, 2000.0, 4000.0], [vec![0.0, 2.0, 0.5], vec![0.0, 2.0, 0.5]], None).unwrap();
        let e = 1e-6;
        let [l, _] = c.display(&[2000.0 * 2f64.powf(-2.0 * e), 2000.0 * 2f64.powf(-e), 2000.0, 2000.0 * 2f64.powf(e), 2000.0 * 2f64.powf(2.0 * e)]);
        let (before, after) = ((l[2] - l[0]) / (2.0 * e), (l[4] - l[2]) / (2.0 * e));
        assert!((before - after).abs() < 1e-3, "{before} vs {after}");

        // An SD of 0 is accepted and weighs most, without dividing by zero.
        let sd = Some([vec![0.0, 1.0, 1.0], vec![1.0; 3]]);
        let c = Contour::new("x".into(), vec![1000.0, 2000.0, 4000.0], [vec![-1.0; 3], vec![1.0; 3]], sd).unwrap();
        let [l, _] = c.display(&[100.0]);
        assert!(l[0] < -0.99 && l[0].is_finite());
        assert!(Contour::new("x".into(), vec![1.0, 2.0], [vec![0.0; 2], vec![0.0; 2]], Some([vec![-1.0; 2], vec![1.0; 2]])).is_err());

        // Interpolation passes through the points, and the ends ease to the held level, the
        // mean of both ears over the outer third of an octave.
        let c = Contour::new(
            "x".into(),
            vec![1000.0, 1100.0, 4000.0, 8000.0],
            [vec![4.0, 0.0, 0.0, 0.0], vec![2.0, 0.0, 0.0, 0.0]],
            None,
        )
        .unwrap();
        let mid = 1000.0 * 2f64.powf(0.0 + 1.0 / 12.0); // inside the first interval
        let far_low = 1000.0 / 2.0;
        let [l, r] = c.display(&[1000.0, mid, far_low, 8000.0, 16000.0]);
        let offset = {
            // Mean of both ears, weighted per octave: only the first interval is non-zero.
            let x = |f: f64| f64::log2(f);
            let w0 = (x(1100.0) - x(1000.0)) / 2.0;
            (w0 * 4.0 + w0 * 2.0) / (2.0 * (x(8000.0) - x(1000.0)))
        };
        assert!((l[0] - (4.0 - offset)).abs() < 1e-9 && (r[0] - (2.0 - offset)).abs() < 1e-9);
        assert!(l[1] < l[0] && l[1] > -offset);
        // Both ears end at one held level at the low end, and at -offset at the top.
        assert!((l[2] - r[2]).abs() < 1e-9);
        let w = |a: f64, b: f64| f64::log2(b) - f64::log2(a);
        let (w0, w1) = (w(1000.0, 1100.0) / 2.0, w(1000.0, 1100.0) / 2.0 + w(1100.0, 4000.0) / 2.0);
        let hold = (w0 * 4.0 + w0 * 2.0) / (2.0 * (w0 + w1)) - offset;
        assert!((l[2] - hold).abs() < 1e-9);
        assert!((l[4] + offset).abs() < 1e-9 && (l[3] + offset).abs() < 1e-9);
    }

    #[test]
    fn library_follows_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let store = ContourStore::new(dir.path().join("contours"));
        let id = store.create(&sample()).unwrap();
        let (mut lib, err) = ContourLibrary::new(store.clone(), Some(&id), true);
        assert!(err.is_none() && lib.view() && lib.shown().is_some());
        assert!(lib.check_disk().is_none());

        // Changed by another program: followed.
        let mut changed = sample();
        changed.gain[0][0] = 9.0;
        store.save(&id, &changed).unwrap();
        let c = lib.check_disk().unwrap();
        assert!(c.reloaded && lib.shown().unwrap().gain[0][0] == 9.0);

        // Renamed here: still selected, provenance kept.
        let new_id = lib.rename(&id, "Other").unwrap();
        assert_eq!(lib.selected().unwrap().0, new_id);
        lib.check_disk();

        // Deleted by another program: deselected and view off.
        store.delete(&new_id).unwrap();
        let c = lib.check_disk().unwrap();
        assert_eq!(c.removed.as_deref(), Some("Other"));
        assert!(lib.selected().is_none() && !lib.view());
        lib.set_view(true);
        assert!(!lib.view());

        // A missing selection on start is reported and dropped.
        let (lib, err) = ContourLibrary::new(store, Some("gone"), true);
        assert!(err.is_some() && lib.selected().is_none() && !lib.view());
    }
}
