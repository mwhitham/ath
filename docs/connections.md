# Getting Data Into Athletic Standard: The Connections Study

**Researched August 2026.** Provider behavior changes; each section notes its sources. This is the living reference for what every connection path yields per provider and how Athletic Standard handles it. The governing decisions are D17–D22 in [`build-history/v0.1.0/decisions.md`](https://github.com/mwhitham/ath/blob/main/build-history/v0.1.0/decisions.md). The frozen study those decisions rest on is [`build-history/v0.1.0/appendix/connections.md`](https://github.com/mwhitham/ath/blob/main/build-history/v0.1.0/appendix/connections.md).

## The principle

Every major wearable withholds its most valuable recovery data from Apple Health — universally including HRV, the signal Athletic Standard's predictions lean on hardest. The deepest data for each device lives behind that vendor's own connection (export file or API). Athletic Standard must therefore let users connect wearables **directly**, and treat Apple Health as one source among several — complete for Apple Watch's own data, incomplete for everyone else's.

Structurally this is already supported: every hard signal carries a `source` reference (vendor + kind), and imports deduplicate by (type, timestamp, source), so multiple paths can feed one file without double-counting — e.g. workouts via Apple Health and recovery data via WHOOP's CSV.

## What Athletic Standard actually needs

The prediction engine's core hard signals, in order of importance:

1. **HRV** (RMSSD preferred; SDNN accepted, never mixed — different statistics)
2. **Resting heart rate**
3. **Sleep** (duration, stages, efficiency)
4. **Workouts** (load, duration, HR, segments/splits)
5. Benchmark results (always hand-entered or agent-logged; no device knows what "Fran" is)

Grade each connection path against this list, not against total metric count.

---

## WHOOP

| Signal | CSV export (v1 path) | Direct API v2 | Via Open Wearables | Via Apple Health |
|---|---|---|---|---|
| HRV (RMSSD) | ✅ | ✅ `hrv_rmssd_milli` | ✅ implemented | ❌ **deliberately excluded** |
| Resting HR | ✅ | ✅ | ✅ | ✅ |
| Recovery score | ✅ | ✅ | ✅ | ❌ |
| Sleep stages + efficiency | ✅ | ✅ (stage totals, debt breakdown, resp. rate) | ✅ | ✅ (stages) |
| Workouts | ✅ | ✅ (+ HR zone durations, strain) | ✅ | ✅ (+ calories) |
| Strain | ✅ | ✅ | ⚠️ available, not yet implemented | ❌ |
| All-day HR | ❌ | ❌ (workout-only) | ❌ | ❌ |
| SpO2, skin temp | ✅ | ✅ | ✅ | SpO2 ✅ / temp ❌ |

- **Why Apple Health is lossy here:** WHOOP measures HRV as RMSSD during deep sleep; Apple Health stores HRV as SDNN. Rather than write incomparable numbers, WHOOP writes nothing — confirmed policy, unlikely to change. Recovery and strain scores also never cross.
- **API access:** free developer account, self-service app registration (client id/secret), OAuth2. Scopes: `read:recovery`, `read:sleep`, `read:workout`, `read:cycles`, `read:body_measurement`. Webhooks available.
- **Open Wearables status:** recovery (score, RHR, HRV, SpO2, skin temp), sleep, and workouts fully implemented; hourly polling + webhooks; no steps (device has no pedometer).
- **Athletic Standard handling:** the CSV export importer, and since 3.2.0 `ath pull whoop` with the athlete's own developer app (see [Live connections](#live-connections-320)). Never advise WHOOP-via-Apple-Health as primary.

Sources: trainconstant.com WHOOP/Apple Health sync tables; WHOOP v2 OpenAPI specs; openwearables.io provider quirks.

## Oura

| Signal | CSV export (v1 path) | Direct API v2 | Via Open Wearables | Via Apple Health |
|---|---|---|---|---|
| HRV (RMSSD) | ✅ daily avg | ✅ **5-minute intervals all night** | ✅ timeseries | ❌ |
| Resting HR | ✅ | ✅ (+ nightly avg HR) | ✅ (lowest HR as daily RHR) | ❌ |
| Readiness score + contributors | ✅ | ✅ (HRV balance, RHR trend, temp deviation) | ✅ (as recovery score + temp deviations) | ❌ |
| Sleep stages + efficiency | ✅ | ✅ (+ latency, respiratory rate) | ✅ | ✅ (stages, 1-min HR) |
| Workouts | ✅ | ✅ (no HR — Oura API limitation) | ✅ | ✅ |
| Temperature deviation | ✅ | ✅ | ✅ | ❌ |
| VO2 max estimate | ❌ | ✅ (`heart_health` scope) | ✅ | ❌ |

- **The standout:** Oura offers **personal access tokens** — an individual can call the API with a pasted token, no OAuth app registration at all. Long-lived tokens. This makes Oura the easiest direct-API integration of any provider.
- **Why Apple Health is lossy here:** no HRV, no RHR, no readiness cross into Apple Health (community workarounds exist via iOS Shortcuts hitting the API — evidence the gap is real).
- **Open Wearables status:** sleep, readiness→recovery, 24/7 HR + HRV timeseries implemented via webhooks; per-sleep avg HR/HRV not yet persisted.
- **Athletic Standard handling:** the CSV export importer only. Oura's API agreement from 8 June 2026 bans giving API data to any AI model, even with consent, so `ath` does not call Oura's API (D353). The importer reads both the older flat CSV and the current membership export: one semicolon CSV per API model, a `score` column, and nested objects as JSON text (D359). Never advise Oura-via-Apple-Health as primary.

Sources: openwearables.io Oura blog + provider quirks; api-evangelist Oura OpenAPI; Oura API docs; TheQuantifyingStack shortcuts repo.

## Garmin

| Signal | Export (v1 path) | Direct API | Via Open Wearables | Via Apple Health |
|---|---|---|---|---|
| HRV (RMSSD, overnight) | ⚠️ in account data export | ✅ HRV webhook type | ✅ 24/7 timeseries | ❌ |
| Resting HR | ⚠️ in account data export | ✅ dailies | ✅ | ❌ |
| Sleep stages | ✅ | ✅ | ✅ (+ efficiency, HR biometrics) | ✅ (analysis only) |
| Workouts + splits | ✅ **FIT files** (per-second detail) | ✅ + activity details | ✅ (135+ type mappings) | ✅ (all-day HR, calories; **no GPS routes**) |
| Stress / Body Battery | ❌ | ✅ | ✅ (provider-specific types) | ❌ |

- **The catch:** Garmin's Health API requires **developer program application and approval** — not self-service. This makes bring-your-own-credentials harder for individuals than WHOOP/Oura.
- **Export reality:** Garmin Connect offers a full account data export (GDPR-style, includes FIT files and wellness data) — clunky but complete. FIT files carry the richest workout telemetry of any source (per-second GPS/HR — where run splits and HYROX station analysis would come from).
- **Open Wearables status:** the deepest OW integration — webhook-only (16 data types), 24/7 timeseries including HRV, backfill orchestration to 5 years.
- **Athletic Standard handling:** version 2.0.0 reads Garmin account JSON, GPX, and FIT record points, and can pull one day from the personal connection. Version 3.0.0 reads every FIT reading as device recordings, the session and lap totals, sport and sub-sport, timer stops, the weather, and the zone settings (see `build-history/v3.0.0/appendix/device-settings-study.md`). An Open Wearables pull is not built. Garmin HRV that the file does not name as RMSSD or SDNN stays under the name it arrived with.

Sources: openwearables.io provider quirks; sensai.fit Apple Health sync comparison; Garmin developer program docs.

## Apple Watch (native)

| Signal | Health export.zip (v1 path) | Via iOS app (HealthKit, v2 direction) |
|---|---|---|
| HRV (**SDNN**, not RMSSD) | ✅ | ✅ |
| Resting HR | ✅ | ✅ |
| Sleep stages | ✅ | ✅ |
| Workouts + splits + running dynamics | ✅ | ✅ |
| VO2 max, HR recovery, wrist temp | ✅ | ✅ |

- **The exception to the lossiness rule:** for the Watch's *own* data, Apple Health *is* the direct connection — nothing is withheld. An Apple Watch athlete gets a complete Athletic Standard picture from Apple Health alone.
- **The caveat, and its way out:** Apple reports HRV as SDNN while WHOOP/Oura/Garmin report RMSSD, and the two must never be baselined together (`hrv_sdnn` vs `hrv_rmssd`). But Apple's export attaches the beat-by-beat readings to every SDNN record, so the importer computes RMSSD from them and marks it `derived` (D26). An Apple Watch wearer therefore does get a comparable statistic — which is the opposite of the situation for WHOOP, Oura, and Garmin via Apple Health, where the HRV data simply never crosses.
- **Accuracy is a separate question from availability.** A better statistic from the same sensor is still that sensor's data: Apple Watch Series 9 and Ultra 2 underestimated HRV by 8.31 ms against a chest strap (about 29% error), while resting heart rate was accurate to within about 0.1 bpm. This is a reason for per-source baselines, not a reason to skip the beats.
- **No cloud API exists.** On-device only: export.zip (manual, v1) or an app with HealthKit access (automated, v2). This is the only provider where automation inherently requires an iOS app.
- **Athletic Standard handling:** v1 = export.zip importer (first-built, per decision D15). v2 = the iOS companion app (near-automatic: HealthKit background delivery → Athletic Standard file in iCloud Drive).

## Open Wearables (the aggregator option)

The field comparison with Junction and Athletic Standard, and the mapping-file
rule, are in
[build-history/v2.0.0/appendix/source-formats.md](https://github.com/mwhitham/ath/blob/main/build-history/v2.0.0/appendix/source-formats.md)
(D161). Their summary names do not map one-to-one onto our fields. A generic
HRV name is not stored as RMSSD.

- **What it is:** MIT-licensed self-hosted server (Docker: FastAPI + PostgreSQL + Redis). Solves OAuth flows, webhooks, polling, canonical units, dedup across all providers above plus Polar, Suunto, Fitbit, Strava, Ultrahuman, Health Connect.
- **What it costs the user:** running Docker on an always-on machine + registering their own developer app per provider (free, but a real step; Garmin additionally needs approval). No subscriptions anywhere.
- **What it uniquely enables:** multi-provider users (e.g. WHOOP + Garmin watch), continuous background sync, Android/Health Connect, and provider-specific extras (body battery, stress).
- **Athletic Standard handling:** Open Wearables files import through the shipped `open-wearables` mapping file. The planned pull from an Open Wearables server was replaced by direct connections (D338): `ath` reads each provider itself, so no extra server holds every login. Open Wearables (MIT) remains the source of many field tables and bug-fix rules the readers adapt; see `NOTICE.md`.

---

## The advice we give users

By device, best-first:

| You wear | Today (v1) | When automation ships | Avoid |
|---|---|---|---|
| **Apple Watch** | Health app → Export All Health Data → `ath import export.zip` (RMSSD included, derived from the beat lists) | the Athletic Standard iOS app (v2) | — (Apple Health is complete for you) |
| **WHOOP** | WHOOP app → Data Export → `ath import whoop.csv` | `ath connect whoop`, then `ath pull whoop` (3.2.0) | relying on Apple Health — you'd lose HRV, recovery, strain |
| **Oura** | membership hub → export → `ath import <folder>` | stays a file import: Oura's terms ban API data in AI models (D353) | relying on Apple Health — you'd lose HRV, RHR, readiness |
| **Garmin** | Account export, GPX, and FIT files | `ath connect garmin` with your own Personal API key, then `ath pull garmin` (3.2.0) | expecting unnamed HRV to be RMSSD |
| **Polar, Withings, Ultrahuman, Google Health** | FIT files, where the app exports them | `ath connect <provider>` with your own developer app, then `ath pull <provider>` (3.2.0) | — |
| **Multiple devices** | import each export; dedup handles overlap | Open Wearables (built for exactly this) | mixing SDNN and RMSSD baselines (Athletic Standard prevents this by typing them separately) |

Universal advice, stated in the README: a CSV or zip export has the data you need and costs nothing to set up. Connecting an API later is easier, not richer. Garmin HRV that the file does not name as RMSSD or SDNN stays under that name.

## How this maps to the build

| Tier | What | Status |
|---|---|---|
| 1 (v0.2.0) | Importers: Apple Health export.zip, WHOOP CSV, Oura CSV | ✅ shipped |
| 2 (fast-follow) | `ath pull`: Oura personal-token pull, OW connector, WHOOP direct | replaced in 3.2.0 by direct connections (D338, D353) |
| 2.0.0 | Garmin account JSON, GPX, FIT record points, and a one-day personal pull | shipped |
| 3.0.0 | Every FIT reading as device recordings, FIT totals, laps, sport, timer stops, weather, and zone settings | shipped |
| 3 (v2) | iOS companion app for Apple Watch users | v2 flagship |
| 3.2.0 | Direct connections with the athlete's own credentials: Garmin's Personal API in full with FIT files, Polar, WHOOP, Withings, Ultrahuman, and Google Health; scheduled pulls after the athlete confirms | built |

## Live connections (3.2.0)

`ath connect <provider>` signs in with the athlete's own developer app or key, and
`ath pull <provider>` reads each kind of data window by window (D352, D357). Which
providers sync, and why the others do not, is [docs/reference/providers/sync.mdx](reference/providers/sync.mdx). Every live
connection maps a value to the same record field a file import uses, so one value
means the same thing whichever route it came by (D361). Readings go to device
recordings, daily values to provider summaries, vendor scores to provider scores,
and device settings to intensity references with `basis: device` (D303, D321). Each
record comes from a `connector` source with `received_at_basis:
connector_received_time`, and every name it creates has a data category (D360).

### What each connection returns, and under which names

| Provider | Returns | Stored as |
|---|---|---|
| Garmin (Personal API) | Daily summaries; sleep with naps and the sleep score; stress and Body Battery; overnight HRV; activities with their FIT files | Provider summaries (`steps`, `distance`, `active_calories`, `total_calories`, `basal_energy_burned`, `floors_climbed`, `resting_heart_rate`, `min_heart_rate`, `max_heart_rate`, `average_stress_level`, `max_stress_level`, `body_battery_charged`, `body_battery_drained`, `body_battery_highest`, `body_battery_lowest`, `moderate_intensity_seconds`, `vigorous_intensity_seconds`, `average_spo2`, `average_respiration`, `last_night_hrv_average`, `hrv_weekly_average`, `hrv_last_night_5_minute_high`); sleep sessions, naps keyed `nap-<start>`; the `sleep_score` provider score; workouts read with the FIT reader, so every reading, lap, total, and zone setting arrives as from a FIT file |
| Polar (AccessLink) | Exercises with samples, zones, and routes; sleep; Nightly Recharge; daily activity; cardio load; physical settings | Workouts with per-second heart rate, speed, cadence, altitude, power, temperature, and distance recordings and a position recording; sleep sessions keyed `sleep-<date>`; `sleep_score`, `sleep_charge`, `nightly_recharge_status`, and `ans_charge` scores; `hrv_rmssd` and `respiratory_rate` from Nightly Recharge; `cardio_load` summaries; the maximum heart rate setting as an intensity reference; VO2max; weight and height typed in the app under the manual source |
| WHOOP (API v2) | Cycles, recovery, sleep, workouts, and body measurements | The names the WHOOP export uses: `strain`, `recovery`, `activity_strain`, `sleep_performance`, `sleep_consistency`, and `sleep_efficiency` scores; `hrv_rmssd`, `resting_heart_rate`, `oxygen_saturation`, and `skin_temperature`; sleep sessions with stages; workouts with WHOOP's label; the maximum heart rate setting as an intensity reference |
| Withings (Public API) | Body measures, daily activity, sleep summaries, overnight HRV, and workouts | Point measurements (weight, height, lean mass, body fat, blood pressure, SpO2, temperatures, VO2max); daily summaries; sleep sessions and the `sleep_score`; `hrv_rmssd` from `rmssd` and `hrv_sdnn` from `sdnn_1`; workouts. Measures typed in by hand go under the manual source |
| Ultrahuman (Partner API) | Daily ring metrics | Sleep sessions keyed `sleep-<date>`; `hrv_rmssd` readings; heart rate and steps as measurement samples; skin temperature, resting heart rate, VO2max, and temperature deviation; `recovery_index`, `movement_index`, and `metabolic_score` scores; `active_minutes` |
| Google Health (API v4) | Daily steps and distance by civil day; daily resting heart rate and HRV; HRV readings; breathing, SpO2, sleep temperature, VO2max, weight, and body fat; sleep; exercise | Provider summaries; point measurements, with HRV as `hrv_rmssd` or `hrv_sdnn` from the field that names each; sleep sessions with stages; workouts with Google's label |

Thresholds: Garmin's come from each activity's FIT file, with the workout's sport and
machine (D323 rule 2). Polar's aerobic and anaerobic thresholds in its physical
settings name no sport, and a threshold is kept for a sport and machine, so they are
left out with a line that says so, as the FIT reader leaves out a threshold in a file
with no sport.

### What a live connection gives that no export file does, and the reverse

| Provider | Only the live connection | Only the export file |
|---|---|---|
| Garmin | The daily summary, sleep score, naps, stress, Body Battery, and overnight HRV summary of each day, without requesting an account export | The account export's years of history in one file; Garmin's other wellness files |
| Polar | Nightly Recharge, cardio load, sleep charge, and the physical settings | Polar keeps 30 days of exercises and 28 days of sleep for the API; older history only comes from Polar Flow's own export |
| WHOOP | Cycle start and end with WHOOP's own offset; heart rate zone durations; sleep disturbance counts | Journal answers, which the API does not serve |
| Withings | Overnight HRV readings (`rmssd`, `sdnn_1`) | — (Withings has no export reader in `ath`) |
| Ultrahuman | Everything: `ath` has no Ultrahuman export reader | — |
| Google Health | Everything: the Fitbit Web API is shut (D353) | — |

### Routes

- Garmin: each activity's FIT file is downloaded from Garmin's own host and read by
  the FIT reader, so the route arrives as a position recording (#73).
- Polar: each exercise's route is requested with `route=true` and written as a
  position recording by the shared route writer (#73, D349).
- WHOOP, Withings, Ultrahuman, and Google Health give no workout route through their
  APIs (D361).
