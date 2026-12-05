# Which providers sync

This page is generated from the provider table in `connect/src/providers.rs`.
Run `ATH_WRITE_GENERATED=1 cargo test --test generated` to write it again.
`ath connect list` prints the same table.

A provider that syncs is read with your own credentials: your own developer app,
or for Garmin your own Personal API key (D351). No shared app is used.
`ath connect <provider>` saves them in the computer's password store and signs in.
`ath pull <provider>` reads new data, and `ath sync on <provider>` reads it on a
schedule after you confirm (D355). A provider that does not sync still imports
its files where it has them, and the last column says why it does not sync and
who decided (D352).

| Provider | Syncs automatically | How | What you need | If not, why, and who decided |
|---|---|---|---|---|
| Garmin | Yes | Personal API key | Your own Garmin Personal API key | — |
| Polar | Yes | AccessLink (OAuth 2) | Your own Polar developer app | — |
| WHOOP | Yes | API v2 (OAuth 2) | Your own WHOOP developer app | — |
| Withings | Yes | Public API (OAuth 2) | Your own Withings developer app | — |
| Ultrahuman | Yes | Partner API (OAuth 2) | Your own Ultrahuman developer app | — |
| Google Health | Yes | Google Health API (OAuth 2) | Your own Google Cloud project with the Google Health API | — |
| Strava | No: file import | `ath import` of the bulk export | The export from Strava's settings | The provider's terms. Its API agreement from 1 June 2026 bans using API data with AI models, even with the athlete's consent, and bans aggregators. |
| Oura | No: file import | `ath import` of the membership export | The export from Oura's membership hub | The provider's terms. Its API agreement from 8 June 2026 bans giving API data to any AI model, even with consent. |
| Suunto | No: file import | `ath import` of FIT files | FIT files from the Suunto app | The provider gives no access to individuals. It gives API access only to approved companies. |
| Coros | No: file import | `ath import` of FIT files | FIT files from the Coros app | The provider gives no access to individuals. No API for individuals was found. |
| Apple Health | No: file import | `ath import` of the Health export | The export from the Health app | The provider has no cloud API. The data lives only on the phone. |
| Health Connect | No | — | — | The provider has no cloud API. The data lives only on the phone. |
| Samsung Health | No | — | — | The provider has no cloud API. The data lives only on the phone. |
| Fitbit Web API | No | — | Connect Google Health instead | The provider shut its API. Fitbit shut it on 2 November 2026; the Google Health API replaces it. |
| Open Wearables files | No: file import | `ath import --mapping open-wearables` | Files from an Open Wearables server you run | It is a server the athlete runs, not a provider. This project replaced its pull with direct connections (D337). |

## What each connection reads

The first pull reads 90 days, or fewer where the provider keeps less. Each later
pull starts 3 days before the newest record stored from that provider and kind of
data, so late nights and re-scored sleep arrive. A record read twice is matched,
not stored twice. Where a provider allows a local address, the browser comes back to
`http://127.0.0.1:48120/callback`; register that address with your app.

### Garmin

- daily summaries: 31-day windows.
- sleep with naps and the sleep score: 31-day windows.
- stress and Body Battery: 31-day windows.
- overnight HRV: 28-day windows.
- activities with their FIT files: 14-day windows.
- Paced to 60 requests every 60 seconds.
- Garmin's Personal API terms limit a key to tools you use for your own purposes, so ath reads Garmin from your own computer.
- Create a Personal API key in Garmin Connect's developer settings, then paste it here.

### Polar

- exercises with samples, heart rate zones, and routes: 30-day windows, 30 days back at most.
- sleep: 28-day windows, 28 days back at most.
- Nightly Recharge, with overnight HRV and breathing: 28-day windows, 28 days back at most.
- daily activity: 28-day windows, 365 days back at most.
- cardio load: 28-day windows, 365 days back at most.
- physical settings, such as maximum heart rate, thresholds, VO2max, and weight: the values in effect now.
- Paced to 500 requests every 900 seconds.
- Register your own app at admin.polaraccesslink.com with the redirect address http://127.0.0.1:48120/callback.
- Polar serves 30 days of exercises and 28 days of sleep, so ath reads Polar at least every few weeks.

### WHOOP

- physiological cycles with strain: 30-day windows.
- recovery, with its score, resting heart rate, HRV, SpO2, and skin temperature: 30-day windows.
- sleep and naps: 30-day windows.
- workouts with strain and heart rate zones: 30-day windows.
- body measurements and the maximum heart rate setting: the values in effect now.
- Paced to 100 requests every 60 seconds.
- Register your own app at developer.whoop.com with the redirect address http://127.0.0.1:48120/callback.

### Withings

- body measures, such as weight, body composition, blood pressure, SpO2, and temperature: 30-day windows.
- daily activity: 30-day windows.
- sleep summaries: 30-day windows.
- overnight HRV as RMSSD and SDNN: 1-day windows.
- workouts: 30-day windows.
- Paced to 120 requests every 60 seconds.
- Withings refuses local redirect addresses. Register an HTTPS address you control, pass it with --redirect-uri, and paste back the address the browser lands on.

### Ultrahuman

- daily ring metrics, such as sleep, heart rate, HRV, temperature, steps, and Ultrahuman's scores: 30-day windows.
- Paced to 60 requests every 60 seconds.
- Register your own app with Ultrahuman with the redirect address http://127.0.0.1:48120/callback.

### Google Health

- daily steps and distance: 30-day windows.
- daily resting heart rate and daily HRV: 30-day windows.
- HRV readings as RMSSD and SDNN: 7-day windows.
- daily breathing rate, SpO2, sleep temperature, and VO2max: 30-day windows.
- weight and body fat: 30-day windows.
- sleep: 30-day windows.
- exercise sessions: 30-day windows.
- Paced to 60 requests every 60 seconds.
- Create your own Google Cloud project with the Google Health API and a Desktop app client.
- Google signs out an app in testing mode every 7 days, so ath connect google is needed again after that.
