//! Plan retention from a directory listing, without contacting the destination.
use crate::config::Config;
use jiff::{SignedDuration, civil::DateTime};

const STAMP: &str = "%Y%m%d-%H%M%S";

/// Only canonical, valid version directories appear in either list.
#[derive(Debug, Default)]
pub struct PrunePlan<'a> {
    pub expired: Vec<&'a str>,
    pub check_empty: Vec<&'a str>,
}

fn timestamp(name: &str) -> Option<DateTime> {
    if name.len() != 15 || !name.is_ascii() {
        return None;
    }
    let time = DateTime::strptime(STAMP, name).ok()?;
    // Reject normalized values such as leap seconds and non-canonical widths.
    (time.year() > 0 && time.strftime(STAMP).to_string() == name).then_some(time)
}

impl Config {
    /// Apply both limits to the original history, before cleaning up empty folders.
    /// Use local wall time because version names carry no UTC offset.
    pub fn prune_plan<'a>(&self, directories: &'a [String], now: DateTime) -> PrunePlan<'a> {
        let mut dated: Vec<_> = directories
            .iter()
            .filter_map(|name| timestamp(name).map(|time| (time, name.as_str())))
            .collect();
        dated.sort_unstable();
        dated.dedup();

        let keep = self.nas_prune_count.and_then(|n| usize::try_from(n).ok());
        let excess = dated.len().saturating_sub(keep.unwrap_or(dated.len()));
        // Compare elapsed time instead of subtracting an arbitrary u64 from a date.
        let max_age = self
            .nas_prune_age_days
            .map(|days| i128::from(days) * SignedDuration::from_hours(24).as_nanos());
        let mut plan = PrunePlan::default();
        for (index, (time, name)) in dated.into_iter().enumerate() {
            if index < excess
                || max_age.is_some_and(|age| now.duration_since(time).as_nanos() > age)
            {
                plan.expired.push(name);
            } else {
                plan.check_empty.push(name);
            }
        }
        plan
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;
    use std::path::Path;

    fn config() -> Config {
        Settings::parse(
            Path::new("mynas.conf"),
            "NAS_HOME_PREFIX=homes\nSOURCES=device/test",
        )
        .unwrap()
        .validate()
        .unwrap()
    }

    #[test]
    fn only_canonical_folder_names_can_be_removed() {
        let mut cfg = config();
        cfg.nas_prune_count = Some(0);
        let names = [
            "manual",
            "00000101-000000",
            "20250229-120000",
            "20240229-240000",
            "20240229-115960",
            "20240229-01010",
            "20240229-120000/..",
            "20240229-120000 ",
            "20240229-120000",
            "20240229-120000",
        ]
        .map(String::from);
        let plan = cfg.prune_plan(&names, DateTime::MIN);
        assert_eq!(plan.expired, ["20240229-120000"]);
        assert!(plan.check_empty.is_empty());
    }

    #[test]
    fn age_is_strict_and_large_limits_do_not_overflow() {
        let mut cfg = config();
        let names = ["20240101-120000".to_owned()];
        cfg.nas_prune_age_days = Some(1);
        let now = "2024-01-02T12:00:00.000001".parse().unwrap();
        assert_eq!(cfg.prune_plan(&names, now).expired, names);
        cfg.nas_prune_age_days = Some(u64::MAX);
        cfg.nas_prune_count = Some(u64::MAX);
        assert_eq!(cfg.prune_plan(&names, DateTime::MAX).check_empty, names);
    }

    #[cfg(feature = "librclone")]
    #[test]
    fn matches_python_deletion_plans() {
        let history: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/retention.json")).unwrap();
        let names: Vec<String> = serde_json::from_value(history["directories"].clone()).unwrap();
        let now = history["now"].as_str().unwrap().parse().unwrap();
        for case in history["cases"].as_array().unwrap() {
            let mut cfg = config();
            cfg.nas_prune_age_days = case["days"].as_u64();
            cfg.nas_prune_count = case["count"].as_u64();
            let plan = cfg.prune_plan(&names, now);
            let mut removed = plan.expired;
            removed.extend(
                plan.check_empty
                    .into_iter()
                    .filter(|name| history["empty"] == **name),
            );
            removed.sort_unstable();
            assert_eq!(serde_json::json!(removed), case["removed"], "{case}");
        }
    }
}
