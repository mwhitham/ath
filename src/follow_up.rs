//! Follow-up questions (3.0.0 spec section 8, D297, D298).
//!
//! For every field, `ath log` fills in what measured data or saved preferences
//! show, and asks for the rest. It says how many questions there are, lets the
//! athlete skip any, and shows a preview before anything is saved. A skipped
//! answer leaves its field empty; it is never filled with a guess. When the
//! athlete chose `ask_none`, an agent may answer an assumable question from
//! context, and the value is labelled as assumed.
//!
//! This module holds the questions, how an answer is read, and the plain-text
//! readers that ask them: a lift with a one-rep maximum, an injury or illness,
//! and the machine of a workout that names a sport.

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::json::{self, Value};
use crate::model::*;

/// One question the athlete may answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Question {
    /// A stable name for `--answer <id>=<value>`.
    pub id: String,
    /// The question in plain words.
    pub question: String,
    /// The answers it accepts. Empty means a date, written YYYY-MM-DD.
    pub choices: Vec<String>,
    /// What the answer fills in.
    pub fills: String,
    /// Whether the answer changes which records are saved. `ask_required_only`
    /// asks only these.
    pub required: bool,
    /// Whether an agent may answer it from context when the athlete chose
    /// `ask_none`. The value is then labelled as assumed.
    pub assumable: bool,
}

impl Question {
    fn choice(id: &str, question: &str, choices: &[&str], fills: &str, required: bool, assumable: bool) -> Self {
        Question {
            id: id.into(),
            question: question.into(),
            choices: choices.iter().map(|choice| choice.to_string()).collect(),
            fills: fills.into(),
            required,
            assumable,
        }
    }
}

/// How a question was settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerBasis {
    /// The athlete answered.
    Answered,
    /// An agent assumed it from context, because the athlete chose not to be asked.
    Assumed,
}

/// One settled question, for the preview.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Settled {
    pub id: String,
    pub value: String,
    pub basis: AnswerBasis,
}

/// What the person writing supplied: answers, and assumptions an agent made.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Answers {
    pub answers: Vec<(String, String)>,
    pub assumed: Vec<(String, String)>,
}

/// The questions of one plan and how each one ended.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Asked {
    /// Questions still open after preferences and answers.
    pub open: Vec<Question>,
    /// Questions answered or assumed.
    pub settled: Vec<Settled>,
    /// Questions the athlete's preference left out; their fields stay empty.
    pub not_asked: Vec<String>,
}

/// The athlete's choice of how many questions to ask (D297).
pub fn follow_up_preference(connection: &Connection) -> Result<FollowUpQuestions> {
    Ok(preferences(connection)?
        .and_then(|preferences| preferences.follow_up_questions)
        .unwrap_or(FollowUpQuestions::AskAll))
}

