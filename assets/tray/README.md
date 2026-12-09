# assets/tray — 托盘图标的品牌标记

`brand-marks.bin` 是每设备托盘图标里那块「品牌标记」的位图数据，由
`tools/build-tray-marks.mjs` 从 `design/prototypes/logos/*.svg` 一次性生成，
编译期用 `include_bytes!` 嵌进 `vov.exe`（见 `app/src-tauri/src/brand_marks.rs`）。
运行时不解码任何图片、不缩放、不依赖字体。

## 格式

```text
0   "VOVM"
4   u8  版本（当前 1）
5   u8  记录数（当前 12）
6   u8  保留 0
7   u8  保留 0
8   record 0
8 + n * 1192   record n

record = key[8]（ASCII，空格补齐） || mask(20 × 20) || mask(28 × 28)
```

- mask 是 8 位覆盖度（0 = 空，255 = 实心），行优先；颜色在绘制时用设备品牌的
  强调色乘上去，所以一张 mask 服务所有配色。
- 20 px 是 24 px 托盘画布上的标记尺寸（150% 缩放时 Windows 要的就是 24 px）；
  28 px 是 32 px 画布上的尺寸（更高 DPI 才会用到）。
- 文件总长 14312 字节。长度、magic 和版本在编译期断言，表坏了会编译失败，
  而不是在托盘里画出乱码。

当前记录（顺序即文件内顺序）：ASUS、CORSAIR、HYPERX、LOGITECH（logi 字标）、
LOGITECG（罗技 G）、NINTENDO、PLAYSTAT、RAZER、REPUBLIC（ROG 之眼）、SONY、
STEELSER、XBOX。

## 重新生成

```bash
node tools/build-tray-marks.mjs
```

脚本需要 [sharp](https://sharp.pixelplumbing.com/)（唯一依赖，仅生成时用，
不进入运行时也不进入安装包）：

```bash
npm install --no-save sharp   # 或在带 sharp 的环境里跑
```

生成后请提交新的 `brand-marks.bin` 和 `brand-marks-preview.png`（12 个标记在
20 px / 28 px 下的白色对照图）。

## 法律

这些图形是各厂商的商标，取自 Simple Icons（CC0 1.0 图形数据），只用于标明
「这台外设属于哪个品牌」。详见仓库根部 `TRADEMARK.md`；二次分发前请自行评估
商标使用风险。

## 目前已知的可读性

24 px 画布上，实心或高对比的标记（罗技 G、赛睿靶心、雷蛇三蛇、Xbox 球体、
PlayStation 符号、ROG 之眼）读得出来；纯文字字标（SONY、Nintendo、HyperX、
ASUS）在这个尺寸下会糊成一条线——这是字标的固有下限，不是渲染 bug。
