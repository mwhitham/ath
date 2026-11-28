# Further threshold methods for 3.0.0

Study written on 2026-11-28 as a supplement to
[thresholds-from-rides-study.md](thresholds-from-rides-study.md), called "the main
study" below. It serves D309 and the "Thresholds from rides" row of spec section 6.
All numbers in the worked examples are invented. No real export was used.

## 1. What this supplement does

The maintainer has decided that 3.0.0 ships every threshold method that has real
published evidence, not only the three in the main study. The `intensity_reference`
record gains four quantities and one basis for that purpose:

| `quantity` | Unit | Meaning |
|---|---|---|
| `aerobic_threshold_heart_rate` | bpm | Heart rate at the first threshold |
| `aerobic_threshold_power` | W | Power at the first threshold |
| `aerobic_threshold_speed` | m/s | Speed at the first threshold |
| `distance_capacity_above_threshold` | m | The distance that can be covered above critical speed, written D′ |

| `basis` | Meaning |
|---|---|
| `recorded` | A value taken from the athlete's own ordinary recordings |

The other bases stay as spec section 4.3 lists them: `test`, `model`, `device`, and
`set`.

This supplement specifies 14 more operations. Each fits one fixed model or applies
one fixed rule (D230). Section 12 lists every method in both studies. Section 13 lists
the methods looked at and left out.

**How the basis is chosen.** A method fitted to best efforts from ordinary training
writes `basis: model`, as in the main study. A method that reads a dedicated test
workout, which a person names, writes `basis: test`. A method that reads one best
value from ordinary recordings without a model writes `basis: recorded`. The basis
says where the inputs came from. The method name says what was done to them.

**No aerobic threshold is computed in 3.0.0.** Section 10 gives the reason. The three
aerobic quantities come from laboratory tests that a person enters, from device
settings (D303), or from a person who sets them.

## 2. Rules shared with the main study

### 2.1 What carries over unchanged

These rules from the main study apply to every method here unless a section says
otherwise:

- Best efforts come from the best-efforts arithmetic (D306) with its declared gap
  rule. A method passes its own list of durations. It does not read a saved
  best-efforts result (main study 5.1).
- Only recordings in workouts whose `sport` and `machine` match the parameters are
  read. `machine: unknown` never matches (D295).
- The window runs from `end_date − window_days + 1` through `end_date`, in the
  athlete's time zone.
- The labels `rides_used`, `overlapping_efforts`, and `sources_used` (main study
  5.1).
- The evidence rules, the saved-value rules, and the four confirmations (main study
  5.5). Each section below adds what is specific to it.
- When a person declines, the result stays a calculation result and no intensity
  reference is written. When inputs are not confirmed, `ath` saves a reference only
  if the person asks, and its `note` says what was not confirmed.

### 2.2 Arithmetic and rounding

All arithmetic uses 64-bit binary floating point (IEEE 754 binary64). Use only
addition, subtraction, multiplication, division, and square root. Do not use fused
multiply-add. Sum over efforts in order of increasing duration. Evaluate each formula
in the order written, left to right. These rules make Rust, WebAssembly, and a test
file produce the same bits, because IEEE 754 rounds each of those five operations
exactly one way.

Round only the reported values, to four decimal places, as the other methods do.
Compute percentages and labels from unrounded values.

### 2.3 Fit quality for every fitted method

`fit_acceptable` is `false` when the standard error of the threshold (`CP` or `CS`)
is over 5 % of the threshold, or the standard error of the capacity (`W′` or `D′`)
is over 10 % of the capacity (Hill and Smith, 1994). `ath` does not offer to save an
intensity reference from such a result. A person may still ask, as in 2.1.

Every fitted method also refuses when the best mean values do not fall as duration
rises. A best mean power over a longer duration that is equal to or higher than the
one over a shorter duration means the shorter effort was not maximal. The fit would
then describe pacing, not capacity.

### 2.4 The new capacity quantity for running

The main study left D′ in the calculation result because no quantity held it
(its question 4). With `distance_capacity_above_threshold` added,
`critical_speed_linear_distance_time` can write D′ too, with `basis: model`. This
supplement does not change that operation's arithmetic. The change to its saved
values is listed in section 12 so the build can apply it.

## 3. The nonlinear fitting procedure

Two operation families need a nonlinear fit: the hyperbolic form and the
three-parameter form. Both use the procedure below. It is a damped Gauss–Newton
method with a fixed start, a fixed step rule, and a fixed stopping rule. It gives the
same digits everywhere when 2.2 is followed.

**Terms.** The parameters are a list `θ` of length `p` (2 or 3). Each effort `i` has
an observed value `y_i` and a model value `f_i(θ)`. The residual is
`r_i = y_i − f_i(θ)`. The sum of squares is `S(θ) = Σ r_i²`. The row `j_i` holds the
partial derivatives of `f_i` with respect to each parameter, in the order of `θ`.

**Procedure.**

1. Set `θ` to the starting values that the operation defines. Compute `S = S(θ)`.
2. For iteration `m = 1, 2, …, 100`:
   1. Compute `A = Σ j_iᵀ j_i` (a `p × p` matrix) and `g = Σ j_iᵀ r_i` (a list of
      length `p`), summing over efforts in order of increasing duration.
   2. Solve `A · δ = g` for the step `δ`:
      - For `p = 2`: `det = A₀₀·A₁₁ − A₀₁·A₁₀`;
        `δ₀ = (g₀·A₁₁ − A₀₁·g₁) / det`; `δ₁ = (A₀₀·g₁ − A₁₀·g₀) / det`.
      - For `p = 3`: write the rows of `A` as `(a, b, c)`, `(d, e, f)`, `(g, h, i)`.
        The cofactor matrix is
        `C = [[e·i − f·h, −(b·i − c·h), b·f − c·e], [−(d·i − f·g), a·i − c·g, −(a·f − c·d)], [d·h − e·g, −(a·h − b·g), a·e − b·d]]`.
        `det = a·C₀₀ + b·C₁₀ + c·C₂₀`. The inverse is `A⁻¹ = C / det`, element by
        element. `δ_r = Σ_s A⁻¹_rs · g_s`, summed over `s = 0, 1, 2` in order.
      - If `det` is zero, negative, or not finite, refuse.
   3. Set `λ = 1`. For `h = 0, 1, …, 30`: let `θ′ = θ + λ·δ`. If `θ′` is inside the
      operation's bounds and `S(θ′) ≤ S`, accept `θ′` and stop trying. Otherwise set
      `λ = λ / 2`. If no `θ′` is accepted after 31 tries, refuse.
   4. If, for every parameter, `|θ′_r − θ_r| ≤ 10⁻¹⁰ · |θ′_r|`, set `θ = θ′` and stop:
      the fit has converged at iteration `m`.
   5. Otherwise set `θ = θ′` and `S = S(θ′)`, and go to the next iteration.
3. If 100 iterations pass without converging, refuse.

**Standard errors.** Recompute `A` at the final `θ`. Let `s² = S / (n − p)`, where `n`
is the number of efforts. The estimated covariance is `s² · A⁻¹`. The standard error
of each parameter is the square root of its diagonal entry. These are the usual
large-sample estimates for nonlinear least squares. They are approximate for four to
six points.

**Refusal message.** Every refusal in this section says "the fit did not converge"
and names the step: a singular matrix, no accepted step, or 100 iterations.

The procedure reports `iterations`, the value of `m` at which it converged, and
`sum_of_squares`, the final `S`. A test checks both. They make a wrong
implementation easy to find.

## 4. Critical power: three more model forms