/// The saved preferences on the current athlete profile, if any.
pub fn preferences(connection: &Connection) -> Result<Option<AthletePreferences>> {
    let text: Option<String> = connection
        .query_row(
            "SELECT record_revisions.record_json FROM records
             JOIN record_revisions ON record_revisions.record_id = records.record_id
              AND record_revisions.revision = records.current_revision
             WHERE records.record_type = 'athlete_profile' AND records.is_deleted = 0
             ORDER BY records.created_at, records.record_id LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let Some(text) = text else { return Ok(None) };
    let value = json::parse(&text).map_err(|error| Error::other(error.message))?;
    Ok(match RecordData::decode(RecordType::AthleteProfile, &value)? {
        RecordData::AthleteProfile(profile) => profile.preferences,
        _ => None,
    })
}

/// The athlete's default time zone, if the profile names one.
pub fn default_time_zone(connection: &Connection) -> Result<Option<String>> {
    Ok(connection
        .query_row(
            "SELECT athlete_profile.default_time_zone FROM athlete_profile
             JOIN records ON records.record_id = athlete_profile.record_id
             WHERE records.is_deleted = 0 ORDER BY records.created_at LIMIT 1",
            [],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten())
}

/// Settle each question from the answers, then apply the preference to what
/// is left. Returns the value for each settled ID.
/// A settled question: its ID, its value, and how it was settled.
pub type SettledValue = (String, String, AnswerBasis);

pub fn settle(
    questions: Vec<Question>,
    answers: &Answers,
    preference: FollowUpQuestions,
) -> Result<(Asked, Vec<SettledValue>)> {
    let mut asked = Asked::default();
    let mut values = Vec::new();
    for (id, _) in answers.answers.iter().chain(&answers.assumed) {
        if !questions.iter().any(|question| &question.id == id) {
            return Err(Error::refused(format!("there is no follow-up question named {id}")));
        }
    }
    for question in questions {
        let answered = answers.answers.iter().find(|(id, _)| *id == question.id);
        let assumed = answers.assumed.iter().find(|(id, _)| *id == question.id);
        let (value, basis) = match (answered, assumed) {
            (Some((_, value)), _) => (value.clone(), AnswerBasis::Answered),
            (None, Some((_, value))) => {
                if !question.assumable {
                    return Err(Error::refused(format!(
                        "{} cannot be assumed; it changes what is saved, so only the athlete can answer it",
                        question.id
                    )));
                }
                if preference != FollowUpQuestions::AskNone {
                    return Err(Error::refused(format!(
                        "{} can be assumed only when the athlete chose not to be asked (ask_none)",
                        question.id
                    )));
                }
                (value.clone(), AnswerBasis::Assumed)
            }
            (None, None) => {
                let asks = match preference {
                    FollowUpQuestions::AskAll => true,
                    FollowUpQuestions::AskRequiredOnly => question.required,
                    FollowUpQuestions::AskNone => false,
                };
                if asks {
                    asked.open.push(question);
                } else {
                    asked.not_asked.push(question.id);
                }
                continue;
            }
        };
        let value = value.trim().to_lowercase();
        let accepted = if question.choices.is_empty() {
            crate::model::time::is_calendar_date(&value)
        } else {
            question.choices.contains(&value)
        };
        if !accepted {
            let wanted = if question.choices.is_empty() {
                "a date, YYYY-MM-DD".to_string()
            } else {
                question.choices.join(", ")
            };
            return Err(Error::refused(format!("{} takes {wanted}, not {value}", question.id)));
        }
        asked.settled.push(Settled { id: question.id.clone(), value: value.clone(), basis });
        values.push((question.id, value, basis));
    }
    Ok((asked, values))
}

pub fn value_of<'a>(values: &'a [SettledValue], id: &str) -> Option<&'a str> {
    values.iter().find(|(found, _, _)| found == id).map(|(_, value, _)| value.as_str())
}

// ---- Reading plain text -----------------------------------------------------

fn words_of(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '.' && c != '-')
        .filter(|word| !word.is_empty())
        .map(|word| word.trim_matches('.').to_lowercase())
        .collect()
}

/// A lift with a one-rep maximum, such as "405 lb back squat one-rep max".
#[derive(Debug, Clone, PartialEq)]
pub struct LiftEntry {
    pub weight: f64,
    pub weight_unit: &'static str,
    pub weight_kg: f64,
    pub movement: String,
}

const ONE_REP_PHRASES: [&str; 6] = ["one-rep max", "one rep max", "1-rep max", "1 rep max", "1rm", "one-rep maximum"];
const FILLER_WORDS: [&str; 10] = ["i", "just", "did", "a", "an", "hit", "my", "new", "got", "made"];

/// The pounds-to-kilograms factor: exact by definition.
pub const KG_PER_LB: f64 = 0.453_592_37;

