# AGENTS.md — DarkNight (`dark-night`)

`dark-night`（アプリ名: **DarkNight**）は、`floor-burst` 上で「5人目のバンドメンバー」として光・影・空間・カメラ・シェーダを即興演奏する空間演奏アプリです。

## 参照すべき記憶（Creo Memories）

作業を始める前に `creo-memories`（Atlas: `chronista-club`）の以下の正本メモリを確認すること：

- `[[dark-night-origin-and-dedication]]` (`mem_1Chc3HsctsjmX6XCEP4om1`) — `DarkNight` / `dark-night` の命名由来、空間美学の原風景、Sir Michael Caine への献辞
- `[[floor-burst-ladyland-timeus-resonance-architecture]]` (`mem_1Chc2LeUbgKnpuJuTPTF3C`) — `ladyland` × `floor-burst` × `dark-night` の分離境界と「実時間 `TimeUs` ＋ バンド共鳴（`.energy` / `.pulse` / `.cue`）」の時間軸設計

## 開発の原則（Chronista Style）

- **Issue-first & Memory SSOT**: Issue / 決定 / 仕様の背景は `creo-memories`（Atlas: `chronista-club`）を正本とする。
- **ブランチ運用**:
  - 開発 trunk は `nightly`、`main` はリリース済みの状態のみ。
  - ブランチ名は `<stage>/<slug>`（`spike/` → `wip/` → `review/`）。`git next` で進める。
- **Living Documentation (SDG)**:
  - `docs/spec/`（What & Why）、`docs/design/`（How）、`docs/guide/`（Usage）をコードと同じ PR で育てる。
- **規律**:
  - TDD（テストが先に失敗しない限りプロダクションコードを書かない）
  - Systematic Debugging（根本原因を特定してから修正する）
  - Verification（検証の証拠なしに完了を宣言しない。実機・目視確認が必要なものは「実機確認待ち」で止める）