All three operations in this section use the shared inputs of main study 5.1 with
these changes:

- `sport` is `cycling` with any `machine` except `unknown`, or `rowing` with
  `machine: rowing_machine`. Critical power from separate efforts on a rowing
  machine agreed with the 3-minute rowing test (Cheng et al., 2012), so the model
  applies to rowing-machine power. On-water rowing has no common power measurement
  and is not accepted.
- `durations_s` defaults are the same as the main study, except for the
  three-parameter form (4.3).
- Refusals 1 to 4 of main study 5.1 apply, plus the falling-values refusal of 2.3.

### 4.1 `critical_power_linear_inverse_time`

**Model.** `P = CP + W′ · (1 / t)`, fitted by ordinary least squares of power against
the inverse of time. The intercept is `CP`; the slope is `W′` (Hill, 1993; Gaesser
et al., 1995).

**Why it ships.** It is one of the three standard forms, and published values often
use it. It tends to give the highest `CP` of the three forms (Gaesser et al., 1995;
Bull et al., 2000). It also weights the errors in power, which suits best efforts at
fixed durations: the duration is exact and the power carries the error (Patoz et al.,
2021a).

**Arithmetic.** For each duration `t_i` (s) with best mean power `P_i` (W), let
`x_i = 1 / t_i`. With `n` points:

```text
x̄   = (Σ x_i) / n
P̄   = (Σ P_i) / n
Sxx = Σ (x_i − x̄)²
Sxy = Σ (x_i − x̄)(P_i − P̄)
W′  = Sxy / Sxx                                    (J)
CP  = P̄ − W′ · x̄                                   (W)
e_i = P_i − (CP + W′ · x_i)                         (W)
s²  = Σ e_i² / (n − 2)
SE_W′ = √(s² / Sxx)                                 (J)
SE_CP = √(s² · (1/n + x̄² / Sxx))                    (W)
```

**Results.** The same names and units as `critical_power_linear_work_time` (main
study 5.2). `work_capacity_above_threshold` is `W′ / 1000` in kJ.

**Writes.** `threshold_power` and `work_capacity_above_threshold`, `basis: model`,
`method: critical_power_linear_inverse_time`.

**`method` text in the skill file:** "two-parameter critical power model fitted by
ordinary least squares of power against the inverse of time to best mean powers at
120 to 1200 seconds".

**Worked example.** The inputs of main study 7.1: cycling, `machine: none`, 180,
420, 720, and 1200 s at 360, 298, 278, and 266 W, four rides, no overlaps, one
source.

Working: `x̄ = 0.0025396825`, `P̄ = 300.5`, `Sxx = 1.3356639 × 10⁻⁵`.

| Result | Value |
|---|---:|
| `threshold_power` | 250.1873 W |
| `work_capacity_above_threshold` | 19.8106 kJ |
| `threshold_power_standard_error` | 0.6202 W |
| `threshold_power_standard_error_pct` | 0.2479 % |
| `work_capacity_above_threshold_standard_error` | 0.1982 kJ |
| `work_capacity_above_threshold_standard_error_pct` | 1.0005 % |
| `fit_acceptable` | true |

`CP` is 0.8519 W above the work-time result for the same data (249.3354 W), the
order Gaesser et al. (1995) report.

### 4.2 `critical_power_hyperbolic`

**Model.** `t = W′ / (P − CP)`, fitted by nonlinear least squares **on time**: the
fit minimises `Σ (t_i − W′ / (P_i − CP))²`.

**Why on time.** Fitting the same equation on power, `P = CP + W′ / t`, is linear in
both parameters. Its least-squares answer is exactly the inverse-time fit in 4.1. A
separate operation on power would repeat 4.1 under another name. The published
nonlinear form fits time as the dependent value (Gaesser et al., 1995; Bull et al.,
2000; Hill, 1993). That form is what this operation reproduces.

**What this means for best efforts.** On best efforts at fixed durations the error is
in power, not time, so fitting on time is not the statistically matched choice (Patoz
et al., 2021a). In running data, the choice of fitting axis had no significant effect
on critical speed or D′; the choice of model did (Patoz et al., 2021b). This
operation ships so that a value computed this way elsewhere can be reproduced and
labelled. The skill file says that 4.1 matches best-effort inputs better.

**Fit.** The procedure in section 3 with:

| Item | Value |
|---|---|
| `θ` | `(CP, W′)` |
| `y_i`, `f_i` | `t_i`, `W′ / (P_i − CP)` |
| `j_i` | `(W′ / (P_i − CP)², 1 / (P_i − CP))` |
| Start | `CP` and `W′` from the linear work-time fit (main study 5.2) |
| Bounds | `0 < CP < min P_i`, `W′ > 0` |

If the starting `CP` is not below `min P_i`, refusal 4 of main study 5.1 already
applies, because with falling values `min P_i` is the power at the longest duration.

**Results.** As in 4.1, plus `iterations` and `sum_of_squares` (s²). The standard
errors come from section 3.

**Writes.** `threshold_power` and `work_capacity_above_threshold`, `basis: model`,
`method: critical_power_hyperbolic`.

**`method` text:** "two-parameter critical power model t = W′ / (P − CP) fitted by
nonlinear least squares on time to best mean powers at 120 to 1200 seconds".

**Worked example.** The inputs of 4.1. Start: `CP = 249.33540373`,
`W′ = 20248.69565217`. After iteration 1: `CP = 248.58427778`,
`W′ = 20943.73206163`.

| Result | Value |
|---|---:|
| `threshold_power` | 248.5715 W |
| `work_capacity_above_threshold` | 20.9516 kJ |
| `threshold_power_standard_error` | 0.4215 W |
| `threshold_power_standard_error_pct` | 0.1696 % |
| `work_capacity_above_threshold_standard_error` | 0.4416 kJ |
| `work_capacity_above_threshold_standard_error_pct` | 2.1077 % |
| `fit_acceptable` | true |
| `iterations` | 6 |
| `sum_of_squares` | 148.8867 s² |

### 4.3 `critical_power_three_parameter`

**Model.** The three-parameter model adds `Pmax`, the power at which time to
exhaustion is zero (Morton, 1996):

```text
t = W′ / (P − CP) − W′ / (Pmax − CP)
```

Solving for power gives the same model in the form fitted here:

```text
P = CP + W′ / (t + k),    where k = W′ / (Pmax − CP)  (s)
Pmax = CP + W′ / k
```

**Fitted on power.** The inputs are best mean powers at fixed durations, so the
error is in power. The fit minimises `Σ (P_i − CP − W′ / (t_i + k))²`. This follows
the rule that the fit should minimise error in the measured value (Patoz et al.,
2021a). The model was fitted to mean maximal power from racing in professional
cyclists (Vinetti et al., 2023).

**Evidence.**

- The model described exhaustion times from about 20 s to about 16 minutes in a
  laboratory study. `CP` was the same as the two-parameter value (177 W); `W′` was
  higher (17.0 vs 15.9 kJ) (Vinetti et al., 2019).
- In race data from mean maximal powers between 10 s and 10 minutes, it gave a `CP`
  4 ± 2 W lower and a `W′` 2.3 ± 1.1 kJ higher than the two-parameter model (Vinetti
  et al., 2023).
- It gives a lower `CP` and a larger `W′` than the two-parameter forms in most
  comparisons (Gaesser et al., 1995; Bull et al., 2000). In running, its critical
  speed was about 6 % lower and its D′ about 2.5 times larger (Patoz et al., 2021b).
