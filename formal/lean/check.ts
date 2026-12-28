// Action: mem_1CiTQercLpu5Vex4Qt4WcC
// Lean 4 静的プリフライト（カーネルバイパス・elaborator 抜け道 default-deny）＋ 空公理検査ランナー。
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";

const leanFiles = ["MiniLabCore.lean"] as const;

const FORBIDDEN_PATTERNS: ReadonlyArray<{ label: string; regex: RegExp }> = [
  { label: "sorry", regex: /\bsorry\b/ },
  { label: "admit", regex: /\badmit\b/ },
  { label: "axiom", regex: /\baxiom\s+/ },
  { label: "opaque", regex: /\bopaque\s+/ },
  { label: "constant", regex: /\bconstant\s+/ },
  { label: "native_decide", regex: /\bnative_decide\b/ },
  { label: "implemented_by", regex: /\bimplemented_by\b/ },
  { label: "extern", regex: /@\[[^\]]*\bextern\b/ },
  { label: "csimp", regex: /@\[[^\]]*\bcsimp\b/ },
  { label: "run_cmd", regex: /\brun_cmd\b/ },
  { label: "by_elab", regex: /\bby_elab\b/ },
  { label: "elab", regex: /\belab\s+/ },
  { label: "elab_rules", regex: /\belab_rules\b/ },
  { label: "macro", regex: /\bmacro\s+/ },
  { label: "macro_rules", regex: /\bmacro_rules\b/ },
  { label: "initialize", regex: /\binitialize\b/ },
  { label: "builtin_initialize", regex: /\bbuiltin_initialize\b/ },
  { label: "unsafe", regex: /\bunsafe\s+/ },
];

/** Lean 4 の行コメント (`-- ...`) とネスト可能なブロックコメント (`/- ... -/`) を除去する */
function stripLeanComments(src: string): string {
  let out = "";
  let i = 0;
  let blockDepth = 0;
  let inString = false;

  while (i < src.length) {
    if (blockDepth > 0) {
      if (src[i] === "/" && src[i + 1] === "-") {
        blockDepth++;
        i += 2;
      } else if (src[i] === "-" && src[i + 1] === "/") {
        blockDepth--;
        i += 2;
      } else {
        if (src[i] === "\n") out += "\n";
        i++;
      }
      continue;
    }

    if (inString) {
      out += src[i];
      if (src[i] === "\\" && i + 1 < src.length) {
        out += src[i + 1];
        i += 2;
        continue;
      }
      if (src[i] === '"') {
        inString = false;
      }
      i++;
      continue;
    }

    if (src[i] === '"') {
      inString = true;
      out += src[i];
      i++;
      continue;
    }
    if (src[i] === "/" && src[i + 1] === "-") {
      blockDepth++;
      i += 2;
      continue;
    }
    if (src[i] === "-" && src[i + 1] === "-") {
      while (i < src.length && src[i] !== "\n") i++;
      continue;
    }

    out += src[i];
    i++;
  }
  return out;
}

let failed = 0;
let totalTheorems = 0;

for (const rel of leanFiles) {
  const fullPath = fileURLToPath(new URL(`./${rel}`, import.meta.url));
  const raw = readFileSync(fullPath, "utf8");
  const stripped = stripLeanComments(raw);

  // 1. 静的プリフライト: 禁止トークン default-deny
  for (const { label, regex } of FORBIDDEN_PATTERNS) {
    if (regex.test(stripped)) {
      console.error(`FAIL [preflight] ${rel}: forbidden construct detected: ${label}`);
      failed++;
    }
  }

  // 2. 全 theorem / lemma に #print axioms が対応しているか確認
  const declaredTheorems = [...stripped.matchAll(/\b(?:theorem|lemma)\s+([A-Za-z0-9_']+)/g)].map(
    (m) => m[1]!,
  );
  const printedAxioms = new Set(
    [...stripped.matchAll(/#print\s+axioms\s+([A-Za-z0-9_.']+)/g)].map((m) =>
      m[1]!.split(".").pop()!,
    ),
  );
  for (const thm of declaredTheorems) {
    if (!printedAxioms.has(thm)) {
      console.error(`FAIL [preflight] ${rel}: missing '#print axioms ${thm}'`);
      failed++;
    }
  }
  totalTheorems += declaredTheorems.length;

  // 3. Lean カーネル検証 (-DwarningAsError=true, formal/lean/lean-toolchain を読むよう cwd を設定)
  const run = spawnSync("lean", ["-DwarningAsError=true", fullPath], {
    cwd: dirname(fullPath),
    encoding: "utf8",
    timeout: 120_000,
  });
  const output = `${run.stdout ?? ""}\n${run.stderr ?? ""}`.trim();
  if (run.status !== 0 || run.error) {
    console.error(`FAIL [lean] ${rel}: exit=${run.status}\n${output}`);
    failed++;
    continue;
  }

  // 4. 完全空公理ホワイトリスト検査 (does not depend on any axioms のみ許容)
  const lines = output
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l.length > 0);

  if (lines.length !== declaredTheorems.length) {
    console.error(
      `FAIL [axioms] ${rel}: expected ${declaredTheorems.length} axiom reports, got ${lines.length}\n${output}`,
    );
    failed++;
  }
  for (const line of lines) {
    if (!/^'[A-Za-z0-9_.']+' does not depend on any axioms$/.test(line)) {
      console.error(`FAIL [axioms] ${rel}: non-empty axiom or unexpected output: ${line}`);
      failed++;
    } else {
      console.log(`OK ${line}`);
    }
  }
}

console.log(
  `\n${failed === 0 ? "PASS" : `FAIL (${failed})`}: ${leanFiles.length} Lean files / ${totalTheorems} zero-axiom theorems verified.`,
);
process.exitCode = failed === 0 ? 0 : 1;
