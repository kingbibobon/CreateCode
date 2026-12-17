//! Usage dashboard statistics and the 26-week activity heatmap.  Ported from
//! `src/lib/usage.ts` with the same ranges and rounding.

use crate::model::types::{ChatSession, Message};
use chrono::{Datelike, Duration, Local, TimeZone, Timelike};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageRange {
    All,
    Days30,
    Days7,
}

impl UsageRange {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Days30 => "30d",
            Self::Days7 => "7d",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Days30 => "30d",
            Self::Days7 => "7d",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModelUsage {
    pub model: String,
    pub messages: u64,
    pub tokens: u64,
    pub cost: f64,
}

#[derive(Debug, Clone, Default)]
pub struct HeatmapDay {
    pub key: String,
    pub count: u64,
    pub date: i64,
}

#[derive(Debug, Clone, Default)]
pub struct UsageStats {
    pub sessions: u64,
    pub messages: u64,
    pub tokens: u64,
    pub cost: f64,
    pub active_days: u64,
    pub peak_hour: String,
    pub favorite_model: String,
    pub favorite_share: u32,
    pub models: Vec<ModelUsage>,
    pub heatmap: Vec<HeatmapDay>,
    pub busiest_day: u64,
}

const HEATMAP_WEEKS: i64 = 26;

pub fn start_of_day(timestamp: i64) -> i64 {
    let local = Local
        .timestamp_millis_opt(timestamp)
        .single()
        .unwrap_or_else(Local::now);
    local
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|naive| naive.and_local_timezone(Local).single())
        .map(|date| date.timestamp_millis())
        .unwrap_or(timestamp)
}

pub fn day_key(timestamp: i64) -> String {
    let local = Local
        .timestamp_millis_opt(timestamp)
        .single()
        .unwrap_or_else(Local::now);
    format!(
        "{:04}-{:02}-{:02}",
        local.year(),
        local.month(),
        local.day()
    )
}

pub fn range_cutoff(range: UsageRange, now: i64) -> i64 {
    match range {
        UsageRange::All => 0,
        UsageRange::Days7 => start_of_day(now) - 6 * 86_400_000,
        UsageRange::Days30 => start_of_day(now) - 29 * 86_400_000,
    }
}

fn message_time(message: &Message, fallback: i64) -> i64 {
    let created = message.created_at();
    if created > 0 {
        created
    } else {
        fallback
    }
}

fn estimate_tokens(message: &Message) -> u64 {
    let Message::Assistant { data } = message else {
        return 0;
    };
    if let Some(usage) = &data.usage {
        if usage.input.unwrap_or(0) > 0 || usage.output.unwrap_or(0) > 0 {
            return usage.input.unwrap_or(0) + usage.output.unwrap_or(0);
        }
    }
    let text_len = data.content.chars().count() + data.reasoning.chars().count();
    if text_len > 0 {
        (text_len as u64 + 3) / 4
    } else {
        0
    }
}

fn hour_label(hour: u32) -> String {
    if hour == 0 {
        "12 AM".into()
    } else if hour == 12 {
        "12 PM".into()
    } else if hour < 12 {
        format!("{hour} AM")
    } else {
        format!("{} PM", hour - 12)
    }
}

