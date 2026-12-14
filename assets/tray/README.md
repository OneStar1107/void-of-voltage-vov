# assets/tray — 托盘图标的品牌标记

`brand-marks.bin` 是每设备托盘图标里那块品牌标记的位图数据，由
`tools/build-tray-marks.mjs` 生成，编译期用 `include_bytes!` 嵌进 `vov.exe`
（见 `app/src-tauri/src/brand_marks.rs`）。运行时不解码图片、不缩放、不依赖字体。

**唯一事实源是 `app/ui/brand-marks.js`**：任务栏胶囊、面板、设置、小组件、托盘图标
画的是同一份路径数据。改标记只改那一个文件，然后重跑生成脚本，不会出现「界面是
一个样子、托盘是另一个样子」。

## 图标长什么样

- 标记就是进度条：白色底，电量按 `traydev.rs` 里的 `FILL`（默认左→右）填进去；
- 填充色三档：≤20% 红 `#FF5A6E`、21–50% 黄 `#F5C542`、51–100% 绿 `#37D67A`；
- 未充电：标记占满 22/24（放大到接近满格）；
- **充电：右上角叠加充电闪电**；开启类型角标（默认）时标记尺寸与常态一致，只有关闭角标的旧布局才把标记缩到 18px 给闪电让位；
- 读不到电量：整块只画底色（不填色），tooltip 显示 `--`；
- 底色跟着系统主题走：深色任务栏用白 `#F2F4F7`，**浅色任务栏用墨黑 `#1D1D1F`**，三档电量色也换成
  浅色版（`#D93A4A` / `#B88300` / `#1FA463`），否则白标在浅色任务栏上等于消失；
- 没有标记的品牌（未知设备）：用 `any` 那枚圆角方框 + 横杠。

## 标记从哪来

- **官方简化标**（Simple Icons，CC0 图形数据）：ROG 眼、罗技 G、雷蛇、赛睿靶、Xbox、
  PlayStation、微软四方、森海塞尔、Poly。
- **按官方参考图重画的 23 个品牌**：任天堂 Switch 双 Joy-Con、飞智、西伯利亚、樱桃、
  海盗船、卓威、金士顿、达尔优、雷柏、双飞燕、机械师、达摩鲨、Wooting、HHKB、
  Realforce、IQUNIX、狼蛛、黑峡谷、HyperX、乌龟海岸、漫步者、iKF、8BitDo。
- **其余没有参考图的品牌**：VOV 自己的几何字标，由 `tools/make-brand-monograms.mjs` 生成。
  同一套单线笔画与字高，保证它们和官方标并排时不抢墨。

## 格式（v3）

```text
0    "VOVM"
4    u8  版本 = 3
5    u8  记录数（当前 76）
6    u8  24px 画布上的闪电尺寸（11）
7    u8  32px 画布上的闪电尺寸（14）
8    闪电 mask(11 × 11)
129  闪电 mask(14 × 14)
325  record 0
325 + n * 1604   record n

record = key[12]（ASCII，空格补齐） || mask(18 × 18) || mask(22 × 22) || mask(28 × 28)
```

- mask 是 8 位覆盖度（0 = 空，255 = 实心），行优先；颜色在绘制时决定。
- 18 px 是充电态的标记（给闪电让位），22 px 是 24 px 画布（150% 缩放时 Windows
  要的就是 24 px）的常态，28 px 是 32 px 画布（更高 DPI）的常态。
- 当前 122229 字节。magic、版本、闪电尺寸和总长度都在编译期断言，表坏了会
  编译失败，而不是在托盘里画出乱码。

记录顺序就是 `tools/tray-marks-core.mjs` 的 `BRAND_IDS`，最后一条是 `ANY`。
构建时会比对 `app/ui/brand-marks.js` 导出的 id 列表，对不上直接报错，不会把
标记错配到别的品牌上。

## 重新生成

```bash
npm install --no-save sharp   # 唯一依赖，仅生成时用，不进运行时也不进安装包
node tools/build-tray-marks.mjs
node tools/make-brand-grid.mjs   # README 的品牌标一览与深/浅色示意图
```

生成后提交新的 `brand-marks.bin`、`brand-marks-preview.png` 与 `assets/readme/brand-marks*.png`。

## 法律

官方简化标取自 [Simple Icons](https://simpleicons.org/)（CC0 1.0 图形数据），23 个
按用户提供的官方参考图重画，其余字标由本项目自绘；三者都是各厂商商标，只用于标明「这台外设属于哪个品牌」。
详见仓库根部 `TRADEMARK.md`。

## 已知可读性

24 px 下实心标记（罗技 G、赛睿靶心、Xbox 球体、PlayStation、微软四方、森海塞尔 S、
Poly P、Switch 双 Joy-Con）都认得出；几何字标是两三个字母，字号小但笔画粗，
在 22 px 的实心框里仍然分得开。
