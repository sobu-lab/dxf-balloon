# dxf-balloon（試作）

二次元図面（DXF）から、クリックした場所に一番近い寸法・規格を取り出し、番号を付ける道具の最小試作。Rust製、依存クレートなし。

考え方:
- 正本はJSON（番号・座標・値）
- 見せる用に、番号入りのDXFを書き出す
- OCRは使わない。DXF内の文字データをそのまま読む

## 使い方

```powershell
cargo build --release

# 文字と寸法の一覧
.\target\release\dxf-balloon.exe list examples\sample.dxf

# 座標(11,21)に一番近いものを探す（クリックの代わり）
.\target\release\dxf-balloon.exe nearest examples\sample.dxf 11 21

# 番号を付けてJSONに保存
.\target\release\dxf-balloon.exe annotate examples\sample.dxf 11 21 annotations.json

# 番号入りのDXFを書き出す
.\target\release\dxf-balloon.exe export examples\sample.dxf annotations.json numbered.dxf

# 図面ビューアー（1ファイルHTML）を書き出す。ブラウザで開いてクリックすると番号が付く
.\target\release\dxf-balloon.exe view examples\sample.dxf viewer.html
```

## 確認済み（2026-12-24、Linux）

- cargo test: 4件合格
- サンプルDXFで list / nearest / annotate / export が動作
- releaseビルド約351KB（サイズ最適化設定入り）

## まだ無いもの

- 実図面での表示確認（線・円・文字・寸法のみ描画。ブロックや曲線は未対応）
- 実図面での検証（会社の形式がDXFかどうか未確認）
- 寸法の公差・規格表記の解釈
