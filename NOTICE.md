# Notices

## Open Wearables

The provider connections in `connect/` and the readers in `src/import/*_api.rs`
adapt provider field tables and bug-fix rules from Open Wearables
(https://github.com/the-momentum/open-wearables), which is under the MIT licence
below. The adapted parts are:

- the addresses, scopes, sign-in details, and request shapes of Polar AccessLink,
  WHOOP API v2, Withings, Ultrahuman, and the Google Health API;
- the response field names and units of those providers, and the sport tables for
  Polar, Withings, and Google Health in `src/import/labels.rs`;
- the rules its fixes found: refresh a token 5 minutes early and keep the old
  refresh token when none comes back; wait 15, 30, then 60 seconds after a 429 or
  Withings status 601; an unreported sleep stage is absent, not 0; Polar's local
  time less its offset is UTC; a WHOOP cycle belongs to the local day of its
  midpoint; keep the day's highest Garmin Body Battery value; Ultrahuman HRV is
  RMSSD; Google distance arrives in millimetres, and Google's windowed roll-ups are
  not used; a downloaded Garmin file comes only from Garmin's own hosts.

The Rust is written for Athletic Standard. Nothing is copied from the Open Wearables
Android SDK repository, which has no licence (D357).

```text
MIT License

Copyright (c) 2025 Momentum

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
