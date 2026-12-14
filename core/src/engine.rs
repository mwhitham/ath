//! One request in, one answer out: the operations the native program and the
//! WebAssembly build share (D312).
//!
//! A request is a JSON object with `op` and its inputs. The answer is a JSON
//! object with `ok: true` and `result`, or `ok: false` and `error`. Every
//! operation is pure: it reads only its request.
//!
//! - `version`: the record format version, the SQL schema step, and the
//!   software version of this build (D366).
//! - `model.validate`: the Rust validator's verdict on JSON text with a
//!   published shape (`schema`, `json_text`).
//! - `save.statements`: the exact statements that store a record's current
//!   state (`record_id`, `record_type`, `record_json`, optional
//!   `sql_schema_version`).
//! - `thresholds.<operation>`: one threshold method or maximum heart-rate
//!   estimate on plain inputs, named as in `thresholds`.

use serde::Serialize;

use crate::json::{self, Value};
use crate::model::{RecordData, RecordType};
use crate::thresholds as t;

fn ok<T: Serialize>(result: &T) -> Value {
    serde_json::json!({ "ok": true, "result": json::to_value(result) })
}

fn failed(message: impl Into<String>) -> Value {
    serde_json::json!({ "ok": false, "error": message.into() })
}

/// The validator's verdict: `valid`, the issues, and the output text the
/// shape would store.
pub fn verdict(name: &str, text: &str) -> Result<Value, String> {
    let schema = crate::model::registry::shape(name).ok_or_else(|| format!("no published shape named {name}"))?;
    let value = json::parse(text).map_err(|error| format!("not valid JSON: {error}"))?;
    let issues = schema.issues(&value);
    let valid = issues.is_empty();
    let output_text = if valid { Value::String(json::to_string(&schema.output(&value))) } else { Value::Null };
    Ok(serde_json::json!({
        "valid": valid,
        "issues": issues.iter().map(|issue| issue.to_json()).collect::<Vec<_>>(),
        "output_text": output_text,
    }))
}

fn text<'a>(request: &'a Value, key: &str) -> Result<&'a str, String> {
    request.get(key).and_then(Value::as_str).ok_or_else(|| format!("the request needs {key}"))
}

fn efforts(request: &Value) -> Result<Vec<t::BestEffort>, String> {
    let items = request.get("efforts").and_then(Value::as_array).ok_or("the request needs efforts")?;
    items
        .iter()
        .map(|item| {
            Ok(t::BestEffort {
                duration_s: item.get("duration_s").and_then(Value::as_f64).ok_or("an effort needs duration_s")?,
                mean: item.get("mean").and_then(Value::as_f64).ok_or("an effort needs mean")?,
            })
        })
        .collect()
}

fn pairs(request: &Value, key: &str) -> Result<Vec<(i64, f64)>, String> {
    let items = request.get(key).and_then(Value::as_array).ok_or_else(|| format!("the request needs {key}"))?;
    items
        .iter()
        .map(|pair| match (pair.get(0).and_then(Value::as_i64), pair.get(1).and_then(Value::as_f64)) {
            (Some(offset), Some(value)) => Ok((offset, value)),
            _ => Err(format!("{key} holds [offset_ms, value] pairs")),
        })
        .collect()
}

fn number(request: &Value, key: &str) -> Result<f64, String> {
    request.get(key).and_then(Value::as_f64).ok_or_else(|| format!("the request needs {key}"))
}

