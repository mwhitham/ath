# Which power-duration models should estimate thresholds from rides

Study written on 2026-11-27 for D309 and the "Thresholds from rides" row of spec
section 6. All numbers in the worked examples are invented. No real export was
used.

## 1. Recommendation

Ship three operations in 3.0.0. Each one fits a single, fixed model. None of them
picks a model by itself.

| Operation | Model | Writes these `intensity_reference` quantities | Sport |
|---|---|---|---|
| `critical_power_linear_work_time` | Two-parameter critical power, fitted as a straight line of work against time | `threshold_power`, `work_capacity_above_threshold` | cycling (any `machine` except `unknown`) |
| `critical_speed_linear_distance_time` | Two-parameter critical speed, fitted as a straight line of distance against time | `threshold_speed` | running, and any sport where speed is the target |
| `fraction_of_best_20_minute_power` | A fixed fraction of the best 20-minute mean power | `threshold_power` | cycling |

The first is the main method. It has the strongest physiological basis and the
best evidence for use with training data. The second is the same arithmetic for
speed. The third is a field rule with weaker evidence. It ships because coaches
already plan from it, and a record that names its method lets both values sit side
by side.

Do not ship the three-parameter model, the exponential model, the power-law model,
or the models that cover sprints to hours in 3.0.0. Section 4 gives the reasons.
None of the three operations writes `peak_power` or `time_to_exhaustion`
(section 6).

Every result has `basis: model`. A result is a draft until the athlete or a coach
confirms it. The calculation cannot tell from power readings alone whether an
effort was a true maximal effort. Section 5.5 lists what a person must confirm.

## 2. What the model describes

Critical power is the highest power that can be held without steadily using up a
fixed store of work. Above it, an athlete can do only a limited amount of extra
work before stopping. That limited amount is the work capacity above critical
power, written W′ in the literature and `work_capacity_above_threshold` in the
record. Critical power marks the boundary between the heavy and severe intensity
domains. It is the best current estimate of the highest steady metabolic state
(Poole et al., 2016; Jones et al., 2019).

The two-parameter model says that the time an athlete can hold a power `P` above
critical power `CP` is:

```text
t = W′ / (P − CP)
```

This one model has three common written forms. They give slightly different
numbers from the same data because each weights the errors differently:

| Form | Equation | What is fitted |
|---|---|---|
| Hyperbolic | `P = CP + W′ / t` | Power against time, by nonlinear least squares |
| Linear work-time | `W = CP · t + W′`, with `W = P · t` | Work against time, by ordinary least squares. The slope is `CP`; the intercept is `W′` |
| Linear inverse-time | `P = CP + W′ · (1 / t)` | Power against 1/time, by ordinary least squares. The intercept is `CP`; the slope is `W′` |

The model was first described for small muscle groups (Monod and Scherrer, 1965)
and for cycling (Moritani et al., 1981). Reviews: Hill (1993), Jones et al. (2010),
Poole et al. (2016), Muniz-Pumares et al. (2019).

## 3. Evidence for each candidate

### 3.1 Two-parameter critical power

**Inputs.** At least three maximal efforts, each a mean power over a known
duration. The usual range is 2 to 15 minutes. The shortest effort should be 2 to 5
minutes and the longest 12 to 15 minutes (Muniz-Pumares et al., 2019; Leo et al.,
2022). Efforts under 2 minutes may not reach maximal oxygen uptake. Efforts over
15 to 20 minutes are limited by fuel and motivation, which the model does not
describe.

**Outputs.** `CP` in watts, as `threshold_power`. `W′` in joules, stored in
kilojoules as `work_capacity_above_threshold`.

**Accuracy and bias.**

- The duration range matters more than the form of the equation. Using only
  efforts shorter than 10 minutes overestimated `CP` under every model tested.
  Sets that included two efforts between 12 and 20 minutes agreed well with the
  reference (Mattioni Maturana et al., 2018).
- The forms disagree in a consistent order. The three-parameter fit gives the
  lowest `CP` and the largest `W′`. The linear inverse-time form tends to give the
  highest `CP` (Gaesser et al., 1995; Bull et al., 2000).
- Field tests agree with laboratory tests for `CP` but not for `W′`. Field efforts
  of 3, 7, and 12 minutes on a velodrome gave the same mean `CP` as laboratory
  tests, with a mean error of 2.2 %. The error for `W′` was 27 % (Karsten et al.,
  2014).
- Repeated maximal time trials in a laboratory give reliable `CP` and less
  reliable `W′` (Triska et al., 2017).
- `CP` sits close to, and usually a little above, the power at the maximal
  lactate steady state. The pooled correlation across nine studies was 0.73
  (Galán-Rioja et al., 2020).

**Fit quality.** The standard error of each fitted parameter is the usual check.
A common acceptance limit is a standard error of 2 to 5 % of `CP` and under 10 % of
`W′` (Hill and Smith, 1994; reviewed by Leo et al., 2022). Two efforts always fit
the line exactly, so they give no error estimate. Two well-chosen efforts can still
give a usable `CP` (Parker Simpson and Kordi, 2017). Three or more are recommended,
and a fourth effort lowers the error further (Leo et al., 2022).

