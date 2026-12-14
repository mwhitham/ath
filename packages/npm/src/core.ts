/**
 * The Athletic Standard core as WebAssembly (D312). It holds the record model
 * and its checks, the threshold arithmetic, and the exact database changes a
 * save needs. The core itself has no file, database, or network access. It
 * runs where the `ath` executable cannot, such as an edge function.
 *
 * {@link loadCore} loads the module this package ships. Each request is an
 * object with `op` and that operation's inputs. The answer is
 * `{ ok: true, result }` or `{ ok: false, error }`.
 *
 * The operations are these:
 *
 * - `version`: the record format version, the SQL schema step, and the
 *   software version of the core.
 * - `model.validate`: check JSON text against a published shape. The inputs
 *   are `schema`, the shape's name, and `json_text`.
 * - `save.statements`: the SQL statements that store a record's current state.
 *   The inputs are `record_id`, `record_type`, `record_json`, and an optional
 *   `sql_schema_version`.
 * - `thresholds.<operation>`: one threshold method or maximum heart rate
 *   estimate on plain inputs, such as `thresholds.critical_power_hyperbolic`.
 */
import { readFile } from "node:fs/promises";

/**
 * One answer from the core. When `ok` is true, `result` holds the operation's
 * result. When `ok` is false, `error` says why the core refused the request.
 * The error is usually a message. The maximum heart rate estimate from age
 * can instead return an object that explains its refusal.
 */
export type CoreAnswer = { ok: true; result: unknown } | { ok: false; error: unknown };

/** A loaded core, ready to answer requests. Make one with {@link loadCore}. */
export interface Core {
  /**
   * Answer one request. The call runs at once, without a promise, and reads
   * only the request.
   *
   * ```ts
   * const core = await loadCore();
   * const answer = core.call({ op: "version" });
   * if (answer.ok) console.log(answer.result);
   * ```
   *
   * The `version` result holds `athleticstandard_version`,
   * `sql_schema_version`, and `software_version`. The `model.validate` result
   * holds `valid`, the `issues` found, and `output_text`. `output_text` is the
   * text the shape would store, or `null` when the JSON is not valid. The
   * `save.statements` result is a list of statements, each with `sql` and the
   * `values` for its `?` placeholders.
   *
   * @param request `op` names the operation. The other fields are its inputs.
   * @returns The core's answer. A refused request returns `ok: false`.
   */
  call(request: { op: string; [input: string]: unknown }): CoreAnswer;
}

interface CoreExports {
  memory: { buffer: ArrayBuffer };
  ath_alloc(length: number): number;
  ath_call(pointer: number, length: number): bigint;
  ath_free(pointer: number, length: number): void;
}

/**
 * The address of the WebAssembly module this package ships. In Node.js it is
 * a `file:` URL. The package also exports the file as
 * `athleticstandard/core/wasm`.
 */
export const CORE_MODULE_URL = new URL("../core/athleticstandard_core.wasm", import.meta.url);

/**
 * Load the core and return it ready to answer requests.
 *
 * Without `module`, it reads the shipped file at {@link CORE_MODULE_URL}.
 * When that file is not on disk, such as in a bundled function, pass the
 * module's bytes yourself. This entry point imports `node:fs/promises`, so
 * the runtime must provide it.
 *
 * @param module The WebAssembly module's bytes. Leave it out to use the
 * shipped file.
 */
export async function loadCore(module?: Uint8Array): Promise<Core> {
  const bytes = module ?? new Uint8Array(await readFile(CORE_MODULE_URL));
  // Node's global WebAssembly; this package's TypeScript settings load no DOM types.
  const wasm = (globalThis as unknown as {
    WebAssembly: { instantiate(bytes: Uint8Array, imports: object): Promise<{ instance: { exports: unknown } }> };
  }).WebAssembly;
  const { instance } = await wasm.instantiate(bytes, {});
  const exports = instance.exports as CoreExports;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  return {
    call(request) {
      const input = encoder.encode(JSON.stringify(request));
      const pointer = exports.ath_alloc(input.length);
      new Uint8Array(exports.memory.buffer, pointer, input.length).set(input);
      const packed = exports.ath_call(pointer, input.length);
      const address = Number(packed >> 32n);
      const length = Number(packed & 0xffffffffn);
      const text = decoder.decode(new Uint8Array(exports.memory.buffer, address, length));
      exports.ath_free(address, length);
      return JSON.parse(text) as CoreAnswer;
    },
  };
}
