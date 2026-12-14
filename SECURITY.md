# 安全策略

## 支持范围

只维护最新一个公开 Release。旧版本的安装包仍可下载，但不再单独修安全问题时优先升级到最新版。

## 报告问题

发邮件到 **hyx110702@163.com**，主题写「VOV security」，附上：

- 版本号（设置 → 关于，或安装包文件名）
- Windows 版本与位数
- 复现步骤、实际结果、预期结果
- 如果涉及凭据或私有数据，先脱敏；不要在公开 issue 里贴 token、cookie、私钥或完整日志

一般 3 个工作日内回复。确认后会在下一个版本修掉，并在 CHANGELOG 里写用户能感知的部分。

## 设计边界

VOV 是一个只读的本机外设电量工具：

- **只读设备**：只发查询报文，不写灯效、DPI、回报率、宏或固件；没有写入入口。
- **免管理员**：当前用户安装与运行，不需要管理员权限；从提权环境启动会自动降权到 Explorer 的普通用户令牌。
- **无服务、无驱动**：不注册 Windows 服务，不加载内核驱动。
- **零遥测**：没有统计、崩溃上报、行为上传或设备指纹。Raw Input 只用来判断某台设备是否有活动以安排唤醒读取，只取设备句柄、类型与 VID/PID，不读坐标、按键或输入内容。
- **联网范围**：
  - 启动更新检查默认开启（可在设置 06 页关闭）；启动约 6 秒后在后台线程访问 `https://github.com/Ysto1oarX/VOV/releases/latest` 的跳转地址取出最新 tag，再对推导出的 `VOV-<tag>-win64.zip` 资产地址发 HEAD 请求核对 Content-Length；任一步失败才回退到 `api.github.com`。
  - 只有用户点击「检查更新」才会下载并安装：依次调用系统 `curl.exe`、`tar.exe`、`cmd.exe`，解包后只检查 `vov.exe` 存在，然后写更新脚本、退出并重启。
- **数据在本机**：
  - `%APPDATA%\VOV\state.json` 保存偏好、设备名、隐藏 / 置顶、历史与日志；`notify-state.json` 保存低电 / 满电的 6 小时去重记忆；`pet/` 保存自定义角色图。
  - `%LOCALAPPDATA%\VOV` 保存 boot / band / hover / edges / crash / hang 日志、任务栏位置与对齐、更新暂存；`%LOCALAPPDATA%\com.vov.desktop\EBWebView` 是 WebView2 缓存。
  - 删除 `%APPDATA%\VOV` 与 `%LOCALAPPDATA%\VOV`（以及要清除浏览器缓存时的 `com.vov.desktop`）才等于完整重置。

## 更新校验

- 只从 `github.com/Ysto1oarX/VOV` 的 Release 下载；跳转检查成功路径只接受推导出的 `VOV-<版本>-win64.zip`，失败回退时接受 Release 中的 `-win64.zip` 资产。
- 下载后由 `tar.exe` 解包到 `%LOCALAPPDATA%\VOV\update`，目前**只校验解包后的 `vov.exe` 存在**；没有独立哈希、数字签名或 zip 清单校验。
- HTTPS 由系统 `curl.exe` 完成。
- **没有代码签名**：当前安装包不是自签名构建，也没有 Authenticode 签名；其他电脑首次运行可能出现 SmartScreen「未知发布者」，点「仍要运行」即可。这不是漏洞，但意味着不能靠操作系统验证发布者身份。需要可验证签名的构建时请邮件联系作者 hyx110702@163.com。

## 不在范围

- 需要先拿到管理员权限、内核权限或物理接触才能成立的攻击。
- 第三方外设厂商固件、驱动或官方 HUB 的漏洞。
- 用户自己修改过的构建、解包后的二进制或从非本仓库来源下载的安装包。
- Windows 通知是否显示（取决于系统通知设置、免打扰与全屏状态）。

## 披露

修复发布后再公开细节。若问题已在野利用，会先发缓解措施和版本，再补完整说明。