pub fn read_lift(text: &str) -> Option<LiftEntry> {
    let lower = text.to_lowercase();
    let phrase = ONE_REP_PHRASES.iter().find(|phrase| lower.contains(*phrase))?;
    let without = lower.replace(phrase, " ");
    let words = words_of(&without);
    let mut weight = None;
    let mut unit = None;
    let mut used = Vec::new();
    for (index, word) in words.iter().enumerate() {
        let (number, attached) = match word.find(|c: char| c.is_alphabetic()) {
            Some(at) => (&word[..at], Some(&word[at..])),
            None => (word.as_str(), None),
        };
        let Ok(value) = number.parse::<f64>() else { continue };
        if value.is_nan() || value <= 0.0 {
            continue;
        }
        let next = attached.map(str::to_string).or_else(|| words.get(index + 1).cloned());
        let found = match next.as_deref() {
            Some("lb" | "lbs" | "pound" | "pounds") => "lb",
            Some("kg" | "kgs" | "kilo" | "kilos" | "kilograms") => "kg",
            _ => continue,
        };
        weight = Some(value);
        unit = Some(found);
        used.push(index);
        if attached.is_none() {
            used.push(index + 1);
        }
        break;
    }
    let (weight, unit) = (weight?, unit?);
    let movement: Vec<&str> = words
        .iter()
        .enumerate()
        .filter(|(index, word)| !used.contains(index) && !FILLER_WORDS.contains(&word.as_str()))
        .map(|(_, word)| word.as_str())
        .collect();
    if movement.is_empty() {
        return None;
    }
    let weight_kg = if unit == "lb" { weight * KG_PER_LB } else { weight };
    Some(LiftEntry { weight, weight_unit: unit, weight_kg, movement: movement.join(" ") })
}

/// An injury or illness, such as "left knee pain since Tuesday".
#[derive(Debug, Clone, PartialEq)]
pub struct ProblemEntry {
    pub report_type: AthleteReportType,
    pub body_region: Option<String>,
    pub side: Option<Side>,
    pub onset: Option<Onset>,
    /// The day the text names, such as "since Tuesday", as a calendar date.
    pub onset_date: Option<String>,
}

const INJURY_WORDS: [&str; 10] =
    ["pain", "painful", "hurts", "hurt", "injury", "injured", "sprain", "sprained", "strain", "tweaked"];
const ILLNESS_WORDS: [&str; 9] = ["sick", "ill", "illness", "flu", "fever", "cold", "unwell", "covid", "virus"];
const BODY_REGIONS: [&str; 20] = [
    "knee",
    "ankle",
    "shoulder",
    "back",
    "hip",
    "wrist",
    "elbow",
    "hamstring",
    "calf",
    "achilles",
    "neck",
    "foot",
    "shin",
    "quad",
    "groin",
    "hand",
    "finger",
    "toe",
    "ribs",
    "chest",
];

/// Read an injury or illness. `today` is the athlete's calendar date of the
/// entry, used for "since Tuesday" and "yesterday".
pub fn read_problem(text: &str, today: &str) -> Option<ProblemEntry> {
    let words = words_of(text);
    let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    let region = words.iter().find(|word| BODY_REGIONS.contains(&word.as_str())).cloned();
    let report_type = if has(&INJURY_WORDS) && region.is_some() {
        AthleteReportType::Injury
    } else if has(&ILLNESS_WORDS) && region.is_none() {
        AthleteReportType::Illness
    } else {
        return None;
    };
    let side = match (
        words.iter().any(|w| w == "left"),
        words.iter().any(|w| w == "right"),
        words.iter().any(|w| w == "both"),
    ) {
        (_, _, true) | (true, true, _) => Some(Side::Both),
        (true, false, _) => Some(Side::Left),
        (false, true, _) => Some(Side::Right),
        _ => None,
    };
    let onset = if words.iter().any(|w| w == "suddenly" || w == "sudden") {
        Some(Onset::Sudden)
    } else if words.iter().any(|w| w == "gradually" || w == "gradual") {
        Some(Onset::Gradual)
    } else {
        None
    };
    let onset_date = onset_date(&words, today);
    Some(ProblemEntry {
        report_type,
        body_region: region,
        side: if report_type == AthleteReportType::Injury { side } else { None },
        onset,
        onset_date,
    })
}

const WEEKDAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

fn onset_date(words: &[String], today: &str) -> Option<String> {
    let (year, month, day) = crate::model::time::parse_calendar_date(today)?;
    let days = crate::model::time::days_from_civil(year as i64, month, day);
    let date_of = |days: i64| {
        let (year, month, day) = crate::model::time::civil_from_days(days);
        crate::model::time::format_date(year, month, day)
    };
    for word in words {
        if crate::model::time::is_calendar_date(word) && word.as_str() <= today {
            return Some(word.clone());
        }
    }
    if words.iter().any(|word| word == "yesterday") {
        return Some(date_of(days - 1));
    }
    if words.iter().any(|word| word == "today" || word == "tonight") {
        return Some(today.to_string());
    }
    // 1970-01-01 was a Thursday, so day 0 has weekday index 3 (Monday is 0).
    let weekday_today = (days.rem_euclid(7) + 3) % 7;
    for word in words {
        if let Some(index) = WEEKDAYS.iter().position(|name| name == word) {
            let back = (weekday_today - index as i64).rem_euclid(7);
            let back = if back == 0 { 7 } else { back };
            return Some(date_of(days - back));
        }
    }
    None
}