**Failure cases.**

- An effort that was not maximal. Each point is then too low. A short effort that
  is too low makes the slope too steep: `CP` comes out too high and `W′` too low. A
  long effort that is too low does the reverse.
- Too narrow a range of durations. The slope becomes unstable and its error
  grows.
- Durations outside 2 to 20 minutes. The model describes only the severe domain
  well (Drake et al., 2024).
- Fatigue. Power at every duration falls after long prior work (Clark et al.,
  2019; Maunder et al., 2021). An effort made late in a long ride lowers the curve.

### 3.2 Fitting to the best efforts in training data, compared with dedicated tests

The model can be fitted to the athlete's best mean power at each chosen duration,
taken from all rides in a date window. This is sometimes called the mean-maximal
power curve, or the record power profile (Pinot and Grappe, 2011).

- In one study, the best 3, 7, and 12 minute powers from training and racing
  data gave `CP` with a standard error of estimate of 5.2 % against a laboratory
  test. The limits of agreement were −34 to 44 W. Dedicated field tests gave 4.5 %
  and −26 to 29 W (Karsten et al., 2015).
- Best efforts from racing matched maximal laboratory efforts in road cyclists
  (Quod et al., 2010).
- For running, critical speed fitted from the best efforts in raw training logs of
  over 25,000 runners was close to linear in distance against time. The model using
  400, 800, and 5,000 m best efforts predicted marathon time best (R = 0.695, error
  7.67 %) (Smyth and Muniz-Pumares, 2020).
- Race and training efforts are not always maximal, so they can underestimate
  capacity. Agreement for `W′` from field data is low. A formal test stays useful
  for about six months (Leo et al., 2022).

Training data is the right input for "thresholds from rides". It needs a stated
window, and a person must confirm that the efforts were real maximal efforts.

### 3.3 Three-parameter model

Morton (1996) added a third parameter, the instantaneous maximal power `Pmax`, so
that the curve stays finite at very short durations:

```text
t = W′ / (P − CP) − W′ / (Pmax − CP)
```

- It fitted best against a reference in one comparison. That reference was itself
  the three-parameter model fitted to five efforts (Mattioni Maturana et al.,
  2018).
- It gives a lower `CP` and a larger `W′` than the two-parameter forms (Gaesser et
  al., 1995; Bull et al., 2000).
- It needs a nonlinear fit with starting values, a stopping rule, and a check that
  the fit converged. It needs more efforts, including one short effort.
- Its `Pmax` is an extrapolation. It is not the measured peak power.
- It overestimates power below critical power (Leo et al., 2022).

Not recommended for 3.0.0. It would give a second `threshold_power` that differs
from the first by method alone, with a harder fit and the same need for maximal
efforts. Morton (2006) reviews this and related models with more components.

### 3.4 Exponential models

Exponential models write power as a decay from a starting value toward an
asymptote, for example `P = CP + (P0 − CP) · e^(−t/τ)` (Hopkins et al., 1989; Bull et
al., 2000). The anaerobic power reserve model uses a fixed decay rate for efforts
under about 3 minutes (Bundle et al., 2003). These models fit short efforts and
are not designed to estimate a threshold. In the comparison by Bull et al. (2000),
the exponential model gave different `CP` values from the hyperbolic forms. Not
recommended.

### 3.5 Power-law models

A power law writes power as `P = S · t^(E − 1)`, with no asymptote (Riegel, 1981;
Drake et al., 2024). Drake et al. (2024) found it fits a wider range of durations
than the critical power model, and that it matches the downward shift of the curve
with fatigue. It has no critical power, so it gives no `threshold_power` without a
second, arbitrary rule such as "the power at 60 minutes". Not recommended for a
threshold. It could serve a later race-prediction calculation.

### 3.6 Models from sprints to hours

The Peronnet and Thibault (1989) model and the omni-domain power-duration model
(Puchowicz et al., 2020) join a short-duration term, a critical-power term, and a
slow decay for long efforts. They fit mean-maximal data from seconds to hours. The
omni-domain model's validation completed with nine cyclists and underpredicted
time-trial power (Puchowicz et al., 2020). Its long-duration decay begins at a fixed
time (30 minutes), so it does not estimate how long `CP` can be held. Leo et al.
(2022) call these the best current models below critical power, with an uncertain
physiological basis. Not recommended for 3.0.0. They need nonlinear fits over four
or more parameters, and the extra values have no settled meaning.

### 3.7 A fixed fraction of the best 20-minute power

The field rule takes 95 % of the mean power of a maximal 20-minute effort as the
power that can be held for about an hour (Allen and Coggan, 2010). Practitioners
often call it "functional threshold power". The method name used here describes
the arithmetic instead.