- Its `Pmax` is lower than measured maximal power: 1184 W against 1554 W in one
  study (Vinetti et al., 2019).

**Inputs.** As in main study 5.1, with different durations:

| Name | Default | Allowed |
|---|---|---|
| `durations_s` | `30, 60, 180, 420, 720, 1200` | 4 to 8 whole numbers of seconds, each from 20 to 1200, all different |

Refusal 2 of main study 5.1 changes: refuse when the shortest duration with an effort
is longer than 60 s, or the longest is shorter than 720 s. The model needs a short
effort to bend the curve, and long efforts to fix `CP`. At least four efforts are
needed, so that `n − 3` is at least 1.

**Fit.** The procedure in section 3 with:

| Item | Value |
|---|---|
| `θ` | `(CP, W′, k)` |
| `y_i`, `f_i` | `P_i`, `CP + W′ / (t_i + k)` |
| `j_i` | `(1, 1 / (t_i + k), −W′ / (t_i + k)²)` |
| Start | `CP₀` and `W′₀` from the linear work-time fit (main study 5.2) over all the efforts. `k₀ = W′₀ / (P₁ − CP₀) − t₁`, where `t₁` and `P₁` are the shortest effort. If `k₀ < 1`, set `k₀ = 1` |
| Bounds | `CP > 0`, `W′ > 0`, `k > 0` |

The start for `k` makes the starting curve pass through the shortest effort. When
the short efforts lie at or above the two-parameter line, the best `k` is zero or
less. The model then adds nothing, the steps push `k` toward zero, and the fit
refuses. The message adds: "the short efforts do not bend the curve; use a
two-parameter method".

**Results.**

| `name` | `unit` |
|---|---|
| `threshold_power` | W |
| `work_capacity_above_threshold` | kJ |
| `maximal_power_from_model` | W |
| `time_offset` | s (`k`) |
| `threshold_power_standard_error`, `_pct` | W, % |
| `work_capacity_above_threshold_standard_error`, `_pct` | kJ, % |
| `time_offset_standard_error`, `_pct` | s, % |
| `maximal_power_from_model_standard_error` | W |
| `fit_acceptable` | true or false (2.3; `k` and `Pmax` are not part of the test) |
| `iterations`, `sum_of_squares` | count, W² |
| `rides_used`, `overlapping_efforts`, `sources_used` | count |

The standard error of `Pmax` uses the gradient `(1, 1 / k, −W′ / k²)`:
`Var(Pmax) = s² · gᵀ A⁻¹ g`, summed in index order.

**Writes.** `threshold_power` and `work_capacity_above_threshold`, `basis: model`,
`method: critical_power_three_parameter`.

**`Pmax` is not written as `peak_power`.** It stays in the calculation result only.
It is an extrapolation and runs well below measured maximal power (Vinetti et al.,
2019; Bosquet et al., 2006 for speed). The value in effect is the latest one,
whatever its basis (spec 4.3). A model `Pmax` saved after a measured peak power would
replace it with a value known to be too low. Measured peak power has its own methods
in section 9.

**What a person must confirm,** beyond main study 5.5: that the short efforts (30 s
and 60 s by default) were true sprints. A 30-second best taken from a climb or a
town sign is often not.

**`method` text:** "three-parameter critical power model P = CP + W′ / (t + k)
fitted by nonlinear least squares on power to best mean powers at 20 to 1200
seconds".

**Worked example.** Cycling, `machine: none`, six rides, no overlaps, one source.

| `t_i` (s) | 30 | 60 | 180 | 420 | 720 | 1200 |
|---|---:|---:|---:|---:|---:|---:|
| `P_i` (W) | 720 | 540 | 360 | 298 | 278 | 266 |

Start: `CP₀ = 252.74685193`, `W′₀ = 17275.11940947`, `k₀ = 6.97164905`.

| Result | Value |
|---|---:|
| `threshold_power` | 246.4142 W |
| `work_capacity_above_threshold` | 22.8676 kJ |
| `maximal_power_from_model` | 1499.7462 W |
| `time_offset` | 18.2454 s |
| `threshold_power_standard_error` | 1.1373 W |
| `threshold_power_standard_error_pct` | 0.4616 % |
| `work_capacity_above_threshold_standard_error` | 0.3618 kJ |
| `work_capacity_above_threshold_standard_error_pct` | 1.5822 % |
| `time_offset_standard_error` | 0.7367 s |
| `time_offset_standard_error_pct` | 4.0377 % |
| `maximal_power_from_model_standard_error` | 32.3048 W |
| `fit_acceptable` | true |
| `iterations` | 5 |
| `sum_of_squares` | 6.4324 W² |

The first draft of this table said 6 iterations. The stopping rule in section 3
stops at 5: the largest relative change is about 7 × 10⁻⁷ after iteration 4 and
about 2 × 10⁻¹⁶ after iteration 5. Every other value is unchanged.

The four longer efforts are those of 4.1. `CP` is 2.9212 W below the work-time
result and `W′` is 2.6189 kJ larger, the direction the evidence predicts.

**Refused example.** The same efforts with 900 W at 30 s and 560 W at 60 s. These lie
above the two-parameter line. The steps drive `k` toward zero until no step is
accepted, and the fit refuses with "the short efforts do not bend the curve; use a
two-parameter method".

## 5. `fraction_of_best_8_minute_power`

**Rule.** `threshold_power = fraction × P_480`, where `P_480` is the best fully
covered 480-second mean power in the window. Default `fraction` 0.90.

**Origin.** A coaching field test takes 90 % of the mean power of an 8-minute
maximal effort as the threshold. Its protocol uses two 8-minute efforts with
recovery between them. Leo et al. (2022) list it among the fixed-fraction rules.
This method takes the best single 480-second mean power in the window.

**Evidence, stated plainly.** It is weak. One laboratory study compared the estimate
with power at several lactate thresholds (Gavin et al., 2012). The estimate matched
power at a fixed blood lactate of 4.0 mmol/L. It was higher than power at the
threshold defined by a 1 mmol/L rise in lactate. The abstract reports that power at
the lactate threshold was not related to 8-minute power. The authors concluded the
estimate is equivalent to only one of the lactate-threshold definitions. No study
found here compared it with critical power or with the maximal lactate steady state.
Leo et al. (2022) do not recommend single-effort tests.

**Parameters.** `fraction` (default 0.90, allowed 0.80 to 1.00), `window_days`
(default 90), `end_date`, `sport` (`cycling`), `machine` (not `unknown`),
`efforts_confirmed_maximal`. Each is recorded in `parameters`.

**Refusals.** No fully covered 480-second effort in the window. `machine` is
`unknown`.

**Results.** `threshold_power` (W), `best_8_minute_power` (W), and the effort's
workout, recording, revision, start, and end. There is no error estimate.

**Writes.** `threshold_power`, `basis: model`,
`method: fraction_of_best_8_minute_power`. The basis is `model` for the same reason
as the 20-minute rule: a fixed fraction is a model of the threshold, not a
measurement of it.

**A person must confirm** that the 8-minute effort was a maximal, evenly paced solo
effort. A best 8 minutes from an ordinary ride is usually not, and the rule then
underestimates.

**`method` text:** "a stated fraction, default 0.90, of the best 480-second mean
power".

**Worked example.** Best 480-second power 292 W. `threshold_power = 262.8000 W`.
`best_8_minute_power = 292.0000 W`.

## 6. The 3-minute all-out tests

### 6.1 Shared rules

The athlete goes all out from the first second and keeps going as hard as possible
for 180 s, with no pacing. Stored work above the threshold is used up in the first
two minutes or so. The power, or speed, in the last 30 s is then the threshold
(Burnley et al., 2006; Vanhatalo et al., 2007).

