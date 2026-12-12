//! A Workflow's schedule: it makes a Card now and then, such as a weekly article or a monthly
//! close. Dates are UTC. The time comes from the clock port, so a missed schedule is known by
//! comparing with it: a schedule that was due while the app was closed makes one Card, and the
//! next date is the next one still to come. A paused schedule makes nothing, and resuming does
//! not make up what was skipped. A scheduled Card follows its Workflow like any other and
//! passes through the same approvals.

use serde::{Deserialize, Serialize};

use crate::placement::Placement;
use crate::{BoardState, Card, CardId, CardKind, Engine, EngineError, Event, IssueMirror, IssueState, Phase, Status, TimelineKind};

/// Scheduled Cards live in their own id space, above the test Cards.
pub const SCHEDULED_ID_BASE: CardId = 3_000_000_000_000;

const DAY: u64 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Every {
    Daily,
    Weekly,
    Monthly,
}

impl Every {
    pub fn as_str(self) -> &'static str {
        match self {
            Every::Daily => "daily",
            Every::Weekly => "weekly",
            Every::Monthly => "monthly",
        }
    }
}

/// The `[workflows.<name>.schedule]` table of `workflow.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    pub every: Every,
    /// The title of each Card it creates.
    pub title: String,
    /// The Card's text: what the person or agent is to do.
    #[serde(default)]
    pub brief: String,
    /// The first date, `YYYY-MM-DD` (UTC). Absent: one period after the board first sees it.
    pub starts: Option<String>,
}

/// What the board keeps about one Workflow's schedule between runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleState {
    /// The first date; every later date counts from it.
    pub anchor: u64,
    pub next_due: u64,
    pub paused: bool,
    pub last_created: Option<u64>,
}

/// What the app shows for a Workflow's schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleSummary {
    pub every: String,
    pub title: String,
    pub paused: bool,
    /// Unix seconds of the next date a Card is made.
    pub next_due: u64,
}

impl Schedule {
    pub fn problem(&self) -> Option<String> {
        if self.title.trim().is_empty() {
            return Some("a schedule needs a title for the Cards it creates.".into());
        }
        match &self.starts {
            Some(s) if parse_date(s).is_none() => Some(format!("starts = \"{s}\" is not a date. Fix: write it as YYYY-MM-DD.")),
            _ => None,
        }
    }

    fn anchor(&self, now: u64) -> u64 {
        self.starts.as_deref().and_then(parse_date).unwrap_or_else(|| self.occurrence(now, 1))
    }

    /// The `n`th date counting from `anchor` (0 is the anchor).
    fn occurrence(&self, anchor: u64, n: u64) -> u64 {
        match self.every {
            Every::Daily => anchor + n * DAY,
            Every::Weekly => anchor + n * 7 * DAY,
            Every::Monthly => {
                let (y, m, d) = civil(anchor / DAY);
                let months = (y * 12 + (m as i64 - 1)) + n as i64;
                let (y, m) = (months.div_euclid(12), months.rem_euclid(12) as u32 + 1);
                (days_from_civil(y, m, d.min(days_in_month(y, m))) as u64) * DAY + anchor % DAY
            }
        }
    }

    /// The first date after `now`.
    fn after(&self, anchor: u64, now: u64) -> u64 {
        let mut n = match self.every {
            Every::Daily => now.saturating_sub(anchor) / DAY,
            Every::Weekly => now.saturating_sub(anchor) / (7 * DAY),
            Every::Monthly => now.saturating_sub(anchor) / (31 * DAY),
        };
        while self.occurrence(anchor, n) <= now {
            n += 1;
        }
        self.occurrence(anchor, n)
    }
}

impl Engine {
    /// The folder the shell's schedule clock ticks for: the Project the board last worked in.
    pub fn schedule_target(&self) -> Option<String> {
        self.project_folder.clone().or_else(|| self.state.project.as_ref().map(|p| p.folder.clone()))
    }

