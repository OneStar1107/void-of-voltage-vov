# 品牌与美术资产声明

Void Of Voltage（VOV）的**源代码**采用 GNU General Public License v3.0（`GPL-3.0-only`），见 [LICENSE](LICENSE)。GPL 授权你运行、研究、修改与再分发代码；它不授权本文件列出的名称与美术资产。

**以下内容保留所有权利：**

- “Void Of Voltage”“VOV”名称，以及任何容易与之混淆的近似名称；
- 品牌标志：`assets/logo/` 下的全部 mark、wordmark、像素幽灵 sprite（含 `pixel-01-ghost-bolt`、`vov-pet-ghost-bolt` 等）、`assets/icons/` 下的图标；
- 应用图标：`app/src-tauri/icons/` 下的 ico/png/icns；
- 界面截图与宣传素材：`assets/screens/`、`design/`、`dist-check/` 中的图片；
- 本项目自行整理的文案与图示（PRD、DESIGN-SPEC、README 等文档中的原创表述）。

## 二次分发与衍生作品

GPL-3.0 允许你分发修改版或衍生版，但代码许可不包含品牌资产。分发时请遵守：

1. **必须移除并替换**上表所列的名称、Logo、wordmark、应用图标与截图，换成你自己独立的名称与图标；
2. 不得暗示你的版本由本项目作者发布或背书；
3. 可以如实写明 “based on Void Of Voltage (VOV)”，但不得使用其 Logo 作为你方的标识；
4. 代码部分仍须按 GPL-3.0 提供完整对应源代码与许可文本。

## 第三方素材

本项目不包含任何第三方项目的源代码，也未打包任何字体或美术库；有一处例外需要如实说明：

- **设备品牌标志**（`app/ui/brand-marks.js`，以及由它生成的
  `assets/tray/brand-marks.bin` 与 README 示意图）分三类：9 个有公开简化标的品牌
  取自 [Simple Icons](https://simpleicons.org/) 的图形数据（CC0 1.0）；23 个按用户
  提供的官方参考图重画为 24px 单色剪影；其余没有参考图的品牌使用本项目自绘的几何
  字标（`tools/make-brand-monograms.mjs` 生成）。三者都是各厂商的**商标**，权利归其所有者；
  本项目只在「标明这台外设属于哪个品牌」的指名性用途下使用它们，
  不代表任何厂商的关联、赞助或背书，也不在本项目许可证的授权范围之内。
  二次分发或商用前，请自行评估商标使用风险，或替换为你自己的图形。
- 字体全部走系统字体，未打包任何字体文件；
- 其余图片为界面截图或自绘 SVG；
- 第三方 Rust 依赖各自沿用其原有许可，见 `Cargo.lock` 与各 crate 的 `license` 字段。

如需在 GPL 之外使用上述品牌资产，请邮件联系 hyx110702@163.com。