**Inputs.** One workout that a person names as the test, and the test start time
inside it. The person may name a lap instead; its start is then the test start. The
method reads the recording that holds the readings (power, or distance for running)
over `[start, start + 180 s)`.

**What the test workout must show.**

- Readings cover the whole 180 s under the gap rule of D306. A gap in the last 30 s
  refuses. Any other gap refuses too, because the work in the first 150 s would be
  wrong.
- The workout's `sport` and `machine` match the operation.
- The recording interval is 1 s or shorter.

**Labels, not refusals.**

- `highest_reading_time_s`: seconds from the start to the highest reading. Over 30 s
  suggests the athlete did not start all out.
- `mean_first_30_s`: mean power or speed over the first 30 s.
- `end_test_ratio`: `mean_first_30_s` divided by the threshold. A value near 1 means
  the athlete paced the effort, and the test is not valid.

**Refusal.** The mean over the first 150 s is not higher than the threshold. Then no
work above it was done, so the test was not all out.

**A person must confirm before saving:**

1. The effort was all out from the start, with no pacing, for the full 180 s.
2. Only a warm-up came before it. Prior hard work lowers the work above the
   threshold (Vanhatalo et al., 2007).
3. For cycling, the resistance mode (6.2).

**Evidence** lists the test workout and its revision, the recording and revision, the
lap if one was named, and the athlete profile revision read for the time zone.

### 6.2 `three_minute_all_out_cycling_test`

**Arithmetic.** With power readings `P_j` (W), each covering `Δt_j` seconds, and
times counted from the test start:

```text
CP = (Σ P_j · Δt_j over [150, 180)) / 30                 (W)
W′ = (Σ P_j · Δt_j over [0, 150)) − CP · 150              (J)
```

`CP` is the end-test power, the mean power of the last 30 s. `W′` is the work done
above end-test power (Vanhatalo et al., 2007). The source defines it as the
power-time integral above end-test power. This method takes that integral over the
first 150 s, signed, which equals the work in the first 150 s minus `CP · 150`. The
same 150-second form is used for running (de Aguiar et al., 2018), and the mean
power over the first 150 s is a reported measure of the cycling test (Johnson et
al., 2011).

**Parameters.** `sport: cycling`; `machine` any except `unknown`;
`resistance_mode`, one of `fixed_resistance`, `constant_cadence`, or
`free` (the rider changes gear or the trainer sets no mode). `resistance_mode` is
required. A person states it; it is recorded in `parameters`.

**Evidence for the test.**

- End-test power matched critical power from separate efforts in the original
  laboratory test (Vanhatalo et al., 2007). The result held when the pacing profile
  and cadence were changed (Vanhatalo et al., 2008).
- With constant cadence, end-test power was a valid estimate of critical power. With
  fixed resistance, it was reliable but not valid. The authors advised against using
  the test for `W′` (Wright et al., 2017).
- In elite cyclists it gave a higher value than separate efforts and was judged not
  suitable for them (Bartram et al., 2017).
- It can overestimate `CP` (Leo et al., 2022).

**Results.** `threshold_power` (W), `work_capacity_above_threshold` (kJ),
`mean_power_first_150_s` (W), `mean_power_180_s` (W), the labels in 6.1, and the
test's workout, recording, revision, start, and end.

**Writes.** `threshold_power`, `basis: test`,
`method: three_minute_all_out_cycling_test`. `work_capacity_above_threshold` is
saved only when the person asks for it, because Wright et al. (2017) advise against
it. Its `note` then says "work above end-test power; not advised as an estimate of
W′".

**`method` text:** "mean power of the last 30 seconds of a 180-second all-out effort;
work above that power in the first 150 seconds".

**Worked example.** Cycling, `machine: stationary_bike`,
`resistance_mode: constant_cadence`, 1-second readings. Each 10-second block below
holds 10 equal readings.

| Block (s) | 0 | 10 | 20 | 30 | 40 | 50 | 60 | 70 | 80 | 90 | 100 | 110 | 120 | 130 | 140 | 150 | 160 | 170 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| W | 780 | 700 | 610 | 530 | 470 | 420 | 380 | 350 | 330 | 315 | 305 | 298 | 293 | 290 | 289 | 288 | 287 | 286 |

Working: work over `[0, 150)` = 63,600 J. Work over `[150, 180)` = 8,610 J.

| Result | Value |
|---|---:|
| `threshold_power` | 287.0000 W |
| `work_capacity_above_threshold` | 20.5500 kJ |
| `mean_power_first_150_s` | 424.0000 W |
| `mean_power_180_s` | 401.1667 W |
| `highest_reading_time_s` | 0 |
| `mean_first_30_s` | 696.6667 W |
| `end_test_ratio` | 2.4274 |

`highest_reading_time_s` is the start of the first second that holds the highest
reading.

### 6.3 `three_minute_all_out_rowing_test`

**Arithmetic.** The same as 6.2.

**Parameters.** `sport: rowing`, `machine: rowing_machine`. No `resistance_mode`.

**Evidence.** In 18 trained rowers, end-test power (about 269 W) did not differ from
critical power from separate efforts (about 272 W by work against time and about
276 W by power against inverse time). Reproducibility was moderate. Work above
end-test power did not correlate with `W′` and was higher than it (Cheng et al.,
2012).

**Writes.** `threshold_power`, `basis: test`,
`method: three_minute_all_out_rowing_test`. The work above end-test power stays in
the calculation result only, because it did not track `W′` in the one study.

**`method` text:** "mean power of the last 30 seconds of a 180-second all-out effort
on a rowing machine".

**Worked example.** 1-second readings in 10-second blocks:

| Block (s) | 0 | 10 | 20 | 30 | 40 | 50 | 60 | 70 | 80 | 90 | 100 | 110 | 120 | 130 | 140 | 150 | 160 | 170 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| W | 620 | 560 | 500 | 450 | 410 | 380 | 355 | 335 | 320 | 310 | 300 | 295 | 290 | 288 | 286 | 284 | 283 | 282 |

| Result | Value |
|---|---:|
| `threshold_power` | 283.0000 W |
| `work_above_end_test_power` | 14.5400 kJ |
| `mean_power_first_150_s` | 379.9333 W |
| `end_test_ratio` | 1.9788 |

### 6.4 `three_minute_all_out_running_test`

**Arithmetic.** With a distance recording, and `d(s)` the distance covered from the
test start to `s` seconds after it:

```text
CS = (d(180) − d(150)) / 30                (m/s)
D′ = d(150) − CS · 150                     (m)
```

This is the published form: D′ = 150 × (mean speed of the first 150 s − CS) (de
Aguiar et al., 2018; Pettitt et al., 2012). `d(s)` is read from the distance
recording. Where no reading falls exactly at `s`, it is interpolated linearly between
the readings on either side. Without a distance recording the test refuses. Speed
readings are not integrated in its place, because two sources of distance would give
two answers.

**Parameters.** `sport: running`, `machine: none`. A treadmill with a set speed
cannot run an all-out test, so `treadmill` refuses.

**Evidence.** The test was adapted from cycling and gave critical speed and D′ from
one run (Pettitt et al., 2012). In a second study, critical speed from the test was
reliable and agreed with critical speed from time trials. D′ was reliable but about
16 % lower than D′ from time trials (de Aguiar et al., 2018). Satellite-positioning
distance over a 30-second window carries error of a few metres, so the speed in the
last 30 s is noisier than power is. A track run with known distance is better.

