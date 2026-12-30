/* The workout list: each workout_session record in a records_list result,
   with its time, length, results, and the totals its source reported. */

/* A total's name and value, such as ["Average heart rate", "168 bpm"]. A time
   in seconds is a clock time, such as 5:00 for 300 s. */
function total(summary) {
  var name = words(summary.summary_type) || "Total";
  var value = summary.standard_value;
  var unit = summary.standard_unit || "";
  if (unit === "s" && typeof value === "number") return [name, clock(value)];
  return [name, number(value) + (unit ? " " + unit : "")];
}

function totals(list) {
  return (Array.isArray(list) ? list : [])
    .filter(function (summary) {
      return summary && typeof summary === "object";
    })
    .map(total);
}

/* A workout's length in words: 45 s, 23 min, or 1 h 5 min. */
function length(seconds) {
  var whole = Math.round(seconds);
  if (whole < 60) return whole + " s";
  var minutes = Math.round(whole / 60);
  if (minutes < 60) return minutes + " min";
  return Math.floor(minutes / 60) + " h " + (minutes % 60) + " min";
}

function workout(list, record) {
  var data = record.data || {};
  var item = add(list, "li", null, "item");
  var title = data.name || words(data.activity_type) || words(data.sport) || "Workout";
  add(item, "h2", record.is_deleted ? title + " (deleted)" : title);
  var start = Date.parse(data.start_at);
  var end = Date.parse(data.end_at);
  var time = when(data.start_at);
  if (!isNaN(start) && !isNaN(end) && end >= start) time += " · " + length((end - start) / 1000);
  add(item, "p", time);
  if (data.text_result) add(item, "p", data.text_result);
  if (Array.isArray(data.sets) && data.sets.length > 0) add(item, "p", plural(data.sets.length, "strength set", "strength sets"));
  var whole = totals(data.source_reported_summaries);
  if (whole.length > 0) {
    var items = add(item, "ul");
    whole.forEach(function (pair) {
      add(items, "li", pair[0] + ": " + pair[1]);
    });
  }
  var parts = (Array.isArray(data.segments) ? data.segments : []).filter(function (segment) {
    return segment && typeof segment === "object";
  });
  if (parts.length > 0) {
    add(item, "p", "Parts", "note");
    var each = add(item, "ul");
    parts.forEach(function (segment) {
      var text = segment.label || "Unnamed part";
      totals(segment.source_reported_summaries).forEach(function (pair) {
        text += " · " + pair[0] + " " + pair[1];
      });
      add(each, "li", text);
    });
  }
}

function draw(result) {
  var main = page();
  if (result && result.isError) {
    add(main, "h1", "No workouts to show");
    add(main, "p", resultSummary(result));
    return;
  }
  var data = resultData(result);
  var records = data && Array.isArray(data.records) ? data.records : [];
  var workouts = records.filter(function (record) {
    return record && record.record_type === "workout_session";
  });
  add(main, "h1", heading(workouts.length, records.length, data && data.more));
  var list = add(main, "ul");
  workouts.forEach(function (record) {
    workout(list, record);
  });
  var others = records.length - workouts.length;
  if (others > 0) {
    add(main, "p", "The answer also holds " + plural(others, "other record", "other records") + ", which this view does not draw.", "note");
  }
  if (data && data.more === true) {
    add(main, "p", "The record holds more records than this answer shows.", "note");
  }
}

/* The heading. "No workouts" is said only for an answer that holds no
   records and says nothing more exists past its limit. An answer of other
   records may be of another type, and an answer cut off at its limit may
   have left a workout out. */
function heading(workouts, records, more) {
  if (workouts > 0) return plural(workouts, "workout", "workouts");
  if (records === 0 && more === false) return "No workouts";
  return "No workouts in this answer";
}