pub fn compute_usage(sessions: &[ChatSession], range: UsageRange, now: i64) -> UsageStats {
    let cutoff = range_cutoff(range, now);
    let filtered: Vec<&ChatSession> = sessions
        .iter()
        .filter(|session| session.updated_at >= cutoff)
        .collect();

    let mut hours = [0u64; 24];
    let mut days: std::collections::BTreeMap<String, HeatmapDay> =
        std::collections::BTreeMap::new();
    let mut models: std::collections::BTreeMap<String, ModelUsage> =
        std::collections::BTreeMap::new();
    let mut tokens = 0u64;
    let mut cost = 0.0;
    let mut message_count = 0u64;
    let mut assistant_count = 0u64;

    for session in &filtered {
        for message in &session.messages {
            let at = message_time(message, session.updated_at);
            if at < cutoff {
                continue;
            }
            message_count += 1;
            let key = day_key(at);
            let entry = days.entry(key.clone()).or_insert_with(|| HeatmapDay {
                key,
                count: 0,
                date: start_of_day(at),
            });
            entry.count += 1;
            let hour = Local
                .timestamp_millis_opt(at)
                .single()
                .map(|date| date.hour())
                .unwrap_or(0) as usize;
            hours[hour] += 1;

            if let Message::Assistant { data } = message {
                assistant_count += 1;
                let message_tokens = estimate_tokens(message);
                tokens += message_tokens;
                let message_cost = data.cost.unwrap_or(0.0);
                cost += message_cost;
                let model = data.model.as_deref().unwrap_or("").trim();
                if model.is_empty() {
                    continue;
                }
                let entry = models
                    .entry(model.to_string())
                    .or_insert_with(|| ModelUsage {
                        model: model.to_string(),
                        ..ModelUsage::default()
                    });
                entry.messages += 1;
                entry.tokens += message_tokens;
                entry.cost += message_cost;
            }
        }
    }

    let mut ranked: Vec<ModelUsage> = models.into_values().collect();
    ranked.sort_by(|a, b| {
        b.tokens
            .cmp(&a.tokens)
            .then(b.messages.cmp(&a.messages))
            .then(a.model.cmp(&b.model))
    });
    let favorite = ranked.first().cloned().unwrap_or_default();

    let mut peak = 0usize;
    for hour in 1..24 {
        if hours[hour] > hours[peak] {
            peak = hour;
        }
    }

    let heatmap = build_heatmap(&days, now);
    let busiest_day = heatmap.iter().map(|day| day.count).max().unwrap_or(0);

    UsageStats {
        sessions: filtered.len() as u64,
        messages: message_count,
        tokens,
        cost,
        active_days: days.len() as u64,
        peak_hour: if message_count > 0 {
            hour_label(peak as u32)
        } else {
            "—".into()
        },
        favorite_model: if favorite.model.is_empty() {
            "—".into()
        } else {
            favorite.model.clone()
        },
        favorite_share: if assistant_count > 0 {
            ((favorite.messages as f64 / assistant_count as f64) * 100.0).round() as u32
        } else {
            0
        },
        models: ranked,
        heatmap,
        busiest_day,
    }
}

fn build_heatmap(
    counts: &std::collections::BTreeMap<String, HeatmapDay>,
    now: i64,
) -> Vec<HeatmapDay> {
    let today = Local
        .timestamp_millis_opt(start_of_day(now))
        .single()
        .unwrap_or_else(Local::now);
    let today = today.date_naive();
    let back = today.weekday().num_days_from_sunday() as i64 + (HEATMAP_WEEKS - 1) * 7;
    let start = today
        .checked_sub_signed(Duration::days(back))
        .unwrap_or(today);

    let mut out = Vec::with_capacity((HEATMAP_WEEKS * 7) as usize);
    for index in 0..HEATMAP_WEEKS * 7 {
        let date = start
            .checked_add_signed(Duration::days(index))
            .unwrap_or(start);
        let key = format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day());
        let timestamp = date
            .and_hms_opt(0, 0, 0)
            .and_then(|naive| naive.and_local_timezone(Local).single())
            .map(|date| date.timestamp_millis())
            .unwrap_or(0);
        out.push(counts.get(&key).cloned().unwrap_or(HeatmapDay {
            key,
            count: 0,
            date: timestamp,
        }));
    }
    out
}

pub fn format_tokens(value: u64) -> String {
    crate::model::conversation::format_tokens(value)
}

pub fn short_model_name(model: &str) -> String {
    crate::model::providers::short_model_name(model)
}

pub fn format_credits(value: f64) -> String {
    if value <= 0.0 {
        return "—".into();
    }
    if value < 0.01 {
        format!("{:.4}", value)
    } else if value < 1.0 {
        format!("{:.3}", value)
    } else {
        format!("{:.2}", value)
    }
}