**Results.** `threshold_speed` (m/s), `distance_above_threshold` (m),
`mean_speed_first_150_s` (m/s), the labels in 6.1, and the test's workout,
recording, revision, start, and end.

**Writes.** `threshold_speed`, `basis: test`,
`method: three_minute_all_out_running_test`. `distance_capacity_above_threshold` is
saved only when the person asks, with the `note` "test D′ ran about 16 % low in one
study".

**`method` text:** "mean speed of the last 30 seconds of a 180-second all-out run;
distance above that speed in the first 150 seconds".

**Worked example.** Running on a track, `machine: none`. `d(150) = 822 m`,
`d(180) = 949 m`.

| Result | Value |
|---|---:|
| `threshold_speed` | 4.2333 m/s |
| `distance_above_threshold` | 187.0000 m |
| `mean_speed_first_150_s` | 5.4800 m/s |

## 7. Critical speed: three more forms

### 7.1 Shared rules

The shared inputs of main study 5.1 apply, with speed in place of power, and with
these sport rules: `sport: running`, `machine` either `none` or `treadmill`. The two
never mix (D295). The published evidence for the hyperbolic and three-parameter speed
forms is from running (Bosquet et al., 2006; Patoz et al., 2021a, 2021b). Swimming
has its own method in 8.1.

Every speed form writes `threshold_speed` (m/s) and
`distance_capacity_above_threshold` (m), both with `basis: model`. The results use
the names of main study 5.3: `threshold_speed`, `distance_above_threshold`, and
their standard errors. The saved quantity for `D′` is
`distance_capacity_above_threshold`.

**A person must confirm,** beyond main study 5.5, that the speed came from a source
fit for the purpose. Speed from satellite positioning is noisy over short efforts,
and hills change the cost of a given speed. The method does not adjust for either.

**D′ differs by model.** In one running study the three-parameter D′ was about 2.5
times the two-parameter value (Patoz et al., 2021b). A D′ saved from one model is not
interchangeable with one from another. The skill file says so, and the confirmation
names the method.

### 7.2 `critical_speed_linear_inverse_time`

**Arithmetic.** As in 4.1, with best mean speed `v_i` (m/s) in place of `P_i`. The
intercept is `CS` (m/s); the slope is `D′` (m).

**`method` text:** "two-parameter critical speed model fitted by ordinary least
squares of speed against the inverse of time to best mean speeds at 120 to 1200
seconds".

**Worked example.** The inputs of main study 7.5: 180, 420, 720, and 1200 s at 5.0,
4.5, 4.3, and 4.2 m/s.

| Result | Value |
|---|---:|
| `threshold_speed` | 4.0722 m/s |
| `distance_above_threshold` | 168.4556 m |
| `threshold_speed_standard_error` | 0.0189 m/s |
| `threshold_speed_standard_error_pct` | 0.4642 % |
| `distance_above_threshold_standard_error` | 6.0414 m |
| `distance_above_threshold_standard_error_pct` | 3.5864 % |
| `fit_acceptable` | true |

### 7.3 `critical_speed_hyperbolic`

**Fit.** As in 4.2, with speed in place of power: `θ = (CS, D′)`, `y_i = t_i`,
`f_i = D′ / (v_i − CS)`, start from the linear distance-time fit (main study 5.3),
bounds `0 < CS < min v_i` and `D′ > 0`. The time-on-speed form is the one Patoz et
al. (2021b) call `t(s)`.

**`method` text:** "two-parameter critical speed model t = D′ / (v − CS) fitted by
nonlinear least squares on time to best mean speeds at 120 to 1200 seconds".

**Worked example.** The inputs of 7.2. Start: `CS = 4.05372671`,
`D′ = 177.65217391`.

| Result | Value |
|---|---:|
| `threshold_speed` | 4.0466 m/s |
| `distance_above_threshold` | 184.0011 m |
| `threshold_speed_standard_error` | 0.0062 m/s |
| `threshold_speed_standard_error_pct` | 0.1535 % |
| `distance_above_threshold_standard_error` | 6.4993 m |
| `distance_above_threshold_standard_error_pct` | 3.5322 % |
| `fit_acceptable` | true |
| `iterations` | 5 |
| `sum_of_squares` | 407.4455 s² |

### 7.4 `critical_speed_three_parameter`

**Fit.** As in 4.3, with speed in place of power: `θ = (CS, D′, k)`, `y_i = v_i`,
`f_i = CS + D′ / (t_i + k)`, the same start rule, durations, and refusals. The
model's maximal speed is `vmax = CS + D′ / k`.

**Evidence.** Three-parameter critical speed models predicted 800 m running speed
better than two-parameter models (r 0.93 to 0.94 against 0.83 to 0.91). Their `vmax`
was lower than measured maximal speed and poorly related to it (r 0.44 to 0.49)
(Bosquet et al., 2006). In treadmill runs to exhaustion, the three-parameter model
had the lowest information criterion but the largest standard errors (Patoz et al.,
2021b).

**Results.** As in 4.3, with `threshold_speed`, `distance_above_threshold`, and
`maximal_speed_from_model` (m/s). `vmax` is not saved; no quantity holds it, and it
is not a valid maximal speed (Bosquet et al., 2006).

**`method` text:** "three-parameter critical speed model v = CS + D′ / (t + k) fitted
by nonlinear least squares on speed to best mean speeds at 20 to 1200 seconds".

**Worked example.** Running, `machine: none`.

| `t_i` (s) | 30 | 60 | 180 | 420 | 720 | 1200 |
|---|---:|---:|---:|---:|---:|---:|
| `v_i` (m/s) | 7.2 | 6.3 | 5.0 | 4.5 | 4.3 | 4.2 |

Start: `CS₀ = 4.10178029`, `D′₀ = 135.72557534`, `k₀ = 13.80760175`.

| Result | Value |
|---|---:|
| `threshold_speed` | 3.9988 m/s |
| `distance_above_threshold` | 230.3592 m |
| `maximal_speed_from_model` | 9.5287 m/s |
| `time_offset` | 41.6574 s |
| `threshold_speed_standard_error` | 0.0292 m/s |
| `threshold_speed_standard_error_pct` | 0.7314 % |
| `distance_above_threshold_standard_error` | 12.7192 m |
| `distance_above_threshold_standard_error_pct` | 5.5215 % |
| `time_offset_standard_error` | 3.7496 s |
| `time_offset_standard_error_pct` | 9.0010 % |
| `maximal_speed_from_model_standard_error` | 0.2270 m/s |
| `fit_acceptable` | true |
| `iterations` | 9 |
| `sum_of_squares` | 0.0031 (m/s)² |

## 8. Field tests for threshold speed and threshold heart rate

### 8.1 `critical_swim_speed_400_and_200_m`

**Rule.** Two maximal front-crawl swims, 400 m and 200 m, timed `T400` and `T200` in
seconds:

```text
CSS = (400 − 200) / (T400 − T200)          (m/s)
D′  = 400 − CSS · T400                      (m)
```

This is the two-point form of the linear distance-time model.

**Inputs.** Two laps, or two workouts, that a person names. Each has `sport:
swimming`, `machine: none`, and a distance of exactly 400 m and 200 m. The time of
each is its elapsed time. The two swims may be in one session with recovery between
them, or in two sessions no more than 7 days apart.

**Refusals.** Either distance is not exact. `T400` is not more than twice `T200`
(the 400 m was swum faster per metre than the 200 m, so one swim was not maximal).
The swims are more than 7 days apart.

