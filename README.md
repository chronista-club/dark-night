# DarkNight (`dark-night`)

> *Do not go gentle into that good night,*  
> *Rage, rage against the dying of the light.*
>
> — Dedicated to Sir Michael Caine (2026-12-02)

**DarkNight** は、[`floor-burst`](https://github.com/chronista-club/floor-burst) の空間（Club / Field）において、「5人目のバンドメンバー」が音の気配を感じながら **光・影・建築空間・カメラ・Metal シェーダを即興演奏するための空間演奏アプリ** です。

音の楽器である [`ladyland`](https://github.com/chronista-club/ladyland) と対をなし、機械的な固定 BPM クロックによる主従ではなく、実時間（`TimeUs`）の上で流れてくる 24-bit / 48kHz の生音と気配（`.energy` / `.pulse` / `.cue`）に共鳴して、二度と同じ夜にならない唯一無二の空間を立ち上げます。

---

## 美学と北極星（North Star）

- **深い闇 × ミニマルでストイックな建築構造 × 圧倒的な光のグリッドとシルエット**
  - クリストファー・ノーラン監督『ダークナイト』の地下バンカー（無機質なコンクリート空間と天井一面の発光グリッド、そこに浮かび上がるシルエット）を空間演出の原風景とする。
  - 原典へのクリエイターとしてのリスペクトから同名（`Knight`）は避け、マイケル・ケインが『インターステラー』で詠んだ *"that good night / dying of the light"* の **`Night`** を重ねて **`DarkNight` / `dark-night`** と名付けた。

---

## エコシステムにおける位置づけ

| レポ | 役割 |
|---|---|
| **[`dark-night`](https://github.com/chronista-club/dark-night)（このレポ）** | **空間の楽器（5人目のバンドメンバー）**。音と気配を感じ取り、光・空間・カメラ・シェーダをライブ演奏して `floor-burst` へ送る |
| [`ladyland`](https://github.com/chronista-club/ladyland) | **音の楽器・制作スタジオ**。64-Track AUv3・ミキサー・`story.kdl` を演奏し、24-bit / 48kHz の音と気配を `floor-burst` へ送る |
| [`floor-burst`](https://github.com/chronista-club/floor-burst) | **母艦（場・空気）**。実時間 `TimeUs` の上で 24-bit / 48kHz Audio と空間状態を無欠落・完全同期で中継し、観客（Mac / Vision Pro Viewer）が飛び込むハコ |
| [`lnx`](https://github.com/chronista-club/lnx) | **物理機材ルーティング基盤**。MIDI コントローラ（ROTO / X-Touch / LPD8 / Keystage 等）の所有権を `ladyland` と `dark-night` へ動的に振り分ける |

---

## 設計原則

1. **音の楽器と空間の楽器の分離**
   - `ladyland` は音とグルーヴに集中し、`dark-night` は光と空間の演奏に集中する。役割を分担することで、人間同士（または AI とのセッション）で呼吸がピタッとハマった瞬間の喜びを生む。
2. **実時間 `TimeUs` とバンド的共鳴**
   - 場を固定 BPM の檻で縛らない。生バンドの揺らぎやブレイク、曲間の溜めをそのまま受け止め、連続的な熱量（`.energy`）と離散的なアイコンタクト（`.cue`）によって音と光を共鳴させる。

## ライセンス

MIT