- It is correlated with `CP` but not interchangeable. In 17 cyclists, `CP` from 3,
  7, and 12 minute trials was 7 ± 13 W higher on average, with limits of agreement
  from −19 to 33 W (Karsten et al., 2021).
- It overestimates the maximal lactate steady state. Power at that steady state
  was 93.1 % of the 95 % value in well-trained cyclists (Inglis et al., 2020).
- 95 % of 20-minute power overestimated 60-minute power (Borszcz et al., 2018). It
  was not interchangeable with the maximal lactate steady state (Borszcz et al.,
  2019) or the lactate threshold (Valenzuela et al., 2018).
- The 20-minute test itself is reliable (MacInnis et al., 2019).
- Leo et al. (2022) do not recommend single-effort tests.

The rule needs one effort, so it has no fit and no error estimate. Its accuracy
depends entirely on that one effort being maximal and paced well. The original
protocol puts a hard 5-minute effort and recovery before it (Allen and Coggan,
2010). A best 20 minutes taken from an ordinary ride is usually not maximal, so the
rule then underestimates.

Other fixed-fraction rules exist, such as 90 % of an 8-minute effort (cited in Leo
et al., 2022). They have less evidence. Not recommended for 3.0.0. Each could ship
later under its own operation name.

### 3.8 Dedicated tests

The 3-minute all-out test gives `CP` as the mean power of the last 30 seconds and
`W′` as the work done above that power (Vanhatalo et al., 2007). It can
overestimate `CP` (Leo et al., 2022). It needs a specific test ride, so it does not
estimate thresholds from ordinary rides. It could ship later as a test method.

### 3.9 Critical speed for running

Critical speed is the same idea for speed. Distance covered is a straight line in
time: `d = CS · t + D′`, where `D′` is the distance that can be covered above
critical speed (Hughson et al., 1984). Critical speed sits close to the highest
steady metabolic state in trained runners (Smith and Jones, 2001; Nixon et al.,
2021). The training-data evidence is in section 3.2 (Smyth and Muniz-Pumares,
2020).

Running speed adds error that power does not have. Satellite-positioning speed is
noisy. Hills change the cost of a given speed. Treadmill speed and outdoor speed
are different machines (D295). The method uses only what the recording supplies;
it does not adjust for hills.

## 4. Why only these three

- **One model per operation.** D230 gives each method a fixed operation name.
  Picking the model with the smallest error, as Hill (1993) suggests, would make
  the method depend on the data. The result could not say which arithmetic produced
  it.
- **Exact arithmetic.** The two linear fits and the fraction rule have closed-form
  answers. They give the same digits in Rust, in WebAssembly, and in a test file.
  A nonlinear fit needs starting values and a stopping rule, and two builds can
  stop at different digits.
- **The inputs decide accuracy.** Mattioni Maturana et al. (2018) and Karsten et
  al. (2015) show that the choice of efforts and durations moves `CP` more than the
  choice among two-parameter forms. Rules for the inputs give more accuracy than a
  more complex model.
- **The work-time form over the inverse-time form.** Both are linear. The
  work-time form is the one most field studies report, and the inverse-time form
  tends to the highest `CP` (Gaesser et al., 1995). Both give the same answer when
  the points lie exactly on the curve.

## 5. Proposed methods

### 5.1 Shared inputs and rules

These rules apply to `critical_power_linear_work_time` and
`critical_speed_linear_distance_time`. Section 5.4 lists the rules for the fraction
rule.

**Best efforts.** The method computes the best mean power (or speed) at each chosen
duration with the best-efforts calculation (D306) and its declared gap rule. The
best-efforts calculation's fixed list (5 s, 1 min, 5 min, 20 min, 60 min) has only
two durations in the model's range. So the threshold methods pass their own list of
durations to the same best-efforts arithmetic. They do not read a saved
best-efforts result.

**Parameters**, each recorded in the result's `parameters`:

| Name | Default | Allowed |
|---|---|---|
| `durations_s` | `180, 420, 720, 1200` | 3 to 6 whole numbers of seconds, each from 120 to 1200, all different |
| `window_days` | 90 | 1 to 180 |
| `end_date` | the day the calculation runs | any date |
| `sport` | required | a `sport` value |
| `machine` | required | a `machine` value other than `unknown` |
| `efforts_confirmed_maximal` | `false` | `true` only after a person confirms |

The default durations follow the 3, 7, and 12 minute field protocol (Karsten et
al., 2014, 2015) and add 20 minutes, because efforts between 12 and 20 minutes
improve agreement (Mattioni Maturana et al., 2018). A 90-day window is shorter
than the six months over which a formal test stays useful (Leo et al., 2022). It is
short enough to reflect current fitness.

**Which readings count.** Only recordings in workouts whose `sport` and `machine`
both match the parameters. `machine: unknown` never matches (D295). Only readings
from the window `end_date − window_days + 1` through `end_date`, in the athlete's
time zone. Only efforts that the gap rule says are fully covered.

**Refusals.** The calculation returns an error and no result when:

1. Fewer than three durations have a fully covered best effort.
2. The shortest duration with an effort is longer than 300 s, or the longest is
   shorter than 720 s. Efforts only under 10 minutes overestimate `CP` (Mattioni
   Maturana et al., 2018).
3. The fitted slope (`CP` or `CS`) or the fitted intercept (`W′` or `D′`) is zero
   or negative.
4. The fitted `CP` is not lower than the best mean power at the longest duration.
   The threshold cannot be higher than a power the athlete held for the longest
   effort. For speed, the same rule applies to `CS` and the best mean speed.

**Labels, not refusals.** These produce a result and say so plainly:

- `fit_acceptable: false` when the standard error of the slope is over 5 % of the
  slope, or the standard error of the intercept is over 10 % of the intercept
  (Hill and Smith, 1994). `ath` does not offer to save an intensity reference from
  such a result.
- `rides_used`: the number of distinct workouts the efforts came from. A value of 1
  means all efforts came from one ride. That is reliable only for a dedicated test
  ride with recovery between efforts.
- `overlapping_efforts`: the number of effort pairs whose time ranges overlap, such
  as a best 7 minutes inside the best 12 minutes. Overlapping efforts are not
  independent. The fit still runs.
- `sources_used`: the number of distinct device sources. More than one means two
  power meters or two watches were combined.

### 5.2 `critical_power_linear_work_time`

**Arithmetic.** For each duration `t_i` (seconds) with best mean power `P_i`
(watts), compute work `W_i = P_i · t_i` (joules). With `n` points:

```text
t̄   = (Σ t_i) / n
W̄   = (Σ W_i) / n
Sxx = Σ (t_i − t̄)²
Sxy = Σ (t_i − t̄)(W_i − W̄)
CP  = Sxy / Sxx                                   (W)
W′  = W̄ − CP · t̄                                  (J)
e_i = W_i − (CP · t_i + W′)                        (J)
s²  = Σ e_i² / (n − 2)
SE_CP = √(s² / Sxx)                                (W)
SE_W′ = √(s² · (1/n + t̄² / Sxx))                   (J)
```

This is ordinary least squares in one pass. It needs no starting values or
iterations. Compute in 64-bit floating point. Round only the reported values, to
four decimal places, as other methods do. Percentages are computed from unrounded
values.

**Results** (`calculation_result.results`):

| `name` | `unit` |
|---|---|
| `threshold_power` | W |
| `work_capacity_above_threshold` | kJ (`W′ / 1000`) |
| `threshold_power_standard_error` | W |
| `threshold_power_standard_error_pct` | % |
| `work_capacity_above_threshold_standard_error` | kJ |
| `work_capacity_above_threshold_standard_error_pct` | % |
| `fit_acceptable` | true or false |
| `rides_used`, `overlapping_efforts`, `sources_used` | count |

Each effort is also listed with its duration, mean power, workout, recording,
recording revision, start, and end.

**`method` text in the skill file:** "two-parameter critical power model fitted by
ordinary least squares of work against time to best mean powers at 120 to 1200
seconds".

### 5.3 `critical_speed_linear_distance_time`

The same arithmetic with distance in place of work: `d_i = v_i · t_i` metres, where
`v_i` is the best mean speed in m/s at duration `t_i`. The slope is `CS` in m/s and
the intercept is `D′` in metres. The same refusals and labels apply, with speed in
place of power.

Results: `threshold_speed` (m/s), `threshold_speed_standard_error` (m/s),
`threshold_speed_standard_error_pct` (%), `distance_above_threshold` (m),
`distance_above_threshold_standard_error` (m),
`distance_above_threshold_standard_error_pct` (%), and the same labels.

`D′` has no `intensity_reference` quantity. It stays in the calculation result
only (see question 4).

**`method` text:** "two-parameter critical speed model fitted by ordinary least
squares of distance against time to best mean speeds at 120 to 1200 seconds".

### 5.4 `fraction_of_best_20_minute_power`

**Arithmetic.** `threshold_power = fraction × P_1200`, where `P_1200` is the best
fully covered 1200-second mean power in the window. Default `fraction` 0.95.

**Parameters:** `fraction` (default 0.95, allowed 0.80 to 1.00), `window_days`,
`end_date`, `sport`, `machine`, `efforts_confirmed_maximal`, recorded as in 5.1.
The fraction is a parameter, so a different fraction is a different setting of the
same method, and the result records it. A different duration would be a different
method with its own operation name.

**Refusals.** No fully covered 1200-second effort in the window. `machine` is
`unknown`.

**Results:** `threshold_power` (W), `best_20_minute_power` (W), and the effort's
workout, recording, revision, start, and end. There is no error estimate.

**`method` text:** "a stated fraction, default 0.95, of the best 1200-second mean
power".

### 5.5 What the evidence must cite, and what a person must confirm

**Evidence** (D302). The calculation result lists:

- Every recording and revision read in the window, including those that supplied
  no effort.