**Evidence.** Critical velocity from several distances related to swimming
performance (Wakayoshi et al., 1992) and was proposed as the speed at the maximal
lactate steady state (Wakayoshi et al., 1993). Critical speed from 200 m and 400 m
was close to the speed held in a 30-minute swim, which it overestimated by about 3 %
(Dekerle et al., 2002). In a later study it was above the speed at the maximal
lactate steady state (Dekerle et al., 2005). Critical speed from 200 m and 400 m was
reliable in all four strokes, with a coefficient of variation of about 2 to 3.4 %.
D′ was not reliable, with coefficients of variation of 13 to 45 % (Scott et al.,
2023). The two-point form gives no error estimate.

**Results.** `threshold_speed` (m/s), `distance_above_threshold` (m), `time_400_m`
(s), `time_200_m` (s), and each swim's workout, lap, and revision.

**Writes.** `threshold_speed`, `basis: test`,
`method: critical_swim_speed_400_and_200_m`, `sport: swimming`, `machine: none`.
`D′` stays in the calculation result only, because it was not reliable.

**A person must confirm** that both swims were maximal, front crawl, and in the same
pool length.

**`method` text:** "critical swim speed from maximal 400 m and 200 m front-crawl
times".

**Worked example.** `T400 = 330 s`, `T200 = 155 s`.

| Result | Value |
|---|---:|
| `threshold_speed` | 1.1429 m/s |
| `distance_above_threshold` | 22.8571 m |

### 8.2 `thirty_minute_running_time_trial`

**Rule.** One solo run as fast as possible for 30 minutes.

```text
threshold_speed       = (d(1800) − d(0)) / 1800                       (m/s)
threshold_heart_rate  = (Σ HR_j · Δt_j over [0, 1800)) / 1800          (bpm)
```

`d(s)` is read from the distance recording as in 6.4. The heart-rate mean is
time-weighted over the whole 30 minutes.

**Why the whole 30 minutes.** The published study used the average running speed
over the whole 30 minutes and the average heart rate over the whole test (McGehee et
al., 2005). A common coaching variant averages heart rate over only the last 20
minutes. No published validation of that variant was found, so it is left out
(section 13).

**Inputs.** One workout that a person names as the test, and its start time. A
warm-up before it is expected. `sport: running`; `machine: none` or `treadmill`,
recorded and matched as usual.

**What the test workout must show.** Distance and heart-rate readings that cover the
whole 1800 s under the gap rule of D306. A gap refuses.

**Labels.** `heart_rate_first_10_min`, `heart_rate_last_20_min` (bpm), so a person
can see how far heart rate rose. `sources_used` for heart rate and for distance.

**Evidence.** In 27 distance runners and triathletes, speed and heart rate from the
30-minute time trial did not differ on average from the values at a blood lactate of
4.0 mmol/L. The standard error of the estimate was 0.21 m/s for speed and 8.0 bpm for
heart rate (McGehee et al., 2005). The test is a running test; section 13 gives the
reason cycling is left out.

**Results.** `threshold_speed` (m/s), `threshold_heart_rate` (bpm),
`distance_30_min` (m), the labels, and the workout, recordings, revisions, start, and
end.

**Writes.** Two intensity references, both `basis: test`,
`method: thirty_minute_running_time_trial`, `sport: running`, and the workout's
`machine`: `threshold_speed` and `threshold_heart_rate`. The person may save either
or both.

**A person must confirm** that the run was solo, maximal for 30 minutes, on flat
ground or a treadmill, and not a race with drafting or a pacer.

**`method` text:** "average speed and average heart rate over a 30-minute solo
maximal run".

**Worked example.** Running, `machine: none`. `d(0) = 0 m`, `d(1800) = 7,920 m`.
Heart rate in six 5-minute blocks, each fully covered, averaging 158, 164, 166, 167,
168, and 170 bpm.

| Result | Value |
|---|---:|
| `threshold_speed` | 4.4000 m/s |
| `threshold_heart_rate` | 165.5000 bpm |
| `distance_30_min` | 7920.0000 m |
| `heart_rate_first_10_min` | 161.0000 bpm |
| `heart_rate_last_20_min` | 167.7500 bpm |

## 9. Peak power from recordings

### 9.1 `best_1_second_power` and `best_5_second_power`

**Rule.** The highest mean power over 1 s, or over 5 s, in the window, from the
best-efforts arithmetic (D306). The 5-second duration is in the best-efforts list;
the 1-second duration is passed as a method's own duration, as in main study 5.1.

**Documented practice.** Peak power as the highest 5-second mean is the standard
index of the 30-second sprint test (Bar-Or, 1987). The record power profile of elite
cyclists takes maximal power at durations from 1 s to 4 hours from training and
racing, including 1 s and 5 s (Pinot and Grappe, 2011). Power profiles from racing
data match laboratory maximal values (Quod et al., 2010). The 5-second value is also
the short end of a common coaching power profile (Allen and Coggan, 2010).

**Limits.** A 1-second best is a single reading at the usual 1-second recording
rate. One faulty reading becomes the result. The recording rate also changes the
value: faster sampling gives a higher peak (Bar-Or, 1987). The 5-second value is
less affected, so it is the one `ath` suggests first.

**Parameters.** `window_days` (default 90, allowed 1 to 365), `end_date`, `sport`
(`cycling`, or `rowing` with `machine: rowing_machine`), `machine` (not `unknown`).

**Refusals.** No fully covered effort of that duration in the window. For the 1-second
value, no recording in the window has an interval of 1 s or shorter.

**Labels.** `readings_around_best`: the readings from 5 s before to 5 s after the best
effort, so a person can see a spike. `sources_used`.

**Results.** `peak_power` (W), and the effort's workout, recording, revision, start,
and end.

**Writes.** `peak_power`, `basis: recorded`, `method: best_1_second_power` or
`best_5_second_power`. When a person names a dedicated sprint test workout instead
of a window, the basis is `test`. Main study question 3 asked whether to write
measured peak power at all. The maintainer's decision to ship every documented method
answers it: these two methods write it.

**A person must confirm** that the best effort was a real sprint and not a spike or a
power-meter fault, and that the power meter is the one used for the targets.

**`method` text:** "highest 1-second mean power from recordings" and "highest
5-second mean power from recordings".

**Worked example.** Cycling, `machine: none`. One ride has 1-second readings
`…, 900, 1180, 1250, 1210, 1120, 1010, 850, …` W around a sprint, and no higher
values elsewhere in the window.

| Operation | `peak_power` |
|---|---:|
| `best_1_second_power` | 1250.0000 W |
| `best_5_second_power` | 1154.0000 W |

The best 5 s is `1180, 1250, 1210, 1120, 1010`, mean 5,770 / 5.

## 10. Aerobic threshold

No method computes an aerobic threshold from recordings in 3.0.0. Each candidate
either needs readings that 3.0.0 does not import, needs something a recording cannot
hold, or lacks published validation.

| Candidate | Computable in 3.0.0 | Reason |
|---|---|---|
| Heart rate at which the short-term scaling exponent of beat-to-beat intervals falls to 0.75 | No | It needs beat-to-beat intervals during a ramp test (Rogers et al., 2021). 3.0.0 FIT imports write heart rate, not beat-to-beat intervals (spec 4.7). Agreement with the first ventilatory threshold was poor in elite cyclists (Mateo-March et al., 2023). It could ship later, once those intervals are recorded |
| Talk test | No | The result is whether the athlete can speak comfortably (Foster et al., 2008; Reed and Pipe, 2014). A recording does not hold it. A person may enter the result with `basis: test` and `method: talk_test` |
| Heart-rate drift against power or speed in a long steady session | No | No published validation as an aerobic threshold was found |
| 180 minus age | No | An age rule, not a measurement, and no published validation was found |
| First ventilatory threshold, first lactate threshold | No | Laboratory gas or blood measurements. A person enters the value with `basis: test` and a `method` such as `first_ventilatory_threshold` or `first_lactate_threshold` |
| Device setting | Not a calculation | Written with `basis: device` when it changes (D303) |

