<div align="center">

<img src="rust/assets/logo.png" alt="星叙" width="88">

# 星叙 XingXu · Rust v1.6.0

**让桌面有光，让旋律被看见。**

Windows 10 / 11 x64 · 桌面插件 · 灵动岛 · 任务栏美化 · 实时歌词

[下载已发布版本](https://github.com/Xueluoa1/xingxu/releases) · [更新记录](CHANGELOG.md) · [使用与构建](rust/README.md) · [待机实测](docs/performance-v1.6.0.md)

</div>

星叙把待办、相框、天气、系统监测和歌词放在桌面上。灵动岛可以控制音乐、暂存文件、查看外设电量，也能同时显示三个 AI 平台的剩余额度。

## v1.6.0 更新

- **AI 额度**。在「桌面插件 → AI 额度 → 设置」中开启需要监控的平台。灵动岛收起时用双环显示 5 小时和每周剩余比例，悬停展开后可滚动查看详情。桌面卡片支持翻页、双平台和三平台布局。
- **控制中心**。在深色和墨白主题间切换，按 Ctrl + K 搜索设置。桌面插件保留 13 种风格。
- **桌面插件**。新增 AI 额度、划词翻译、哔哩哔哩、系统通知和隐私传感器。启用前请查看[组件与权限](rust/README.md#v160-组件与权限)。
- **灵动岛和任务栏**。默认使用原生 GPU 绘制，保留 WebView2 兼容模式。灵动岛支持五行同步歌词、逐时天气和最高 165 Hz 动画。修复普通窗口最大化后任务栏挂件被遮挡的问题。

仓库保留 [Electron v1.5.0 源码](app/)和[原版使用说明](docs/electron-v1.5.0.md)。

## 下载安装

当前源码版本为 **v1.6.0**。请在 [Releases](https://github.com/Xueluoa1/xingxu/releases) 核对安装包版本，也可以[从源码构建](rust/README.md#从源码构建)。下表保留 v1.5.4 的下载链接和体积记录。

| Windows x64 安装包 | 下载大小 | 如何选择 |
|---|---:|---|
| [在线版 EXE](https://github.com/Xueluoa1/xingxu/releases/download/v1.5.4/XingXu-Rust-v1.5.4-x64-Setup.exe) | **4.67 MiB** | 一般选这个。已有 WebView2 时直接安装，缺少时从微软下载并自动补装 |
| [离线版 EXE](https://github.com/Xueluoa1/xingxu/releases/download/v1.5.4/XingXu-Rust-v1.5.4-x64-Setup-Offline.exe) | **286.40 MiB** | 适合断网或限制下载的电脑，内含微软 x64 WebView2 完整安装程序 |

只需运行其中一个 EXE。两个向导使用同一份星叙安装文件，都可选择安装位置和桌面快捷方式。已有的共享运行时会保留。[Release 页面](https://github.com/Xueluoa1/xingxu/releases/tag/v1.5.4)列有两个安装包的 SHA-256。

- **从旧版 Rust 升级**。退出星叙后运行向导。向导会读取原安装目录，替换旧版程序，个人配置单独保留。同版安装可选择打开或修复。
- **从 Electron v1.5.0 迁移**。先备份并退出旧版。Rust 首次启动时从 `%APPDATA%\XingXu` 读取配置，复制素材到 `%APPDATA%\XingXu-Rust`。确认插件、邮箱和登录启动正常后，再按需卸载旧版。两个版本独立安装，请避免同时接管任务栏或热键。
- **换电脑**。建议在控制中心导出完整备份。备份包含邮箱绑定信息，请妥善保管。授权码由 Windows 在本机加密保存，换机后需重新授权。

## v1.5.4 历史更新

- **灵动岛**支持每 2 至 60 秒自动轮播。右键可切换 4 种收起形态、5 种展开风格，或暂时隐藏、开启鼠标穿透。托盘菜单可恢复交互或重启星叙。
- **外设电量**只在低电量、连接或从休眠唤醒时弹出提示。普通刷新只更新数据，可直接切到外设页面查看。
- **桌面和数据**修复待办无法输入、导入旧配置时清空邮箱绑定、游戏切到后台时对局记录中断等问题。增加损坏配置恢复与完整备份。
- **界面与性能**修正贴边刘海描边与反向圆角的接缝，改善控制中心阴影和四角。窗口按需加载，相框按显示尺寸缓存预览，减少桌面监测条和灵动岛贴纸的重复绘制。

## v1.5.4 与 Electron v1.5.0 对比

| 体积 | Electron v1.5.0 | Rust v1.5.4 | 变化 |
|---|---:|---:|---:|
| 常规下载 | 130.56 MiB | 4.67 MiB（在线版） | 减少 96.4% |
| 可离线安装的下载 | 130.56 MiB | 286.40 MiB（离线版） | 增加 119.4% |
| 程序目录 | 289.24 MiB | 9.64 MiB | 减少 96.7% |

Electron 自带 Chromium。Rust 的程序目录不含共享 WebView2。首次补装运行时还需要额外的下载和磁盘空间，离线包已经包含这部分下载。两版均不计用户数据及缓存。

同一台电脑、同一套 **15 个可见桌面插件**，两轮短测取平均。内存为私有工作集，CPU 为占整机的比例，均包含相关子进程和一份任务栏助手。

| 灵动岛场景 | 原版内存 | Rust 内存 | 内存降幅 | 原版 CPU | Rust CPU |
|---|---:|---:|---:|---:|---:|
| 待机 · 收起 | 387.4 MiB | 187.3 MiB | 51.6% | 0.291% | 0.026% |
| 待机 · 展开 | 393.1 MiB | 201.5 MiB | 48.8% | 0.174% | 0.017% |
| 播放音乐 · 收起 | 466.7 MiB | 307.4 MiB | 34.1% | 0.606% | 0.365% |
| 播放音乐 · 展开 | 462.5 MiB | 270.0 MiB | 41.6% | 0.642% | 0.296% |

播放音乐并展开灵动岛时，Rust 的两轮平均工作集分别为 221.0 和 319.0 MiB。第一轮有一次明显的工作集下降，不能据此推断展开比收起更省内存。

[完整测试条件与逐轮数据](docs/performance-v1.5.4.md) · [安装验证与构建记录](docs/build-v1.5.4.md)

## 源码与许可

在 Windows x64 上使用 PowerShell 7 进入 [rust/](rust/)，按[构建说明](rust/README.md#从源码构建)安装 Rust、Windows SDK、C++ 工具链和 WebView2，运行 `.\build.ps1 -Test`。生成安装向导还需要 WiX 3.14。历史版本的构建方式见 [Electron 说明](docs/electron-v1.5.0.md)。

作者 **雪落a** · B 站 **雪落a77** · [xueluo.online](https://xueluo.online)

星叙代码、界面及文档使用 [CC BY-NC 4.0](LICENSE)，请保留署名，禁止商业用途。第三方组件遵循各自许可，包括 [TranslucentTB](rust/assets/ttb/LICENSE.md)（GPL-3.0，[对应源码](https://github.com/TranslucentTB/TranslucentTB/tree/d4636e4)）和 [Intel PresentMon](rust/assets/presentmon/LICENSE.txt)（MIT）。