    /// The schedule of a Workflow as it stands: from the board's record, or what it would be the
    /// first time the clock is read.
    pub(crate) fn schedule_summary(&self, name: &str, schedule: &Schedule) -> ScheduleSummary {
        let now = self.ports.clock.now_unix();
        let st = self.state.schedules.get(name);
        let next_due = match st {
            Some(s) if s.paused && s.next_due <= now => schedule.after(s.anchor, now),
            Some(s) => s.next_due,
            None => schedule.anchor(now),
        };
        ScheduleSummary {
            every: schedule.every.as_str().into(),
            title: schedule.title.clone(),
            paused: st.is_some_and(|s| s.paused),
            next_due,
        }
    }

    /// Make a Card for every Workflow whose schedule is due, one each however many times passed.
    pub(crate) fn run_schedules(&self, next: &mut BoardState, repo: &str) -> Result<Vec<Event>, EngineError> {
        let file = self.project_workflows(repo)?;
        let now = self.ports.clock.now_unix();
        let mut events = vec![];
        for (name, workflow) in &file.workflows {
            let Some(schedule) = &workflow.schedule else { continue };
            let st = next.schedules.entry(name.clone()).or_insert_with(|| {
                let anchor = schedule.anchor(now);
                ScheduleState { anchor, next_due: anchor, paused: false, last_created: None }
            });
            if st.next_due > now {
                continue;
            }
            st.next_due = schedule.after(st.anchor, now);
            if st.paused {
                continue;
            }
            st.last_created = Some(now);
            let id = next
                .cards
                .iter()
                .map(|c| c.id)
                .filter(|id| *id >= SCHEDULED_ID_BASE)
                .max()
                .map_or(SCHEDULED_ID_BASE, |m| m + 1);
            let card = Card {
                id,
                title: schedule.title.clone(),
                phase: Phase::inbox(),
                waiting: false,
                status: Status::Idle,
                kind: CardKind::Idea,
                created_at: now,
            };
            next.cards.push(card.clone());
            next.github.issues.insert(
                id,
                IssueMirror { body: schedule.brief.clone(), synced_body: schedule.brief.clone(), state: IssueState::Open, ..Default::default() },
            );
            next.workflows.insert(name.clone(), workflow.clone());
            next.placements.insert(
                id,
                Placement { workflow: name.clone(), phase: Phase::inbox().to_string(), step: None, waiting: false, pinned: None, pinned_skills: Default::default(), skills_read: false, pinned_instructions: None },
            );
            next.scheduled_cards.insert(id, name.clone());
            self.record(next, id, TimelineKind::Captured, format!("Created by the schedule of the {name} Workflow"));
            events.push(Event::ScheduledCardCreated { card, workflow: name.clone() });
        }
        Ok(events)
    }

    pub(crate) fn set_schedule_paused(
        &self,
        next: &mut BoardState,
        repo: &str,
        workflow: &str,
        paused: bool,
    ) -> Result<Vec<Event>, EngineError> {
        let now = self.ports.clock.now_unix();
        let schedule = self.project_workflows(repo)?.workflows.get(workflow).and_then(|w| w.schedule.clone()).ok_or_else(|| {
            EngineError::Invalid(format!(
                "the {workflow} Workflow has no schedule. Fix: add a [workflows.{workflow}.schedule] table."
            ))
        })?;
        let st = next.schedules.entry(workflow.to_string()).or_insert_with(|| {
            let anchor = schedule.anchor(now);
            ScheduleState { anchor, next_due: anchor, paused, last_created: None }
        });
        st.paused = paused;
        if !paused && st.next_due <= now {
            st.next_due = schedule.after(st.anchor, now);
        }
        Ok(vec![Event::SchedulePaused { workflow: workflow.to_string(), paused }])
    }
}

fn parse_date(s: &str) -> Option<u64> {
    let mut p = s.split('-');
    let (y, m, d) = (p.next()?.parse::<i64>().ok()?, p.next()?.parse::<u32>().ok()?, p.next()?.parse::<u32>().ok()?);
    if p.next().is_some() || !(1..=12).contains(&m) || d == 0 || d > days_in_month(y, m) || y < 1970 {
        return None;
    }
    Some(days_from_civil(y, m, d) as u64 * DAY)
}

fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil(days: u64) -> (i64, u32, u32) {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}