So `aerobic_threshold_heart_rate`, `aerobic_threshold_power`, and
`aerobic_threshold_speed` come from laboratory tests that a person enters, from
device settings, or from a person who sets them (`basis: set`). Their `sport` and
`machine` rules are those of the matching threshold quantities.

## 11. What the evidence must cite

Main study 5.5 applies to every method. In addition:

- Methods that read a named test (6, 8.1, 8.2) list the test workout and revision,
  any named lap, and each recording and revision read.
- Nonlinear fits (4.2, 4.3, 7.3, 7.4) record the starting values in `parameters`, as
  `start_threshold`, `start_capacity`, and for three-parameter fits `start_time_offset`.
  This lets a reader repeat the fit.
- `best_1_second_power` and `best_5_second_power` list every recording and revision
  read in the window, as best efforts do.

## 12. Every method in both studies

| Operation | Study | Writes | Basis | Sport and machine |
|---|---|---|---|---|
| `critical_power_linear_work_time` | main | `threshold_power`, `work_capacity_above_threshold` | `model` | cycling, any machine except `unknown` |
| `critical_power_linear_inverse_time` | this, 4.1 | `threshold_power`, `work_capacity_above_threshold` | `model` | cycling (not `unknown`); rowing on `rowing_machine` |
| `critical_power_hyperbolic` | this, 4.2 | `threshold_power`, `work_capacity_above_threshold` | `model` | as 4.1 |
| `critical_power_three_parameter` | this, 4.3 | `threshold_power`, `work_capacity_above_threshold` | `model` | as 4.1 |
| `fraction_of_best_20_minute_power` | main | `threshold_power` | `model` | cycling |
| `fraction_of_best_8_minute_power` | this, 5 | `threshold_power` | `model` | cycling |
| `three_minute_all_out_cycling_test` | this, 6.2 | `threshold_power`; `work_capacity_above_threshold` only when asked | `test` | cycling, any machine except `unknown` |
| `three_minute_all_out_rowing_test` | this, 6.3 | `threshold_power` | `test` | rowing on `rowing_machine` |
| `critical_speed_linear_distance_time` | main | `threshold_speed`; now also `distance_capacity_above_threshold` (2.4) | `model` | running, and any sport where speed is the target |
| `critical_speed_linear_inverse_time` | this, 7.2 | `threshold_speed`, `distance_capacity_above_threshold` | `model` | running, `none` or `treadmill` |
| `critical_speed_hyperbolic` | this, 7.3 | `threshold_speed`, `distance_capacity_above_threshold` | `model` | as 7.2 |
| `critical_speed_three_parameter` | this, 7.4 | `threshold_speed`, `distance_capacity_above_threshold` | `model` | as 7.2 |
| `three_minute_all_out_running_test` | this, 6.4 | `threshold_speed`; `distance_capacity_above_threshold` only when asked | `test` | running, `none` |
| `critical_swim_speed_400_and_200_m` | this, 8.1 | `threshold_speed` | `test` | swimming, `none` |
| `thirty_minute_running_time_trial` | this, 8.2 | `threshold_speed`, `threshold_heart_rate` | `test` | running, `none` or `treadmill` |
| `best_1_second_power` | this, 9.1 | `peak_power` | `recorded` (`test` for a named sprint test) | cycling; rowing on `rowing_machine` |
| `best_5_second_power` | this, 9.1 | `peak_power` | `recorded` (`test` for a named sprint test) | as above |

Seventeen operations in all: three from the main study and fourteen here. The
maximum heart-rate study adds its own operations for `maximum_heart_rate`. No
operation writes `time_to_exhaustion` (main study section 6) or an aerobic
threshold quantity (section 10).

The new critical-power operations accept rowing on a rowing machine (section 4). The
main study's `critical_power_linear_work_time` accepts cycling only. The same
evidence (Cheng et al., 2012) supports rowing for it. Whether to widen it is left to
the maintainer; this supplement does not change it.

## 13. Looked at and left out

| Method | Reason |
|---|---|
| Threshold heart rate as the average of the last 20 minutes of a 30-minute solo time trial | It appears in coaching books (Friel, 2009). No published validation was found. The validated running test uses the whole 30 minutes (8.2) |
| 30-minute cycling time trial for threshold heart rate or power | In ten cyclists, heart rate at three lactate thresholds correlated with heart rate in a 60-minute time trial but not in a 30-minute one (Dumke et al., 2006) |
| 3-minute all-out swimming test | Published for swimming, but it needs speed every few metres. Pool recordings in 3.0.0 hold laps, not continuous speed |
| Heart-rate deflection point in an incremental test | Its validity as a lactate threshold has been widely questioned, and the deflection is often absent. In the running comparison it was the weakest of the field methods (McGehee et al., 2005) |
| Race-time tables that give a training speed from a race result | They predict race performance and set training paces. They are not threshold measurements, and the tables are named for their authors |
| Exponential, power-law, and sprint-to-hours models | Reasons in main study sections 3.4 to 3.6 still hold |
| Writing the three-parameter `Pmax` or `vmax` as `peak_power` | It is an extrapolation and runs well below measured values (4.3, 7.4) |
| Fraction rules for rowing, such as a fraction of a 2,000 m test | No published fraction rule with a validation against a threshold was found in this review |
| Beat-to-beat aerobic threshold | Not computable in 3.0.0 (section 10) |

## 14. Sources

Sources already listed in the main study's section 8 are cited here by name and not
repeated: Allen and Coggan (2010), Bull et al. (2000), Gaesser et al. (1995), Hill
(1993), Hill and Smith (1994), Leo et al. (2022), Morton (1996), Pinot and Grappe
(2011), Quod et al. (2010), and Vanhatalo et al. (2007).

