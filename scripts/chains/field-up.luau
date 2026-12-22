-- R-Peek Chains: ローカル常駐 club-field (@ [::1]:7879) をバックグラウンド起動して即完了する（VP 常時描画負荷ゼロ）。
return {
  id = "field:up",
  label = "Field Up",
  description = "ローカル常駐 club-field (@ [::1]:7879) を起動して疎通確認する（ワンショット）",
  slot = "club-field",
  phases = {
    { id = "up", label = "Up", cmd = { "bash", "scripts/chains/field-ctl.sh", "up" } },
  },
}
