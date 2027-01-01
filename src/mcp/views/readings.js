/* The readings chart: one chart for each source of a series result, or for
   each recording of a recordings result. A line joins the readings in time
   order. For a series by day, the line joins each day's mean, and a vertical
   bar spans the day's lowest to highest reading. */

/* The SVG namespace, read from the parser so the page names no address. */
var SVG = (function () {
  var holder = document.createElement("div");
  holder.innerHTML = "<svg></svg>";
  return holder.firstChild.namespaceURI;
})();

/* At most this many points are drawn. Longer lines keep each stretch's lowest
   and highest reading. */
var MOST_POINTS = 1200;

function shape(parent, tag, attributes, text) {
  var element = document.createElementNS(SVG, tag);
  Object.keys(attributes).forEach(function (name) {
    element.setAttribute(name, String(attributes[name]));
  });
  if (text !== undefined) element.textContent = String(text);
  parent.appendChild(element);
  return element;
}

function fewer(points) {
  if (points.length <= MOST_POINTS) return points;
  var size = Math.ceil(points.length / (MOST_POINTS / 2));
  var kept = [];
  for (var start = 0; start < points.length; start += size) {
    var stretch = points.slice(start, start + size);
    var low = stretch[0];
    var high = stretch[0];
    stretch.forEach(function (point) {
      if (point.value < low.value) low = point;
      if (point.value > high.value) high = point;
    });
    if (low.time <= high.time) kept.push(low, high);
    else kept.push(high, low);
  }
  return kept;
}

/* The lowest and highest value among the points, with each day's range. A
   loop, because a recording can hold more readings than one call to Math.min
   can take. */
function bounds(points) {
  var lowest = Infinity;
  var highest = -Infinity;
  points.forEach(function (point) {
    var low = point.low !== undefined ? Math.min(point.low, point.value) : point.value;
    var high = point.high !== undefined ? Math.max(point.high, point.value) : point.value;
    if (low < lowest) lowest = low;
    if (high > highest) highest = high;
  });
  return { lowest: lowest, highest: highest };
}

/* A point's time in words: the day of a daily row, or the time of a reading.
   Only the points the chart names get one, because a recording can hold
   100,000 readings. */
function label(series, point) {
  return series.timed ? when(point.time) : point.day;
}

/* What the chart shows, in words: also the chart's text for screen readers. */
function described(series) {
  var found = bounds(series.points);
  var unit = series.unit ? " " + series.unit : "";
  var first = label(series, series.points[0]);
  var last = label(series, series.points[series.points.length - 1]);
  var span = first === last ? first : first + " to " + last;
  return plural(series.points.length, series.one, series.many) + ", " + span + ". Lowest " + number(found.lowest) + unit + ", highest " + number(found.highest) + unit + ".";
}

/* The label under the chart's right end: only the time of day when the
   readings start and end on the same day, so the two labels fit a phone. */
function lastLabel(series) {
  var first = series.points[0];
  var last = series.points[series.points.length - 1];
  if (!series.timed) return last.day;
  var day = function (time) {
    return new Date(time).toLocaleDateString();
  };
  if (day(first.time) !== day(last.time)) return label(series, last);
  return new Date(last.time).toLocaleTimeString(undefined, { timeStyle: "short" });
}

/* The points are in time order. */
function chart(parent, series) {
  var width = Math.max(280, Math.min(720, document.documentElement.clientWidth - 28));
  var height = 180;
  var left = 48;
  var right = 10;
  var top = 10;
  var bottom = 22;
  var points = series.points;
  var start = points[0].time;
  var end = points[points.length - 1].time;
  var found = bounds(points);
  var low = found.lowest;
  var high = found.highest;
  if (high === low) {
    low -= 1;
    high += 1;
  }
  var x = function (time) {
    return end === start ? (left + width - right) / 2 : left + ((time - start) / (end - start)) * (width - left - right);
  };
  var y = function (value) {
    return top + ((high - value) / (high - low)) * (height - top - bottom);
  };
  var round = function (value) {
    return Math.round(value * 10) / 10;
  };
  var svg = shape(parent, "svg", { viewBox: "0 0 " + width + " " + height, role: "img", "aria-label": described(series) });
  shape(svg, "line", { class: "axis", x1: left, x2: width - right, y1: y(high), y2: y(high) });
  shape(svg, "line", { class: "axis", x1: left, x2: width - right, y1: y(low), y2: y(low) });
  shape(svg, "text", { x: left - 6, y: y(high) + 4, "text-anchor": "end" }, number(high));
  shape(svg, "text", { x: left - 6, y: y(low) + 4, "text-anchor": "end" }, number(low));
  shape(svg, "text", { x: left, y: height - 4, "text-anchor": "start" }, label(series, points[0]));
  if (points.length > 1) shape(svg, "text", { x: width - right, y: height - 4, "text-anchor": "end" }, lastLabel(series));
  points.forEach(function (point) {
    if (point.low !== undefined) {
      shape(svg, "line", { class: "range", x1: round(x(point.time)), x2: round(x(point.time)), y1: round(y(point.low)), y2: round(y(point.high)) });
    }
  });
  var drawn = fewer(points);
  if (drawn.length > 1) {
    var line = drawn.map(function (point) {
      return round(x(point.time)) + "," + round(y(point.value));
    });
    shape(svg, "polyline", { class: "line", points: line.join(" ") });
  }
  if (drawn.length <= 60) {
    drawn.forEach(function (point) {
      shape(svg, "circle", { class: "point", cx: round(x(point.time)), cy: round(y(point.value)), r: 3 });
    });
  }
}