/// The open injury or illness report the new one may continue: the latest one
/// of the same type, body region, and side that is not resolved.
pub fn open_problem_report(connection: &Connection, entry: &ProblemEntry) -> Result<Option<(String, String)>> {
    let mut statement = connection.prepare(
        "SELECT records.record_id, record_revisions.record_json FROM records
         JOIN record_revisions ON record_revisions.record_id = records.record_id
          AND record_revisions.revision = records.current_revision
         JOIN athlete_reports ON athlete_reports.record_id = records.record_id
         WHERE records.is_deleted = 0 AND athlete_reports.report_type = ?1
         ORDER BY athlete_reports.reported_at DESC, records.record_id DESC",
    )?;
    let mut rows = statement.query([entry.report_type.as_str()])?;
    while let Some(row) = rows.next()? {
        let record_id: String = row.get(0)?;
        let text: String = row.get(1)?;
        let value = json::parse(&text).map_err(|error| Error::other(error.message))?;
        let region = value.get("body_region").and_then(Value::as_str).map(str::to_lowercase);
        let side = value.get("side").and_then(Value::as_str);
        let status = value.get("problem_status").and_then(Value::as_str);
        let reported = value.get("reported_at").and_then(Value::as_str).unwrap_or_default().to_string();
        if region == entry.body_region && side == entry.side.map(Side::as_str) && status != Some("resolved") {
            // A follow-up names the first report of the problem.
            let first = value.get("first_report_id").and_then(Value::as_str).map_or(record_id, str::to_string);
            return Ok(Some((first, reported)));
        }
    }
    Ok(None)
}

// ---- The questions for each kind of entry -----------------------------------

pub fn lift_questions(entry: &LiftEntry) -> Vec<Question> {
    vec![
        Question::choice(
            "one_full_rep",
            &format!(
                "Was the {} {} {} one full repetition, with no help?",
                entry.weight, entry.weight_unit, entry.movement
            ),
            &["yes", "no"],
            "intensity_reference one_rep_max: saved only after yes",
            true,
            false,
        ),
        Question::choice(
            "plan_from_it",
            &format!("Should this be the {} one-rep max that percentages are planned from?", entry.movement),
            &["yes", "no"],
            "intensity_reference one_rep_max: saved only after yes",
            true,
            false,
        ),
    ]
}

pub fn problem_questions(entry: &ProblemEntry, open: Option<&(String, String)>) -> Vec<Question> {
    let mut questions = Vec::new();
    if let Some((_, reported)) = open {
        let day = &reported[..reported.len().min(10)];
        questions.push(Question::choice(
            "same_problem",
            &format!("Is this the same problem you reported on {day}?"),
            &["yes", "no"],
            "first_report_id and problem_status",
            true,
            false,
        ));
    }
    if entry.onset.is_none() {
        questions.push(Question::choice(
            "onset",
            "Did it start suddenly or gradually?",
            &["sudden", "gradual"],
            "onset",
            false,
            false,
        ));
    }
    if entry.onset_date.is_none() {
        questions.push(Question {
            id: "onset_date".into(),
            question: "What day did it start? Write it as YYYY-MM-DD.".into(),
            choices: Vec::new(),
            fills: "onset_date".into(),
            required: false,
            assumable: false,
        });
    }
    questions.push(Question::choice(
        "training_impact",
        "Over the past 7 days, did you train fully (full), train less (reduced), or not train at all (none)?",
        &["full", "reduced", "none"],
        "training_impact",
        true,
        false,
    ));
    questions
}

