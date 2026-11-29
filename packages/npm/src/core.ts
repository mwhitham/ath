/**
 * The Athletic Standard core as WebAssembly (D312): the record model and its
 * checks, the threshold arithmetic, and the exact database changes a save
 * needs, with no file, database, or network access. It runs where the `ath`
 * executable cannot, such as an edge function.
 *
 * `loadCore()` reads the module this package ships. Each request is an object
 * with `op` and its inputs; the answer is `{ ok: true, result }` or
 * `{ ok: false, error }`. The operations are those of
 * `athleticstandard_core::engine`: `version`, `model.validate`,
 * `save.statements`, and `thresholds.<operation>`.
 */
import { readFile } from "node:fs/promises";

/** One answer from the core. */
export type CoreAnswer = { ok: true; result: unknown } | { ok: false; error: unknown };

/** A loaded core. */
export interface Core {
  call(request: { op: string; [input: string]: unknown }): CoreAnswer;
}

interface CoreExports {
  memory: { buffer: ArrayBuffer };
  ath_alloc(length: number): number;
  ath_call(pointer: number, length: number): bigint;
  ath_free(pointer: number, length: number): void;
}

/** The module this package ships. */
export const CORE_MODULE_URL = new URL("../core/athleticstandard_core.wasm", import.meta.url);

/** Load the core from the shipped module, or from module bytes you supply. */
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
