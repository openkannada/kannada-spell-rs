// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Loads the WebAssembly package and the speller in Node and checks the JS API.
//   node scripts/wasm-smoke.mjs
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import { initSync, Speller } from "../dist/wasm/kannada_spell_wasm.js";

initSync({ module: readFileSync(new URL("../dist/wasm/kannada_spell_wasm_bg.wasm", import.meta.url)) });
const started = performance.now();
const file = process.argv[2] ?? "../dist/kn_IN.kspell";
const speller = Speller.load(readFileSync(new URL(file, import.meta.url)));
const loadMs = performance.now() - started;

assert.equal(speller.check("ಮರಗಳಲ್ಲಿ"), true);
assert.equal(speller.check("ಮರ‌ಗಳಲ್ಲಿ"), true, "a joiner does not make a word wrong");
assert.equal(speller.check("ಮರಗಳಲ್ಲೀ"), false);
for (const word of ["ತಹಶೀಲ್ದಾರ್", "ತಹಸೀಲ್ದಾರ್", "ಗ್ರಾಮಪಂಚಾಯಿತಿಯಲ್ಲಿ", "ಶಿಕ್ಷಣಾಧಿಕಾರಿಗಳು"]) {
  assert.equal(speller.check(word), true, `government writing word ${word}`);
}
for (const word of ["ಹೊರಟು", "ಮಾಡುವಂತಿಲ್ಲ", "ಬಿಟ್ಟುಕೊಟ್ಟಿದೆ", "ಅಣ್ಣಂದಿರ", "ನಾನಿಲ್ಲ", "ಹಾಕಿಕೊಳ್ಳಲಾಯಿತು"]) {
  assert.equal(speller.check(word), true, `everyday word ${word}`);
}
for (const word of ["ಮಾನ್ಯರೇ", "ಶಾಸನವೊಂದರಿಂದ", "ವ್ಯತ್ಯಾಸವೇನೂ", "ಸಂಬಂಧವಿರುವುದನ್ನು", "ಹಾಗೇ", "ಎನಿಸುವುದಿಲ್ಲ", "ಉಳಿದವಕ್ಕಿಂತ", "ಹಾನಿಯನ್ನುಂಟುಮಾಡದೆ", "ಆಧುನಿಕತಾವಾದದ", "ಶಾಖಾ", "ಬೇಕಾದದ್ದು", "ವಾಸವಾಗಿದ್ದೀರಿ", "ಕ್ಷೇಮವಾಗಿದ್ದೇವೆ", "ಕ್ಷೇಮವಾಗಿದ್ದೀರೆಂದು"]) {
  assert.equal(speller.check(word), true, `letter word ${word}`);
}
for (const word of ["ಯತ್ನಿಸಿದನಾದರೂ", "ಮಾಡಿದರೇನು", "ಮಾಡಿತೆಂದರೆ", "ಧರ್ಮವೆಂದರೇನು", "ಕತ್ತಲಾದರೇನು"]) {
  assert.equal(speller.check(word), true, `joined word ${word}`);
}
for (const word of ["ಪ್ರದೀಪನು", "ದಸರಾದಂತೆ", "ನೆಂಟಸ್ತರು"]) {
  assert.equal(speller.check(word), true, `name or person ${word}`);
}
for (const word of ["ಹೊರಡಿದ", "ಅಣ್ಣಂದಿರಿನ", "ಸಾಧ್ಯತೆಯಿು"]) {
  assert.equal(speller.check(word), false, `malformed word ${word}`);
}
assert.equal(speller.check("ಮಾನ್ಯರೆ"), false, "the greeting is ಮಾನ್ಯರೇ");
assert.ok(speller.suggest("ಮಾನ್ಯರೆ", 5).includes("ಮಾನ್ಯರೇ"));
assert.equal(speller.check("ನಗನು"), false, "a jewel, ನಗ, takes no person's endings");
assert.equal(speller.check("ಪ್ರೊಕ್ಯೂರಮೆಂಟ"), false, "font conversion damage stays out");
assert.equal(speller.suggest("ಮರಗಳಲ್ಲೀ", 5)[0], "ಮರಗಳಲ್ಲಿ");
for (const miss of ["ತಹಶಿಲ್ದಾರ್", "ತಹಸಿಲ್ದಾರ್"]) {
  assert.deepEqual(speller.suggest(miss, 5).slice(0, 2), ["ತಹಶೀಲ್ದಾರ್", "ತಹಸೀಲ್ದಾರ್"]);
}
assert.deepEqual(speller.suggest("ಮರಗಳಲ್ಲಿ"), []);
assert.deepEqual(speller.analyze("ಮರಗಳಲ್ಲಿ")[0], { lemma: "ಮರ", pos: "n", tags: "+pl+loc" });
assert.deepEqual(speller.analyze("ಬಂದಿದ್ದಾರೆ"), [{ lemma: "ಬರು", pos: "v", tags: "+cp|ಇರು+v+pres.3p" }]);
// Past forms spelled like a noun: ಕೊಟ್ಟು, ಸಿಕ್ಕು and ಬಂದ್ are nouns too.
for (const past of ["ಬಂದ", "ತಂದ", "ನಿಂತ", "ಕೊಂದ", "ಕಂಡ", "ಸಿಕ್ಕ", "ಕೊಟ್ಟ", "ಇಟ್ಟ", "ಪಟ್ಟ", "ಬಿಟ್ಟ", "ಹೊತ್ತ", "ಕಾಣದ", "ಬರಲ"]) {
  for (const are of ["ಿದ್ದಾರೆ", "ಿದ್ದರು"]) {
    const readings = speller.analyze(past + are);
    assert.ok(readings.length > 0 && readings.every((r) => r.pos === "v"), past + are);
  }
}
assert.deepEqual([...new Set(speller.analyze("ಉಳಿದ").map((r) => r.lemma))], ["ಉಳಿ"]);