pub fn machine_question(index: usize, sport: Sport) -> Question {
    Question::choice(
        &format!("machine_{index}"),
        &format!("Which machine was the {} workout on?", sport.as_str().replace('_', " ")),
        &["none", "treadmill", "stationary_bike", "air_bike", "rowing_machine", "ski_erg", "other"],
        "workout_session machine",
        true,
        true,
    )
}

/// The saved default machine for a sport (D297).
pub fn default_machine(preferences: Option<&AthletePreferences>, sport: Sport) -> Option<MachineDefault> {
    preferences?.machine_defaults.as_ref()?.iter().find(|default| default.sport == sport).cloned()
}

/// Fill a structured workout's machine: the source, the athlete's statement,
/// the saved default, a question, or an assumption, and only then `unknown`
/// (D297). Returns the question to ask when nothing else applies.
pub fn fill_workout_machine(
    data: &mut Value,
    index: usize,
    preferences: Option<&AthletePreferences>,
    values: &[SettledValue],
) -> Option<Question> {
    let Value::Object(fields) = data else { return None };
    let sport = fields.get("sport").and_then(Value::as_str).and_then(Sport::parse)?;
    if fields.contains_key("machine") {
        return None;
    }
    let question = machine_question(index, sport);
    let (machine, details, basis) = if let Some((_, value, basis)) = values.iter().find(|(id, _, _)| *id == question.id)
    {
        let basis = match basis {
            AnswerBasis::Answered => MachineBasis::Athlete,
            AnswerBasis::Assumed => MachineBasis::Assumed,
        };
        (value.clone(), None, basis)
    } else if let Some(default) = default_machine(preferences, sport) {
        (default.machine.as_str().to_string(), default.machine_details, MachineBasis::PreferenceDefault)
    } else {
        // A skipped answer leaves the machine unsaid: unknown, with no basis.
        fields.insert("machine".into(), Value::String(Machine::Unknown.as_str().into()));
        return Some(question);
    };
    fields.insert("machine".into(), Value::String(machine));
    if let Some(details) = details {
        fields.insert("machine_details".into(), json::to_value(&details));
    }
    let basis_value = Value::String(basis.as_str().into());
    match fields.get_mut("field_basis") {
        Some(Value::Object(field_basis)) => {
            field_basis.insert("machine".into(), basis_value);
        }
        _ => {
            let mut field_basis = crate::json::Map::new();
            field_basis.insert("machine".into(), basis_value);
            fields.insert("field_basis".into(), Value::Object(field_basis));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lift_is_read_in_either_order_and_in_either_unit() {
        let lift = read_lift("I just did a 405 lb back squat one-rep max").unwrap();
        assert_eq!((lift.weight, lift.weight_unit, lift.movement.as_str()), (405.0, "lb", "back squat"));
        assert!((lift.weight_kg - 183.704_909_85).abs() < 1e-9);
        let lift = read_lift("Deadlift 1RM 200kg").unwrap();
        assert_eq!((lift.weight, lift.weight_unit, lift.movement.as_str()), (200.0, "kg", "deadlift"));
        assert!(read_lift("back squat 405 lb for 5").is_none(), "not a one-rep max");
        assert!(read_lift("one-rep max day").is_none(), "no weight");
    }

    #[test]
    fn a_problem_is_read_with_its_side_region_and_day() {
        // 2026-08-13 is a Thursday.
        let entry = read_problem("Left knee pain since Tuesday", "2026-08-13").unwrap();
        assert_eq!(entry.report_type, AthleteReportType::Injury);
        assert_eq!(entry.body_region.as_deref(), Some("knee"));
        assert_eq!(entry.side, Some(Side::Left));
        assert_eq!(entry.onset_date.as_deref(), Some("2026-08-11"));
        let ill = read_problem("feeling sick since yesterday", "2026-08-13").unwrap();
        assert_eq!(ill.report_type, AthleteReportType::Illness);
        assert_eq!(ill.onset_date.as_deref(), Some("2026-08-12"));
        assert!(read_problem("sore legs 6/10", "2026-08-13").is_none());
        assert!(read_problem("Felt good today", "2026-08-13").is_none());
        let thursday = read_problem("right ankle sprain thursday", "2026-08-13").unwrap();
        assert_eq!(thursday.onset_date.as_deref(), Some("2026-08-06"), "the Thursday before today");
    }
}