fn threshold(operation: &str, request: &Value) -> Result<Value, String> {
    fn answer<T: Serialize>(result: Result<T, t::ThresholdError>) -> Value {
        match result {
            Ok(result) => ok(&result),
            Err(error) => failed(error.to_string()),
        }
    }
    Ok(match operation {
        t::CRITICAL_POWER_LINEAR_WORK_TIME => answer(t::critical_power_linear_work_time(&efforts(request)?)),
        t::CRITICAL_POWER_LINEAR_INVERSE_TIME => answer(t::critical_power_linear_inverse_time(&efforts(request)?)),
        t::CRITICAL_POWER_HYPERBOLIC => answer(t::critical_power_hyperbolic(&efforts(request)?)),
        t::CRITICAL_POWER_THREE_PARAMETER => answer(t::critical_power_three_parameter(&efforts(request)?)),
        t::CRITICAL_SPEED_LINEAR_DISTANCE_TIME => answer(t::critical_speed_linear_distance_time(&efforts(request)?)),
        t::CRITICAL_SPEED_LINEAR_INVERSE_TIME => answer(t::critical_speed_linear_inverse_time(&efforts(request)?)),
        t::CRITICAL_SPEED_HYPERBOLIC => answer(t::critical_speed_hyperbolic(&efforts(request)?)),
        t::CRITICAL_SPEED_THREE_PARAMETER => answer(t::critical_speed_three_parameter(&efforts(request)?)),
        t::FRACTION_OF_BEST_20_MINUTE_POWER => answer(t::fraction_of_best_20_minute_power(
            request.get("best_mean").and_then(Value::as_f64),
            number(request, "fraction")?,
        )),
        t::FRACTION_OF_BEST_8_MINUTE_POWER => answer(t::fraction_of_best_8_minute_power(
            request.get("best_mean").and_then(Value::as_f64),
            number(request, "fraction")?,
        )),
        t::THREE_MINUTE_ALL_OUT_CYCLING_TEST => answer(t::three_minute_all_out_cycling_test(
            &pairs(request, "power")?,
            number(request, "interval_ms")? as i64,
            text(request, "resistance_mode")?,
        )),
        t::THREE_MINUTE_ALL_OUT_ROWING_TEST => answer(t::three_minute_all_out_rowing_test(
            &pairs(request, "power")?,
            number(request, "interval_ms")? as i64,
        )),
        t::THREE_MINUTE_ALL_OUT_RUNNING_TEST => answer(t::three_minute_all_out_running_test(
            &pairs(request, "distance")?,
            number(request, "interval_ms")? as i64,
        )),
        t::THIRTY_MINUTE_RUNNING_TIME_TRIAL => answer(t::thirty_minute_running_time_trial(
            &pairs(request, "distance")?,
            number(request, "distance_interval_ms")? as i64,
            &pairs(request, "heart_rate")?,
            number(request, "heart_rate_interval_ms")? as i64,
        )),
        t::CRITICAL_SWIM_SPEED_400_AND_200_M => {
            let swim = |key: &str| -> Result<t::Swim, String> {
                let item = request.get(key).ok_or_else(|| format!("the request needs {key}"))?;
                Ok(t::Swim {
                    distance_m: number(item, "distance_m")?,
                    elapsed_s: number(item, "elapsed_s")?,
                    start_ms: number(item, "start_ms")? as i64,
                })
            };
            answer(t::critical_swim_speed_400_and_200_m(swim("swim_400")?, swim("swim_200")?))
        }
        t::BEST_1_SECOND_POWER | t::BEST_5_SECOND_POWER => {
            let items = request.get("recordings").and_then(Value::as_array).ok_or("the request needs recordings")?;
            let recordings = items
                .iter()
                .map(|item| {
                    Ok(t::PowerRecording {
                        readings: pairs(item, "readings")?,
                        interval_ms: number(item, "interval_ms")? as i64,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            if operation == t::BEST_1_SECOND_POWER {
                answer(t::best_1_second_power(&recordings))
            } else {
                answer(t::best_5_second_power(&recordings))
            }
        }
        t::AGE_FORMULA_208_MINUS_0_7_AGE => {
            let birth_year = request.get("birth_year").and_then(Value::as_i64).map(|year| year as i32);
            match t::age_formula_208_minus_0_7_age(birth_year, number(request, "estimate_year")? as i32) {
                Ok(result) => ok(&result),
                Err(refusal) => serde_json::json!({ "ok": false, "error": json::to_value(&refusal) }),
            }
        }
        other => failed(format!("unknown threshold operation {other}")),
    })
}

/// Answer one request.
pub fn call(request: &Value) -> Value {
    let Some(op) = request.get("op").and_then(Value::as_str) else {
        return failed("the request needs op");
    };
    let answer = match op {
        "version" => Ok(serde_json::json!({
            "ok": true,
            "result": {
                "athleticstandard_version": crate::model::ATHLETIC_STANDARD_VERSION,
                "sql_schema_version": crate::save::SQL_SCHEMA_VERSION,
                "software_version": crate::model::SOFTWARE_VERSION,
            }
        })),
        "model.validate" => text(request, "schema")
            .and_then(|schema| Ok((schema, text(request, "json_text")?)))
            .and_then(|(schema, json_text)| verdict(schema, json_text))
            .map(|verdict| ok(&verdict)),
        "save.statements" => save_statements(request),
        other => match other.strip_prefix("thresholds.") {
            Some(operation) => threshold(operation, request),
            None => Err(format!("unknown operation {other}")),
        },
    };
    answer.unwrap_or_else(failed)
}

fn save_statements(request: &Value) -> Result<Value, String> {
    let record_type = text(request, "record_type")?;
    let record_type = RecordType::parse(record_type).ok_or_else(|| format!("unknown record type {record_type}"))?;
    let record_json = text(request, "record_json")?;
    let value = json::parse(record_json).map_err(|error| format!("not valid JSON: {error}"))?;
    let data = RecordData::decode(record_type, &value).map_err(|error| format!("{error:?}"))?;
    let step = request
        .get("sql_schema_version")
        .and_then(Value::as_u64)
        .map_or(crate::save::SQL_SCHEMA_VERSION, |step| step as u32);
    let layout = crate::save::Layout { sql_schema_version: step };
    let statements = crate::save::save_statements(layout, text(request, "record_id")?, &data, record_json)?;
    Ok(ok(&statements))
}

/// Answer a request given as JSON text, as the WebAssembly build is called.
pub fn call_text(request: &str) -> String {
    let answer = match json::parse(request) {
        Ok(request) => call(&request),
        Err(error) => failed(format!("the request is not valid JSON: {error}")),
    };
    json::to_string(&answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_answered_or_refused_plainly() {
        let answer = call_text(r#"{"op":"version"}"#);
        assert!(answer.contains(r#""ok":true"#), "{answer}");
        assert!(
            answer.contains(&format!(r#""athleticstandard_version":"{}""#, crate::model::ATHLETIC_STANDARD_VERSION)),
            "{answer}"
        );
        assert!(answer.contains(&format!(r#""software_version":"{}""#, crate::model::SOFTWARE_VERSION)), "{answer}");
        let fit = call_text(
            r#"{"op":"thresholds.critical_power_linear_work_time","efforts":[
                {"duration_s":180,"mean":360},{"duration_s":420,"mean":298},
                {"duration_s":720,"mean":278},{"duration_s":1200,"mean":266}]}"#,
        );
        assert!(fit.contains(r#""threshold_power":249.3354"#), "{fit}");
        assert!(call_text("not json").contains(r#""ok":false"#));
        assert!(call_text(r#"{"op":"nothing"}"#).contains("unknown operation nothing"));
    }
}
