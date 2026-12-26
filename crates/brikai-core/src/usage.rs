//! Token usage: what the provider reported for each request, kept on this computer and added up on request.
//! Nothing here is sent anywhere. The numbers are the provider's own counts, not an estimate and not a price.

use crate::error::Result;
use crate::store::Store;
use crate::types::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;

/// One request (or one Brik Studio run of several requests) and what it used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageRecord {
    pub ts: u64,
    pub bot_id: String,
    pub chat_id: String,
    pub model: String,
    #[serde(default)]
    pub provider: crate::provider::ProviderId,
    #[serde(default)]
    pub studio: bool,
    pub usage: Usage,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageTotals {
    pub requests: u64,
    pub prompt: u64,
    pub output: u64,
    pub thoughts: u64,
    pub total: u64,
}

impl UsageTotals {
    fn add(&mut self, u: &Usage) {
        self.requests += 1;
        self.prompt += u.prompt;
        self.output += u.output;
        self.thoughts += u.thoughts;
        self.total += u.total();
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayUsage {
    /// `YYYY-MM-DD` in the person's own time zone.
    pub date: String,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageGroup {
    pub key: String,
    pub label: String,
    #[serde(flatten)]
    pub totals: UsageTotals,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageReport {
    /// One entry per day, oldest first, including days with nothing.
    pub days: Vec<DayUsage>,
    pub total: UsageTotals,
    pub by_model: Vec<UsageGroup>,
    pub by_bot: Vec<UsageGroup>,
    /// When the first record in the window was made, so the screen can say what the numbers cover.
    pub first_ts: Option<u64>,
}

/// Days since 1970-01-01 to a calendar date. Howard Hinnant's algorithm.
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn day_index(ts_ms: u64, tz_offset_min: i64) -> i64 {
    (ts_ms as i64 / 60_000 + tz_offset_min).div_euclid(1440)
}

fn date_label(day: i64) -> String {
    let (y, m, d) = civil(day);
    format!("{y:04}-{m:02}-{d:02}")
}

impl Store {
    fn usage_path(&self) -> std::path::PathBuf {
        self.root.join("usage.jsonl")
    }

    /// Adds one record. Requests that reported no tokens are skipped.
    pub fn record_usage(&self, rec: &UsageRecord) -> Result<()> {
        if rec.usage.is_empty() {
            return Ok(());
        }
        let mut line = serde_json::to_vec(rec)?;
        line.push(b'\n');
        let mut f = OpenOptions::new().create(true).append(true).open(self.usage_path())?;
        f.write_all(&line)?;
        Ok(())
    }

    fn usage_records(&self) -> Vec<UsageRecord> {
        let Ok(text) = fs::read_to_string(self.usage_path()) else { return vec![] };
        text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    }

    /// Adds up the last `days` days (1 to 90) ending today. `now_ms` and `tz_offset_min` (minutes east of UTC)
    /// come from the caller so that days match the person's own clock.
    pub fn usage_report(&self, now_ms: u64, days: u32, tz_offset_min: i64) -> UsageReport {
        let days = days.clamp(1, 90) as i64;
        let today = day_index(now_ms, tz_offset_min);
        let first_day = today - (days - 1);
        let mut per_day: BTreeMap<i64, UsageTotals> = (first_day..=today).map(|d| (d, UsageTotals::default())).collect();
        let mut total = UsageTotals::default();
        let mut models: BTreeMap<String, UsageTotals> = BTreeMap::new();
        let mut bots: BTreeMap<String, UsageTotals> = BTreeMap::new();
        let mut first_ts: Option<u64> = None;

        for r in self.usage_records() {
            let d = day_index(r.ts, tz_offset_min);
            if d < first_day || d > today {
                continue;
            }
            per_day.entry(d).or_default().add(&r.usage);
            total.add(&r.usage);
            models.entry(r.model.clone()).or_default().add(&r.usage);
            bots.entry(r.bot_id.clone()).or_default().add(&r.usage);
            first_ts = Some(first_ts.map_or(r.ts, |f| f.min(r.ts)));
        }

        let names: BTreeMap<String, String> = self.list_bots().into_iter().map(|b| (b.id, b.name)).collect();
        let mut by_model: Vec<UsageGroup> = models.into_iter().map(|(k, t)| UsageGroup { label: k.clone(), key: k, totals: t }).collect();
        let mut by_bot: Vec<UsageGroup> = bots
            .into_iter()
            .map(|(k, t)| UsageGroup { label: names.get(&k).cloned().unwrap_or_else(|| "A deleted bot".into()), key: k, totals: t })
            .collect();
        by_model.sort_by(|a, b| b.totals.total.cmp(&a.totals.total));
        by_bot.sort_by(|a, b| b.totals.total.cmp(&a.totals.total));

        UsageReport {
            days: per_day.into_iter().map(|(d, totals)| DayUsage { date: date_label(d), totals }).collect(),
            total,
            by_model,
            by_bot,
            first_ts,
        }
    }

    /// Forgets all recorded usage.
    pub fn clear_usage(&self) -> Result<()> {
        match fs::remove_file(self.usage_path()) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_right() {
        assert_eq!(date_label(0), "1970-01-01");
        assert_eq!(date_label(19_723), "2024-01-01");
        assert_eq!(date_label(19_782), "2024-02-29");
        assert_eq!(date_label(-1), "1969-12-31");
    }

    #[test]
    fn local_day_follows_the_time_zone() {
        // 2024-01-01 22:00 UTC is already the 2nd in Karachi (UTC+5).
        let ts = 19_723 * 86_400_000 + 22 * 3_600_000;
        assert_eq!(date_label(day_index(ts, 0)), "2024-01-01");
        assert_eq!(date_label(day_index(ts, 300)), "2024-01-02");
        assert_eq!(date_label(day_index(ts, -300)), "2024-01-01");
    }
}