- Every workout and revision read to find `sport` and `machine`.
- The athlete profile revision read for the time zone.
- For each effort: the recording, revision, and time range.

An `intensity_reference` saved from the result cites the `calculation_result`, and
through it the same records.

**Saved values.** `quantity` and `unit` from the table above. `basis: model`.
`method`: the operation name. `sport` and `machine` from the parameters.
`effective_date`: the `end_date`. No `environment` or `after`. The value is the
rounded result as reported.

**A person must confirm before the value becomes the one in effect** (D298):

1. That each effort was a true maximal effort for its duration. A best 20 minutes
   from a group ride or a steady climb is not. `efforts_confirmed_maximal` stays
   `false` until someone says yes.
2. That the window reflects current fitness, with no illness, injury, or long
   break inside it.
3. That the efforts came from comparable power meters, if `sources_used` is more
   than 1.
4. That `work_capacity_above_threshold` is wanted at all. Field estimates of `W′`
   have large errors (27 % in Karsten et al., 2014). Work-capacity balance targets
   depend on it.

When the athlete or coach declines, the result stays as a calculation result and no
intensity reference is written. When efforts are not confirmed, `ath` may still
save a reference only if the person asks, and its `note` says "efforts not
confirmed as maximal".

## 6. Peak power and time to exhaustion

None of the three operations writes `peak_power` or `time_to_exhaustion`.

- `peak_power` is a measurement: the best 1-second or 5-second power from the
  best-efforts calculation. The three-parameter model's `Pmax` is an extrapolation
  and is not that value. Writing measured peak power as an intensity reference is a
  separate method (question 3).
- `time_to_exhaustion` in the two-parameter model is infinite at `CP`. Above `CP`,
  `t = W′ / (P − CP)` gives a time for any chosen power, which is a prediction for
  that power, not one reference value. The long-duration models fix the time at
  which `CP` stops holding as a constant. No published, brand-free method in this
  study estimates it from rides.

## 7. Worked examples

All inputs are invented. Each test supplies the best efforts as given and checks
the outputs to four decimal places.

### 7.1 Critical power, acceptable fit

Cycling, `machine: none`, durations 180, 420, 720, and 1200 s, four different
rides, no overlaps, one source.

| `t_i` (s) | `P_i` (W) | `W_i` (J) |
|---:|---:|---:|
| 180 | 360 | 64,800 |
| 420 | 298 | 125,160 |
| 720 | 278 | 200,160 |
| 1200 | 266 | 319,200 |

Working: `t̄ = 630`, `W̄ = 177,330`, `Sxx = 579,600`, `Sxy = 144,514,800`.

| Result | Value |
|---|---:|
| `threshold_power` | 249.3354 W |
| `work_capacity_above_threshold` | 20.2487 kJ |
| `threshold_power_standard_error` | 0.5570 W |
| `threshold_power_standard_error_pct` | 0.2234 % |
| `work_capacity_above_threshold_standard_error` | 0.4100 kJ |
| `work_capacity_above_threshold_standard_error_pct` | 2.0247 % |
| `fit_acceptable` | true |
| `rides_used`, `overlapping_efforts`, `sources_used` | 4, 0, 1 |

`CP` (249.3354 W) is below the 1200-second power (266 W), so refusal 4 does not
apply.

### 7.2 Critical power, fit not acceptable

The same athlete, but the 720-second and 1200-second efforts were not maximal: 262
and 250 W. Work: 64,800, 125,160, 188,640, and 300,000 J.

| Result | Value |
|---|---:|
| `threshold_power` | 228.6646 W |
| `work_capacity_above_threshold` | 25.5913 kJ |
| `threshold_power_standard_error_pct` | 1.7608 % |
| `work_capacity_above_threshold_standard_error_pct` | 11.5806 % |
| `fit_acceptable` | false |

`W′`'s error is over 10 %, so `ath` does not offer to save an intensity reference.
Two low long efforts gave a `CP` 20.6708 W lower than in 7.1 and a larger `W′`, the
direction section 3.1 predicts.

### 7.3 Critical power, refused

Best efforts exist only at 180, 300, and 420 s. The longest is under 720 s, so
refusal 2 applies. The error message names the missing range: "needs a best effort
of 720 s or longer".

### 7.4 Fraction of best 20-minute power

The 1200-second effort in 7.1 is 266 W. With the default fraction 0.95:
`threshold_power = 252.7 W`. `best_20_minute_power = 266 W`. This is 3.3646 W above
the critical power from the same data in 7.1, which is the opposite of the
average direction in Karsten et al. (2021). The two methods can disagree in either
direction for one athlete.

### 7.5 Critical speed

Running, `machine: none`, durations 180, 420, 720, and 1200 s.

| `t_i` (s) | `v_i` (m/s) | `d_i` (m) |
|---:|---:|---:|
| 180 | 5.0 | 900 |
| 420 | 4.5 | 1,890 |
| 720 | 4.3 | 3,096 |
| 1200 | 4.2 | 5,040 |

