// Action: mem_1CiTQercLpu5Vex4Qt4WcC
// Bun 実行（外部パッケージ追加なし）。@informalsystems/quint@0.33.1 でシナリオテストと比較モード期待表を検証する。
import { spawnSync } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

function positiveInteger(name: string, fallback: number): number {
  const value = process.env[name];
  if (value === undefined) return fallback;
  if (!/^[1-9][0-9]*$/.test(value) || !Number.isSafeInteger(Number(value))) {
    throw new Error(`${name} は正の安全な整数で指定してください: ${value}`);
  }
  return Number(value);
}

const samples = positiveInteger("SAMPLES", 1500);
const steps = positiveInteger("STEPS", 20);
const seed = process.env.SEED ?? "20261228";
if (!/^(0x[0-9a-f]+|[0-9]+)$/i.test(seed)) {
  throw new Error("SEED は整数で指定してください");
}
const logs = mkdtempSync(join(tmpdir(), "dark-night-quint-"));

type Model = {
  file: string;
  scenarios: number;
  invariants: readonly string[];
  failures: Record<string, readonly string[]>;
};

const models: Model[] = [
  {
    file: "minilab_vm.qnt",
    scenarios: 7,
    invariants: [
      "relativeEncoderNoAbsoluteJump",
      "keyboardNeverFiresPad",
      "memoryRecallKeepsSync",
      "quiesceClearsHardware",
      "allInvariants",
    ],
    failures: {
      naive: [
        "relativeEncoderNoAbsoluteJump",
        "keyboardNeverFiresPad",
        "memoryRecallKeepsSync",
        "quiesceClearsHardware",
        "allInvariants",
      ],
      ignoreRelativeMode: ["relativeEncoderNoAbsoluteJump", "allInvariants"],
      mergePadAndKeyChannels: ["keyboardNeverFiresPad", "allInvariants"],
      skipMemoryRecallResync: ["memoryRecallKeepsSync", "allInvariants"],
      skipQuiesceFlush: ["quiesceClearsHardware", "allInvariants"],
      minilabCurrent: [],
    },
  },
];

function quint(label: string, args: string[]) {
  const result = spawnSync("bunx", ["@informalsystems/quint@0.33.1", ...args], {
    encoding: "utf8",
    timeout: 300_000,
    maxBuffer: 16 * 1024 * 1024,
  });
  const output = `${result.stdout ?? ""}\n${result.stderr ?? ""}`;
  writeFileSync(
    join(logs, `${label}.log`),
    [
      `bunx @informalsystems/quint@0.33.1 ${args.join(" ")}`,
      `exit=${result.status} signal=${result.signal} error=${result.error?.message ?? "none"}`,
      output,
    ].join("\n"),
  );
  return { output, status: result.status, error: result.error, signal: result.signal };
}

console.log(`Quint 0.33.1 / samples=${samples} steps=${steps} seed=${seed}\nLogs: ${logs}`);
const version = quint("version", ["--version"]);
if (version.status !== 0 || version.error || !/^0\.33\.1$/m.test(version.output)) {
  console.error(version.output);
  throw new Error("Quint 0.33.1 を起動できません");
}

let failed = 0;
let moduleCount = 0;
let invariantCount = 0;
let scenarioCount = 0;

for (const { file, scenarios, invariants, failures } of models) {
  const model = fileURLToPath(new URL(`./${file}`, import.meta.url));
  console.log(`\n${file}`);
  for (const main of Object.keys(failures)) {
    moduleCount++;
    const r = quint(`${main}-tests`, ["test", model, `--main=${main}`, `--seed=${seed}`]);
    const count = r.output.match(/\b([1-9][0-9]*) passing\b/);
    const ok =
      r.status === 0 &&
      !r.error &&
      !r.signal &&
      Number(count?.[1]) === scenarios &&
      !/\b(?:failed|failing)\b|Error \[QNT/.test(r.output);
    scenarioCount += Number(count?.[1] ?? 0);
    console.log(`${ok ? "OK" : "NG"} ${main} scenarios: ${count?.[1] ?? "0"}/${scenarios} passing`);
    if (!ok) {
      failed++;
      console.error(r.output);
    }
  }
  console.log("\nmodule                   invariant                          expected actual");
  for (const [main, broken] of Object.entries(failures)) {
    for (const invariant of invariants) {
      invariantCount++;
      const expected = broken.includes(invariant) ? "ng" : "ok";
      const r = quint(`${main}-${invariant}`, [
        "run",
        model,
        `--main=${main}`,
        `--invariant=${invariant}`,
        `--max-samples=${samples}`,
        `--max-steps=${steps}`,
        `--seed=${seed}`,
      ]);
      const clean = !r.error && !r.signal && !/Error \[QNT/.test(r.output);
      const success = r.output.includes("No violation found");
      const violation = r.output.includes("Invariant violated");
      const actual =
        clean && r.status === 0 && success && !violation
          ? "ok"
          : clean && r.status === 1 && violation && !success
            ? "ng"
            : "error";
      const ok = actual === expected;
      console.log(
        `${ok ? "OK" : "NG"} ${main.padEnd(24)} ${invariant.padEnd(34)} ${expected.padEnd(8)} ${actual}`,
      );
      if (!ok) {
        failed++;
        console.error(r.output);
      }
    }
  }
}

console.log(
  `\n${failed === 0 ? "PASS" : `FAIL (${failed})`}: ${models.length} models / ${moduleCount} modules / ${scenarioCount} scenarios / ${invariantCount} invariant checks. Logs: ${logs}`,
);
process.exitCode = failed === 0 ? 0 : 1;