function section(main, series) {
  add(main, "h2", series.title);
  if (series.id) add(main, "p", series.id, "note id");
  if (series.points.length === 0) {
    add(main, "p", series.empty || "No readings to draw.", "note");
    return;
  }
  chart(main, series);
  add(main, "p", described(series));
}

function byTime(first, second) {
  return first.time - second.time;
}

/* ath series without raw: one row for each day and source. */
function days(data) {
  var groups = {};
  var order = [];
  data.days.forEach(function (day) {
    var time = day ? Date.parse(day.date + "T12:00:00Z") : NaN;
    if (isNaN(time) || typeof day.mean !== "number") return;
    if (!groups[day.source_id]) {
      groups[day.source_id] = [];
      order.push(day.source_id);
    }
    groups[day.source_id].push({ time: time, value: day.mean, low: day.minimum, high: day.maximum, day: day.date });
  });
  return order.map(function (source) {
    return { title: "Daily mean, lowest, and highest, from one source", id: "Source " + source, unit: data.unit, points: groups[source].sort(byTime), one: "day", many: "days" };
  });
}

/* ath series with raw: the measurement-sample records. */
function samples(data) {
  var groups = {};
  var order = [];
  data.samples.forEach(function (record) {
    var sample = record && record.data;
    var value = sample && sample.value && sample.value.standard_value;
    var time = sample ? Date.parse(sample.recorded_at) : NaN;
    if (typeof value !== "number" || isNaN(time)) return;
    if (!groups[sample.source_id]) {
      groups[sample.source_id] = [];
      order.push(sample.source_id);
    }
    groups[sample.source_id].push({ time: time, value: value });
  });
  return order.map(function (source) {
    return { title: "Each reading, from one source", id: "Source " + source, unit: data.unit, points: groups[source].sort(byTime), one: "reading", many: "readings", timed: true };
  });
}

/* ath recordings: the readings of each device recording. A position has two
   numbers, so this chart leaves it out and says so. */
function recordings(data) {
  return data.recordings.map(function (recording) {
    var points = [];
    var positions = 0;
    (recording.readings || []).forEach(function (reading) {
      var time = Date.parse(reading.at);
      if (typeof reading.value === "number" && !isNaN(time)) points.push({ time: time, value: reading.value });
      else if (Array.isArray(reading.value)) positions += 1;
    });
    return {
      title: "Recording from " + when(recording.start_at),
      id: "Recording " + recording.recording_id,
      unit: recording.unit,
      points: points.sort(byTime),
      one: "reading",
      many: "readings",
      timed: true,
      empty: positions > 0 ? plural(positions, "position", "positions") + ". This chart draws numbers only; the answer holds each position." : "No readings in this range.",
    };
  });
}

function draw(result) {
  var main = page();
  if (result && result.isError) {
    add(main, "h1", "No readings to show");
    add(main, "p", resultSummary(result));
    return;
  }
  var data = resultData(result) || {};
  var unit = data.unit ? " (" + data.unit + ")" : "";
  add(main, "h1", (data.quantity || "Readings") + unit);
  var charts = [];
  if (Array.isArray(data.days)) charts = days(data);
  else if (Array.isArray(data.samples)) charts = samples(data);
  else if (Array.isArray(data.recordings)) charts = recordings(data);
  if (charts.length === 0) add(main, "p", "This answer holds no readings to draw.", "note");
  charts.forEach(function (series) {
    section(main, series);
  });
  if (data.truncated) add(main, "p", "The answer stopped at its limit, so later readings are not in it or in this chart.", "note");
}
