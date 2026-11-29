// Answer Athletic Standard core requests with the WebAssembly build (D312).
// Usage: node tools/wasm/answer.mjs <module.wasm> < requests.json > answers.json
// The requests are a JSON array of request texts; the answers, a JSON array
// of answer texts in the same order.
import { readFileSync } from "node:fs";

const [modulePath] = process.argv.slice(2);
const { instance } = await WebAssembly.instantiate(readFileSync(modulePath), {});
const { memory, ath_alloc, ath_call, ath_free } = instance.exports;
const encoder = new TextEncoder();
const decoder = new TextDecoder();

function call(text) {
  const bytes = encoder.encode(text);
  const pointer = ath_alloc(bytes.length);
  new Uint8Array(memory.buffer, pointer, bytes.length).set(bytes);
  const packed = ath_call(pointer, bytes.length);
  const address = Number(packed >> 32n);
  const length = Number(packed & 0xffffffffn);
  const answer = decoder.decode(new Uint8Array(memory.buffer, address, length));
  ath_free(address, length);
  return answer;
}

const requests = JSON.parse(readFileSync(0, "utf8"));
process.stdout.write(JSON.stringify(requests.map(call)));