const text = "😀 ಇದು ಮರಗಳಲ್ಲೀ ಇದೆ";
const marks = speller.checkText(text);
assert.equal(marks.length, 1);
assert.equal(text.slice(marks[0].start, marks[0].end), "ಮರಗಳಲ್ಲೀ");

const pairs = readFileSync(new URL("../data/eval/typos-test.tsv", import.meta.url), "utf8")
  .split("\n")
  .filter((l) => l && !l.startsWith("#"))
  .map((l) => l.split("\t"))
  .filter(([, bad]) => !speller.check(bad))
  .slice(0, 300);
let t = performance.now();
let first = 0;
for (const [good, bad] of pairs) first += speller.suggest(bad, 5)[0] === good ? 1 : 0;
const suggestMs = (performance.now() - t) / pairs.length;
const words = pairs.map(([good]) => good);
t = performance.now();
for (let r = 0; r < 20; r++) for (const w of words) speller.check(w);
const checkUs = ((performance.now() - t) * 1000) / (20 * words.length);
assert.ok(first / pairs.length > 0.8, `first suggestion right for ${first} of ${pairs.length}`);

speller.addWord("ಮರಗಳಲ್ಲೀ");
assert.equal(speller.check("ಮರಗಳಲ್ಲೀ"), true);
speller.addWords(["ಮನೆಗಳಲ್ಲೀ", "ಕಾಡಿನಲ್ಲೀ"]);
assert.deepEqual(speller.checkText("ಮನೆಗಳಲ್ಲೀ ಕಾಡಿನಲ್ಲೀ ಮರabc"), []);
assert.equal(Speller.formatVersion(), 2);
speller.free();

console.log(
  `WebAssembly API works. Load ${loadMs.toFixed(0)} ms; check ${checkUs.toFixed(1)} µs and suggest ${suggestMs.toFixed(2)} ms per word (${pairs.length} test misspellings, ${first} right first).`,
);
