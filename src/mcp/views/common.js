/* Helpers both views use to build the page. Every value from the result is
   set as text, never as markup, so nothing in a record can run as code. */

function add(parent, tag, text, className) {
  var element = document.createElement(tag);
  if (text !== undefined && text !== null) element.textContent = String(text);
  if (className) element.className = className;
  parent.appendChild(element);
  return element;
}

function page() {
  var main = document.getElementById("view");
  main.textContent = "";
  return main;
}

/* The result as JSON: the structured content, or else the JSON text that
   follows the summary line. */
function resultData(result) {
  if (!result) return null;
  if (result.structuredContent && typeof result.structuredContent === "object") return result.structuredContent;
  var content = Array.isArray(result.content) ? result.content : [];
  for (var index = content.length - 1; index >= 0; index -= 1) {
    if (content[index] && content[index].type === "text") {
      try {
        var parsed = JSON.parse(content[index].text);
        if (parsed && typeof parsed === "object") return parsed;
      } catch (ignored) {
        /* Not JSON: the summary line. */
      }
    }
  }
  return null;
}

/* The first line of a result: what ran, or why it stopped. */
function resultSummary(result) {
  var content = result && Array.isArray(result.content) ? result.content : [];
  var first = content[0];
  return first && first.type === "text" ? first.text : "";
}

/* A name such as average_heart_rate as words: Average heart rate. */
function words(name) {
  if (typeof name !== "string" || name === "") return "";
  var text = name.replace(/_/g, " ");
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function number(value) {
  if (typeof value !== "number" || !isFinite(value)) return String(value);
  return value.toLocaleString(undefined, { maximumFractionDigits: 2 });
}

/* Seconds as a clock time: 300 is 5:00, and 3725 is 1:02:05. */
function clock(seconds) {
  var total = Math.round(seconds);
  var hours = Math.floor(total / 3600);
  var minutes = Math.floor((total % 3600) / 60);
  var rest = total % 60;
  var two = function (part) {
    return (part < 10 ? "0" : "") + part;
  };
  return hours > 0 ? hours + ":" + two(minutes) + ":" + two(rest) : minutes + ":" + two(rest);
}

/* A time in the reader's own time zone, such as 10 Aug 2026, 12:25, from UTC
   text or milliseconds. One formatter serves every time, because making one
   is slow. */
var WHEN = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

function when(time) {
  var at = typeof time === "number" ? time : Date.parse(time);
  if (isNaN(at)) return String(time);
  return WHEN.format(new Date(at));
}

function plural(count, one, many) {
  return number(count) + " " + (count === 1 ? one : many);
}