Working: `t̄ = 630`, `d̄ = 2,731.5`, `Sxx = 579,600`, `Sxy = 2,349,540`.

| Result | Value |
|---|---:|
| `threshold_speed` | 4.0537 m/s |
| `distance_above_threshold` | 177.6522 m |
| `threshold_speed_standard_error` | 0.0115 m/s |
| `threshold_speed_standard_error_pct` | 0.2843 % |
| `distance_above_threshold_standard_error` | 8.4826 m |
| `distance_above_threshold_standard_error_pct` | 4.7749 % |
| `fit_acceptable` | true |

## 8. Sources

- Allen H, Coggan A (2010). *Training and Racing with a Power Meter*, 2nd ed.
  VeloPress.
- Borszcz FK, Tramontin AF, Bossi AH, Carminatti LJ, Costa VP (2018). Functional
  threshold power in cyclists: validity of the concept and physiological
  responses. *Int J Sports Med* 39(10):737–742.
  [doi:10.1055/s-0044-101546](https://doi.org/10.1055/s-0044-101546)
- Borszcz FK, Tramontin AF, Costa VP (2019). Is the functional threshold power
  interchangeable with the maximal lactate steady state in trained cyclists? *Int J
  Sports Physiol Perform* 14(8):1029–1035.
  [doi:10.1123/ijspp.2018-0572](https://doi.org/10.1123/ijspp.2018-0572)
- Bull AJ, Housh TJ, Johnson GO, Perry SR (2000). Effect of mathematical modeling
  on the estimation of critical power. *Med Sci Sports Exerc* 32(2):526–530.
  [doi:10.1097/00005768-200002000-00040](https://doi.org/10.1097/00005768-200002000-00040)
- Bundle MW, Hoyt RW, Weyand PG (2003). High-speed running performance: a new
  approach to assessment and prediction. *J Appl Physiol* 95(5):1955–1962.
  [doi:10.1152/japplphysiol.00921.2002](https://doi.org/10.1152/japplphysiol.00921.2002)
- Clark IE, Vanhatalo A, Thompson C, et al. (2019). Dynamics of the power-duration
  relationship during prolonged endurance exercise and influence of carbohydrate
  ingestion. *J Appl Physiol* 127(3):726–736.
  [doi:10.1152/japplphysiol.00207.2019](https://doi.org/10.1152/japplphysiol.00207.2019)
- Drake JP, Finke A, Ferguson RA (2024). Modelling human endurance: power laws vs
  critical power. *Eur J Appl Physiol* 124:507–526.
  [doi:10.1007/s00421-023-05274-5](https://doi.org/10.1007/s00421-023-05274-5)
- Gaesser GA, Carnevale TJ, Garfinkel A, Walter DO, Womack CJ (1995). Estimation
  of critical power with nonlinear and linear models. *Med Sci Sports Exerc*
  27(10):1430–1438. [PubMed 8531615](https://pubmed.ncbi.nlm.nih.gov/8531615/)
- Galán-Rioja MÁ, González-Mohíno F, Poole DC, González-Ravé JM (2020). Relative
  proximity of critical power and metabolic/ventilatory thresholds: systematic
  review and meta-analysis. *Sports Med* 50(10):1771–1783.
  [doi:10.1007/s40279-020-01314-8](https://doi.org/10.1007/s40279-020-01314-8)
- Hill DW (1993). The critical power concept: a review. *Sports Med*
  16(4):237–254.
  [doi:10.2165/00007256-199316040-00003](https://doi.org/10.2165/00007256-199316040-00003)
- Hill DW, Smith JC (1994). A method to ensure the accuracy of estimates of
  anaerobic capacity derived using the critical power concept. *J Sports Med Phys
  Fitness* 34(1):23–37.
- Hopkins WG, Edmond IM, Hamilton BH, Macfarlane DJ, Ross BH (1989). Relation
  between power and endurance for treadmill running of short duration.
  *Ergonomics* 32(12):1565–1571.
  [doi:10.1080/00140138908966925](https://doi.org/10.1080/00140138908966925)
- Hughson RL, Orok CJ, Staudt LE (1984). A high velocity treadmill running test to
  assess endurance running potential. *Int J Sports Med* 5(1):23–25.
  [doi:10.1055/s-2008-1025875](https://doi.org/10.1055/s-2008-1025875)
- Inglis EC, Iannetta D, Passfield L, Murias JM (2020). Maximal lactate steady
  state versus the 20-minute functional threshold power test in well-trained
  individuals: "watts" the big deal? *Int J Sports Physiol Perform* 15(4):541–547.
  [doi:10.1123/ijspp.2019-0214](https://doi.org/10.1123/ijspp.2019-0214)
- Jones AM, Vanhatalo A, Burnley M, Morton RH, Poole DC (2010). Critical power:
  implications for determination of VO2max and exercise tolerance. *Med Sci Sports
  Exerc* 42(10):1876–1890.
  [doi:10.1249/MSS.0b013e3181d9cf7f](https://doi.org/10.1249/MSS.0b013e3181d9cf7f)
- Jones AM, Burnley M, Black MI, Poole DC, Vanhatalo A (2019). The maximal
  metabolic steady state: redefining the "gold standard". *Physiol Rep*
  7(10):e14098. [doi:10.14814/phy2.14098](https://doi.org/10.14814/phy2.14098)
- Karsten B, Jobson SA, Hopker J, Jimenez A, Beedie C (2014). High agreement
  between laboratory and field estimates of critical power in cycling. *Int J
  Sports Med* 35(4):298–303.
  [doi:10.1055/s-0033-1349844](https://doi.org/10.1055/s-0033-1349844)
- Karsten B, Jobson SA, Hopker J, Stevens L, Beedie C (2015). Validity and
  reliability of critical power field testing. *Eur J Appl Physiol*
  115(1):197–204.
  [doi:10.1007/s00421-014-3001-z](https://doi.org/10.1007/s00421-014-3001-z)
- Karsten B, Petrigna L, Klose A, Bianco A, Townsend N, Triska C (2021).
  Relationship between the critical power test and a 20-min functional threshold
  power test in cycling. *Front Physiol* 11:613151.
  [doi:10.3389/fphys.2020.613151](https://doi.org/10.3389/fphys.2020.613151)
- Leo P, Spragg J, Podlogar T, Lawley JS, Mujika I (2022). Power profiling and the
  power-duration relationship in cycling: a narrative review. *Eur J Appl Physiol*
  122:301–316.
  [doi:10.1007/s00421-021-04833-y](https://doi.org/10.1007/s00421-021-04833-y)
- MacInnis MJ, Thomas ACQ, Phillips SM (2019). The reliability of 4-minute and
  20-minute time trials and their relationships to functional threshold power in
  trained cyclists. *Int J Sports Physiol Perform* 14(1):38–45.
  [doi:10.1123/ijspp.2018-0100](https://doi.org/10.1123/ijspp.2018-0100)
- Mattioni Maturana F, Fontana FY, Pogliaghi S, Passfield L, Murias JM (2018).
  Critical power: how different protocols and models affect its determination.
  *J Sci Med Sport* 21(7):742–747.
  [doi:10.1016/j.jsams.2017.11.015](https://doi.org/10.1016/j.jsams.2017.11.015)
- Maunder E, Seiler S, Mildenhall MJ, Kilding AE, Plews DJ (2021). The importance
  of "durability" in the physiological profiling of endurance athletes. *Sports
  Med* 51(8):1619–1628.
  [doi:10.1007/s40279-021-01459-0](https://doi.org/10.1007/s40279-021-01459-0)
- Monod H, Scherrer J (1965). The work capacity of a synergic muscular group.
  *Ergonomics* 8(3):329–338.
  [doi:10.1080/00140136508930810](https://doi.org/10.1080/00140136508930810)
- Moritani T, Nagata A, deVries HA, Muro M (1981). Critical power as a measure of
  physical work capacity and anaerobic threshold. *Ergonomics* 24(5):339–350.
  [doi:10.1080/00140138108924856](https://doi.org/10.1080/00140138108924856)
- Morton RH (1996). A 3-parameter critical power model. *Ergonomics*
  39(4):611–619.
  [doi:10.1080/00140139608964484](https://doi.org/10.1080/00140139608964484)
- Morton RH (2006). The critical power and related whole-body bioenergetic models.
  *Eur J Appl Physiol* 96(4):339–354.
  [doi:10.1007/s00421-005-0088-2](https://doi.org/10.1007/s00421-005-0088-2)
- Muniz-Pumares D, Karsten B, Triska C, Glaister M (2019). Methodological
  approaches and related challenges associated with the determination of critical
  power and curvature constant. *J Strength Cond Res* 33(2):584–596.
  [doi:10.1519/JSC.0000000000002977](https://doi.org/10.1519/JSC.0000000000002977)
- Nixon RJ, Kranen SH, Vanhatalo A, Jones AM (2021). Steady-state VO2 above MLSS:
  evidence that critical speed better represents maximal metabolic steady state in
  well-trained runners. *Eur J Appl Physiol* 121:3133–3144.
  [doi:10.1007/s00421-021-04780-8](https://doi.org/10.1007/s00421-021-04780-8)
- Parker Simpson L, Kordi M (2017). Comparison of critical power and W′ derived
  from 2 or 3 maximal tests. *Int J Sports Physiol Perform* 12(6):825–830.
  [doi:10.1123/ijspp.2016-0371](https://doi.org/10.1123/ijspp.2016-0371)
- Peronnet F, Thibault G (1989). Mathematical analysis of running performance and
  world running records. *J Appl Physiol* 67(1):453–465.
  [doi:10.1152/jappl.1989.67.1.453](https://doi.org/10.1152/jappl.1989.67.1.453)
- Pinot J, Grappe F (2011). The record power profile to assess performance in
  elite cyclists. *Int J Sports Med* 32(11):839–844.
  [doi:10.1055/s-0031-1279773](https://doi.org/10.1055/s-0031-1279773)
- Poole DC, Burnley M, Vanhatalo A, Rossiter HB, Jones AM (2016). Critical power:
  an important fatigue threshold in exercise physiology. *Med Sci Sports Exerc*
  48(11):2320–2334.
  [doi:10.1249/MSS.0000000000000939](https://doi.org/10.1249/MSS.0000000000000939)
- Puchowicz MJ, Baker J, Clarke DC (2020). Development and field validation of an
  omni-domain power-duration model. *J Sports Sci* 38(7):801–813.
  [doi:10.1080/02640414.2020.1735609](https://doi.org/10.1080/02640414.2020.1735609)
- Quod MJ, Martin DT, Martin JC, Laursen PB (2010). The power profile predicts road
  cycling MMP. *Int J Sports Med* 31(6):397–401.
  [doi:10.1055/s-0030-1247528](https://doi.org/10.1055/s-0030-1247528)
- Riegel PS (1981). Athletic records and human endurance. *Am Sci* 69(3):285–290.
- Smith CG, Jones AM (2001). The relationship between critical velocity, maximal
  lactate steady-state velocity and lactate turnpoint velocity in runners. *Eur J
  Appl Physiol* 85(1–2):19–26.
  [doi:10.1007/s004210100384](https://doi.org/10.1007/s004210100384)
- Smyth B, Muniz-Pumares D (2020). Calculation of critical speed from raw training
  data in recreational marathon runners. *Med Sci Sports Exerc* 52(12):2637–2645.
  [doi:10.1249/MSS.0000000000002412](https://doi.org/10.1249/MSS.0000000000002412)
- Triska C, Karsten B, Heidegger B, et al. (2017). Reliability of the parameters of
  the power-duration relationship using maximal effort time-trials under
  laboratory conditions. *PLoS One* 12(12):e0189776.
  [doi:10.1371/journal.pone.0189776](https://doi.org/10.1371/journal.pone.0189776)
- Valenzuela PL, Morales JS, Foster C, Lucia A, de la Villa P (2018). Is the
  functional threshold power a valid surrogate of the lactate threshold? *Int J
  Sports Physiol Perform* 13(10):1293–1298.
  [doi:10.1123/ijspp.2018-0008](https://doi.org/10.1123/ijspp.2018-0008)
- Vanhatalo A, Doust JH, Burnley M (2007). Determination of critical power using a
  3-min all-out cycling test. *Med Sci Sports Exerc* 39(3):548–555.
  [doi:10.1249/mss.0b013e31802dd3e6](https://doi.org/10.1249/mss.0b013e31802dd3e6)

Every DOI above was resolved on 2026-11-27, and the title it returned matches the
citation. The three sources without a DOI (Allen and Coggan, 2010; Hill and Smith,
1994; Riegel, 1981) are cited from the reference lists of the reviews above.
Findings quoted from Leo et al. (2022) and from abstracts should be checked against
the full text when the decision is written.

## 9. Questions for the maintainer

1. **Which methods ship in 3.0.0?**
   - (a) The three in section 1.
   - (b) Only `critical_power_linear_work_time` and
     `critical_speed_linear_distance_time`.
   - (c) Option (a) plus the three-parameter model.

   I would pick (a). The fraction rule is what many coaches already plan from, and
   naming it lets the record hold both values honestly. The three-parameter model
   adds a harder fit for a value that differs mainly by method.

2. **What happens when the efforts are not confirmed as maximal?**
   - (a) Show the result. Save an intensity reference only when a person confirms
     the efforts.
   - (b) Show the result. Save one when asked, with a note saying the efforts were
     not confirmed.
   - (c) Refuse the calculation.

   I would pick (b). The person decides, the record says what was not confirmed,
   and nothing is guessed silently.

3. **Should 3.0.0 write measured `peak_power` as an intensity reference?**
   - (a) No. Leave `peak_power` to devices (D303) and to people who enter it.
   - (b) Yes, as a separate method that takes the best 1-second power from the
     best-efforts calculation.

   I would pick (a). No 3.0.0 calculation needs it, and the best effort is already
   available as a calculation result.

4. **Where does `D′`, the distance above critical speed, go?**
   - (a) In the calculation result only.
   - (b) Add an `intensity_reference` quantity, `distance_capacity_above_threshold`,
     in metres.

   I would pick (a). No 3.0.0 target uses it, and a new quantity can be added in a
   later minor version when one does.

5. **What are the skill names?**
   - (a) One skill, `thresholds-from-best-efforts`, holding all three operations.
   - (b) Two skills: `critical-power` (both critical power and the fraction rule)
     and `critical-speed`.
   - (c) Three skills, one for each operation.

   I would pick (b). People ask for critical power or critical speed by those names,
   and a cyclist's skill should not explain running.