- Bar-Or O (1987). The Wingate anaerobic test: an update on methodology,
  reliability and validity. *Sports Med* 4(6):381–394.
  [doi:10.2165/00007256-198704060-00001](https://doi.org/10.2165/00007256-198704060-00001)
- Bartram JC, Thewlis D, Martin DT, Norton KI (2017). Predicting critical power in
  elite cyclists: questioning the validity of the 3-minute all-out test. *Int J
  Sports Physiol Perform* 12(6):783–787.
  [doi:10.1123/ijspp.2016-0376](https://doi.org/10.1123/ijspp.2016-0376)
- Bosquet L, Duchene A, Lecot F, Dupont G, Leger L (2006). Vmax estimate from
  three-parameter critical velocity models: validity and impact on 800 m running
  performance prediction. *Eur J Appl Physiol* 97(1):34–42.
  [doi:10.1007/s00421-006-0143-7](https://doi.org/10.1007/s00421-006-0143-7)
- Burnley M, Doust JH, Vanhatalo A (2006). A 3-min all-out test to determine peak
  oxygen uptake and the maximal steady state. *Med Sci Sports Exerc*
  38(11):1995–2003.
  [doi:10.1249/01.mss.0000232024.06114.a6](https://doi.org/10.1249/01.mss.0000232024.06114.a6)
- Cheng CF, Yang YS, Lin HM, Lee CL, Wang CY (2012). Determination of critical power
  in trained rowers using a three-minute all-out rowing test. *Eur J Appl Physiol*
  112(4):1251–1260.
  [doi:10.1007/s00421-011-2081-2](https://doi.org/10.1007/s00421-011-2081-2). A
  correction to its Table 1 was published later.
- de Aguiar RA, Salvador AF, Penteado R, Faraco HC, Pettitt RW, Caputo F (2018).
  Reliability and validity of the 3-min all-out running test. *Rev Bras Ciênc
  Esporte* 40(3).
  [doi:10.1016/j.rbce.2018.02.003](https://doi.org/10.1016/j.rbce.2018.02.003)
- Dekerle J, Sidney M, Hespel JM, Pelayo P (2002). Validity and reliability of
  critical speed, critical stroke rate, and anaerobic capacity in relation to front
  crawl swimming performances. *Int J Sports Med* 23(2):93–98.
  [doi:10.1055/s-2002-20125](https://doi.org/10.1055/s-2002-20125)
- Dekerle J, Pelayo P, Clipet B, Depretz S, Lefevre T, Sidney M (2005). Critical
  swimming speed does not represent the speed at maximal lactate steady state. *Int
  J Sports Med* 26(7):524–530.
  [doi:10.1055/s-2004-821227](https://doi.org/10.1055/s-2004-821227)
- Dumke CL, Brock DW, Helms BH, Haff GG (2006). Heart rate at lactate threshold and
  cycling time trials. *J Strength Cond Res* 20(3):601–607.
  [doi:10.1519/R-17525.1](https://doi.org/10.1519/R-17525.1)
- Foster C, Porcari JP, Anderson J, et al. (2008). The talk test as a marker of
  exercise training intensity. *J Cardiopulm Rehabil Prev* 28(1):24–30.
  [doi:10.1097/01.HCR.0000311504.41775.78](https://doi.org/10.1097/01.HCR.0000311504.41775.78)
- Friel J (2009). *The Cyclist's Training Bible*, 4th ed. VeloPress.
- Gavin TP, Van Meter JB, Brophy PM, Dubis GS, Potts KN, Hickner RC (2012).
  Comparison of a field-based test to estimate functional threshold power and power
  output at lactate threshold. *J Strength Cond Res* 26(2):416–421.
  [doi:10.1519/JSC.0b013e318220b4eb](https://doi.org/10.1519/JSC.0b013e318220b4eb)
- Johnson TM, Sexton PJ, Placek AM, Murray SR, Pettitt RW (2011). Reliability
  analysis of the 3-min all-out exercise test for cycle ergometry. *Med Sci Sports
  Exerc* 43(12):2375–2380.
  [doi:10.1249/MSS.0b013e318224cb0f](https://doi.org/10.1249/MSS.0b013e318224cb0f)
- Mateo-March M, Moya-Ramón M, Javaloyes A, Sánchez-Muñoz C, Clemente-Suárez VJ
  (2023). Validity of detrended fluctuation analysis of heart rate variability to
  determine intensity thresholds in elite cyclists. *Eur J Sport Sci* 23(4):580–587.
  [doi:10.1080/17461391.2022.2047228](https://doi.org/10.1080/17461391.2022.2047228)
- McGehee JC, Tanner CJ, Houmard JA (2005). A comparison of methods for estimating
  the lactate threshold. *J Strength Cond Res* 19(3):553–558.
  [doi:10.1519/15444.1](https://doi.org/10.1519/15444.1)
- Patoz A, Spicher R, Pedrani N, Malatesta D, Borrani F (2021a). Critical speed
  estimated by statistically appropriate fitting procedures. *Eur J Appl Physiol*
  121(7):2027–2038.
  [doi:10.1007/s00421-021-04675-8](https://doi.org/10.1007/s00421-021-04675-8)
- Patoz A, Pedrani N, Spicher R, Berchtold A, Borrani F, Malatesta D (2021b). Effect
  of mathematical modeling and fitting procedures on the assessment of critical
  speed and its relationship with aerobic fitness parameters. *Front Physiol*
  12:613066.
  [doi:10.3389/fphys.2021.613066](https://doi.org/10.3389/fphys.2021.613066)
- Pettitt RW, Jamnick N, Clark IE (2012). 3-min all-out exercise test for running.
  *Int J Sports Med* 33(6):426–431.
  [doi:10.1055/s-0031-1299749](https://doi.org/10.1055/s-0031-1299749)
- Reed JL, Pipe AL (2014). The talk test: a useful tool for prescribing and
  monitoring exercise intensity. *Curr Opin Cardiol* 29(5):475–480.
  [doi:10.1097/HCO.0000000000000097](https://doi.org/10.1097/HCO.0000000000000097)
- Rogers B, Giles D, Draper N, Hoos O, Gronwald T (2021). A new detection method
  defining the aerobic threshold for endurance exercise and training prescription
  based on fractal correlation properties of heart rate variability. *Front Physiol*
  11:596567.
  [doi:10.3389/fphys.2020.596567](https://doi.org/10.3389/fphys.2020.596567)
- Scott BE, Burden R, Dekerle J (2023). Stroke-specific swimming critical speed
  testing: balancing feasibility and scientific rigour. *J Hum Kinet* 90:239–251.
  [doi:10.5114/jhk/170882](https://doi.org/10.5114/jhk/170882)
- Vanhatalo A, Doust JH, Burnley M (2008). Robustness of a 3 min all-out cycling
  test to manipulations of power profile and cadence in humans. *Exp Physiol*
  93(3):383–390.
  [doi:10.1113/expphysiol.2007.039883](https://doi.org/10.1113/expphysiol.2007.039883)
- Vinetti G, Taboni A, Bruseghini P, et al. (2019). Experimental validation of the
  3-parameter critical power model in cycling. *Eur J Appl Physiol* 119(4):941–949.
  [doi:10.1007/s00421-019-04083-z](https://doi.org/10.1007/s00421-019-04083-z)
- Vinetti G, Pollastri L, Lanfranconi F, Bruseghini P, Taboni A, Ferretti G (2023).
  Modeling the power-duration relationship in professional cyclists during the Giro
  d'Italia. *J Strength Cond Res* 37(4):866–871.
  [doi:10.1519/JSC.0000000000004350](https://doi.org/10.1519/JSC.0000000000004350)
- Wakayoshi K, Ikuta K, Yoshida T, et al. (1992). Determination and validity of
  critical velocity as an index of swimming performance in the competitive swimmer.
  *Eur J Appl Physiol* 64(2):153–157.
  [doi:10.1007/BF00717953](https://doi.org/10.1007/BF00717953)
- Wakayoshi K, Yoshida T, Udo M, et al. (1993). Does critical swimming velocity
  represent exercise intensity at maximal lactate steady state? *Eur J Appl Physiol*
  66(1):90–95. [doi:10.1007/BF00863406](https://doi.org/10.1007/BF00863406)
- Wright J, Bruce-Low S, Jobson SA (2017). The reliability and validity of the
  3-min all-out cycling critical power test. *Int J Sports Med* 38(6):462–467.
  [doi:10.1055/s-0043-102944](https://doi.org/10.1055/s-0043-102944)

Every DOI above was resolved on 2026-11-28, and the title it returned matches the
citation. Friel (2009) has no DOI. Most findings were taken from abstracts and
should be checked against the full text when the decision is written. Two details
need that check in particular: whether Vanhatalo et al. (2007) take the work above
end-test power over the first 150 s, and whether the 8-minute field protocol takes
the higher or the mean of its two efforts.
