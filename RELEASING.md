# 发布流程

每次公开更新都带版本号与更新说明，顺序如下。

1. **改版本号**：公开版本号写在 `app/src-tauri/Cargo.toml` 的 `[package.metadata] release-version`（可以四段，如 0.9.2.1），安装包名/Add-Remove/关于页/更新器都读它；`Cargo.toml`、`tauri.conf.json`、`vov-core/Cargo.toml` 的 `version` 保持三段 SemVer（Cargo 只接受三段）。
   **关于页显示的版本来自 `vov-core`**（`env!("CARGO_PKG_VERSION")`），漏改它就会出现「装的是 0.2.0、关于页写 0.1.0」。
2. **写更新说明**：在 `CHANGELOG.md` 顶部加一节，日期用当天，只写用户能感知的新增与修复。**不写「验证」「未验证」「已知差别」「未完成」「已知限制」这类状态说明**——这一条固定执行，Release 说明直接用这一节。
3. **构建**：`cmd /c "E:\sdk-nuget\build-vov.bat build --release"`（工作目录 `app/src-tauri`，先把运行中的 `vov.exe` 停掉）。
4. **打包**：把 `vov.exe`、`deskband11lib.dll`、`README.md`、`README.en.md`、`CHANGELOG.md`、`LICENSE`、`TRADEMARK.md`、`RUN.txt` 放进 `dist/VOV-<版本>-win64/`，生成 `SHA256SUMS.txt`，压缩成同名 zip。
   **安装包**：`powershell -File tools/build-installer.ps1`。它通过 `tools/fetch-nsis.ps1` 找 `makensis`：`$env:NSISDIR` → PATH → 已安装的 NSIS → 仓库自带的 `tools/vendor/nsis-3.13-win64.zip` → winget，不再需要手工解压到 `%TEMP%\nsis310`。它把 `tools/installer/vov.nsi` 里的版本号、payload 一起打进 `dist\VOV<版本>.exe`（文件名是 应用名+版本号，跟 TIM 一样）；装完在「设置 → 应用」里有卸载条目，卸载问你是否保留 `%APPDATA%\VOV`。
5. **跑一遍**：解压后的 `vov.exe` 必须能启动、任务栏与小组件正常，再发布。
6. **提交与打标签**：`git commit` → `git tag v<版本>` → `git push origin main --tags`。
   CI（`.github/workflows/ci.yml`）平时推送只跑测试与 release 构建；**推送 `v*` 标签的那一次**才额外构建 NSIS 安装包，并作为 `VOV-installer` 构建产物上传（Actions 页面可下载）。本机仍按第 4 步自己打安装包，两者互不影响。只改 `.md` 和 README/品牌图的提交不触发 CI。
7. **发 Release**：把本节更新说明单独存成 `dist/notes-<版本>.md`，再 `gh release create v<版本> dist/VOV-<版本>-win64.zip dist/VOV<版本>.exe --title "VOV <版本>" --notes-file dist/notes-<版本>.md`。不要用整份 CHANGELOG 当 Release 说明。
8. **核对**：Release 页面里的 zip 可下载、大小正确；About 的 homepage 指向 latest release。

不在仓库里放构建产物：可下载的东西只通过 Release 附件提供。
