//! When to ask the person to rate packwing in the App Store: after they have
//! used it a while, as a job ends well, and once a version at most. The App
//! Store's own prompt asks (StoreKit's `requestReview`), and may still show
//! nothing: it keeps to three times a year by itself. What is counted stays on
//! this device, in a file `review` in packwing's folder, and nothing is sent.
//!
//! A job ends well when it did what it was for: an archive made, extracted or
//! converted, a test that read everything. Not one stopped, or that failed.

use std::path::Path;

/// Jobs that ended well before packwing asks.
pub const JOBS: u32 = 5;
/// The different days they ended on.
pub const DAYS: usize = 3;
/// Days since the first of them.
pub const SINCE_FIRST_DAYS: u64 = 5;
/// Days between two asks, in different versions.
pub const AGAIN_DAYS: u64 = 120;

const DAY: u64 = 24 * 60 * 60;
const FILE: &str = "review";

/// What packwing has seen of the person's jobs, and when it last asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Review {
    /// When the first job that ended well did, in seconds since 1970.
    pub first: Option<u64>,
    /// How many jobs ended well.
    pub jobs: u32,
    /// The days (since 1970) jobs ended well on, the latest few.
    pub days: Vec<u64>,
    /// The version packwing last asked in (`0.4.1`), and when.
    pub asked_version: Option<String>,
    pub asked_at: Option<u64>,
}

impl Review {
    /// What `text` says, as [`Review::text`] writes it; what it cannot read is
    /// left out.
    fn parse(text: &str) -> Review {
        let mut r = Review::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match key {
                "first" => r.first = value.parse().ok(),
                "jobs" => r.jobs = value.parse().unwrap_or(0),
                "days" => r.days = value.split(',').filter_map(|d| d.parse().ok()).collect(),
                "asked_version" => {
                    r.asked_version = Some(value.to_owned()).filter(|v| !v.is_empty())
                }
                "asked_at" => r.asked_at = value.parse().ok(),
                _ => {}
            }
        }
        r
    }

    fn text(&self) -> String {
        let mut text = format!("jobs={}\n", self.jobs);
        if let Some(first) = self.first {
            text += &format!("first={first}\n");
        }
        let days: Vec<String> = self.days.iter().map(u64::to_string).collect();
        text += &format!("days={}\n", days.join(","));
        if let (Some(version), Some(at)) = (&self.asked_version, self.asked_at) {
            text += &format!("asked_version={version}\nasked_at={at}\n");
        }
        text
    }

    /// What is kept in `folder`, or nothing counted yet.
    pub fn load(folder: &Path) -> Review {
        std::fs::read_to_string(folder.join(FILE))
            .map(|t| Review::parse(&t))
            .unwrap_or_default()
    }

    /// Kept in `folder`; one that cannot be written loses a count, no more.
    pub fn save(&self, folder: &Path) {
        let _ = std::fs::create_dir_all(folder);
        let _ = std::fs::write(folder.join(FILE), self.text());
    }

    /// One more job ended well, at `now` (seconds since 1970).
    pub fn count(&mut self, now: u64) {
        self.first.get_or_insert(now);
        self.jobs = self.jobs.saturating_add(1);
        let day = now / DAY;
        if !self.days.contains(&day) {
            self.days.push(day);
            // The latest few are all it needs.
            let extra = self.days.len().saturating_sub(DAYS);
            self.days.drain(..extra);
        }
    }

    /// Whether to ask now, in `version`.
    pub fn due(&self, now: u64, version: &str) -> bool {
        let Some(first) = self.first else {
            return false;
        };
        let asked_here = self.asked_version.as_deref() == Some(version);
        let asked_lately = self
            .asked_at
            .is_some_and(|at| now.saturating_sub(at) < AGAIN_DAYS * DAY);
        self.jobs >= JOBS
            && self.days.len() >= DAYS
            && now.saturating_sub(first) >= SINCE_FIRST_DAYS * DAY
            && !asked_here
            && !asked_lately
    }

    /// Asked in `version`, at `now`.
    pub fn asked(&mut self, now: u64, version: &str) {
        self.asked_version = Some(version.to_owned());
        self.asked_at = Some(now);
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A job ended well: counted in `folder`.
pub fn job_ended_well(folder: &Path) {
    let mut review = Review::load(folder);
    review.count(now());
    review.save(folder);
}

/// Whether now is the moment to ask for a rating, in `version`: if so, it is
/// taken as asked.
pub fn ask_now(folder: &Path, version: &str) -> bool {
    let mut review = Review::load(folder);
    let now = now();
    let ask = review.due(now, version);
    if ask {
        review.asked(now, version);
        review.save(folder);
    }
    ask
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 1_780_000_000;

    /// `n` jobs, one on each of `n` days from START.
    fn used(n: u64) -> Review {
        let mut r = Review::default();
        for d in 0..n {
            r.count(START + d * DAY);
        }
        r
    }

    #[test]
    fn nothing_done_is_never_due() {
        assert!(!Review::default().due(START, "0.4.0"));
    }

    #[test]
    fn five_jobs_on_three_days_five_days_on_are_due() {
        let mut r = Review::default();
        for at in [0, 1, 1, 2, 2] {
            r.count(START + at * DAY);
        }
        assert_eq!(r.jobs, 5);
        assert!(!r.due(START + 4 * DAY, "0.4.0"), "four days on");
        assert!(r.due(START + 5 * DAY, "0.4.0"));
    }

    #[test]
    fn fewer_jobs_are_not_due() {
        assert!(!used(4).due(START + 30 * DAY, "0.4.0"));
    }

    #[test]
    fn jobs_on_fewer_days_are_not_due() {
        let mut r = Review::default();
        for at in [0, 0, 0, 1, 1, 1] {
            r.count(START + at * DAY);
        }
        assert!(!r.due(START + 30 * DAY, "0.4.0"));
        r.count(START + 9 * DAY);
        assert!(r.due(START + 30 * DAY, "0.4.0"));
    }

    #[test]
    fn only_the_latest_days_are_kept() {
        let r = used(10);
        assert_eq!(r.days.len(), DAYS);
        assert_eq!(r.days.last(), Some(&((START + 9 * DAY) / DAY)));
    }

    #[test]
    fn once_a_version_and_not_again_for_a_while() {
        let mut r = used(5);
        let now = START + 10 * DAY;
        assert!(r.due(now, "0.4.0"));
        r.asked(now, "0.4.0");
        assert!(!r.due(now + 365 * DAY, "0.4.0"), "the same version");
        assert!(!r.due(now + 30 * DAY, "0.4.1"), "too soon");
        assert!(r.due(now + AGAIN_DAYS * DAY, "0.4.1"));
    }

    #[test]
    fn what_is_written_is_read_back() {
        let mut r = used(5);
        r.asked(START + 10 * DAY, "0.4.0");
        assert_eq!(Review::parse(&r.text()), r);
        assert_eq!(Review::parse(&used(2).text()), used(2));
        assert_eq!(Review::parse("nonsense\njobs=x"), Review::default());
    }

    #[test]
    fn the_folder_keeps_it() {
        let dir = std::env::temp_dir().join(format!("packwing-review-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut r = used(4);
        r.first = Some(0);
        r.save(&dir);
        assert!(!ask_now(&dir, "0.4.0"), "four jobs");
        job_ended_well(&dir);
        assert!(ask_now(&dir, "0.4.0"));
        assert!(!ask_now(&dir, "0.4.0"), "asked already");
        assert_eq!(Review::load(&dir).jobs, 5);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
