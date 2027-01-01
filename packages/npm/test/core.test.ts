import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { loadCore } from "../src/core.js";
import { ATH_PACKAGE_VERSION } from "../src/version.js";

// The module CI builds with `cargo build -p athleticstandard-wasm --target
// wasm32-unknown-unknown --release`, or the one ATH_CORE_WASM names. The
// Rust release gate (tests/wasm_gate.rs) compares every answer with the
// native program; this test checks the package's loader.
const built = fileURLToPath(
  new URL("../../../target/wasm32-unknown-unknown/release/athleticstandard_wasm.wasm", import.meta.url),
);
const modulePath = process.env.ATH_CORE_WASM ?? built;

describe.skipIf(!existsSync(modulePath))("the WebAssembly core", () => {
  it("answers through the package loader", async () => {
    const core = await loadCore(new Uint8Array(readFileSync(modulePath)));
    expect(core.call({ op: "version" })).toEqual({
      ok: true,
      // The record format version, and the software version of this build (D366).
      result: { athleticstandard_version: "3.3.0", sql_schema_version: 11, software_version: ATH_PACKAGE_VERSION },
    });
    const fit = core.call({
      op: "thresholds.critical_power_linear_work_time",
      efforts: [
        { duration_s: 180, mean: 360 },
        { duration_s: 420, mean: 298 },
        { duration_s: 720, mean: 278 },
        { duration_s: 1200, mean: 266 },
      ],
    });
    expect(fit.ok).toBe(true);
    expect((fit as { result: { threshold_power: number } }).result.threshold_power).toBe(249.3354);
    const verdict = core.call({ op: "model.validate", schema: "Sport", json_text: '"indoor_cycling"' });
    expect((verdict as { result: { valid: boolean } }).result.valid).toBe(false);
    expect(core.call({ op: "nothing" })).toEqual({ ok: false, error: "unknown operation nothing" });
  });
});
