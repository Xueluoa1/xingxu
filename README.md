<div align="center">

# 星叙 XingXu

**让桌面有光，让旋律被看见。**

一款源码公开的 Windows 桌面美化工具：桌面插件 · 任务栏美化 · 任务栏挂件 · 实时歌词

![Platform](https://img.shields.io/badge/平台-Windows%2010%20%2F%2011-0078D4)
![Electron](https://img.shields.io/badge/Electron-43-47848F)
![License](https://img.shields.io/badge/许可-CC%20BY--NC%204.0-lightgrey)
![TranslucentTB](https://img.shields.io/badge/内置-TranslucentTB%20(GPL--3.0)-5c2d91)

作者：**雪落a** · B站：**雪落a77** · 个人站：[xueluo.online](https://xueluo.online)

</div>

> [!IMPORTANT]
> 星叙源码公开，**仅供个人学习与非商业使用，禁止任何商业用途**（详见 [许可](#-许可)）。
> 任务栏美化内置了第三方开源软件 **TranslucentTB**，它单独遵循 GPL-3.0。

---

## ✨ 功能

### 灵动岛

在控制中心启用「灵动岛」，也可用 **Alt + Shift + I** 或托盘菜单切换。选择显示器后可停靠顶部、左侧或右侧。按住 Alt 沿边缘拖动可调整位置。灵动岛关闭时释放窗口并停止外设采集。

- **实况**显示媒体封面、当前歌词、播放进度和三键控制，旁边可查看帧率、天气、网速和外设电量。点帧率进入控制中心，点外设进入电量页。
- **中转**可暂存最多 24 个本地文件或文件夹的引用。双击打开，Ctrl 点选可多选。拖到 Windows 桌面空白处或资源管理器可复制文件，拖到星叙文件夹可添加快捷入口。目标接受投递后，对应项目自动离开中转站。按 Esc 取消或目标拒收时保留暂存项，原文件仍在原处。
- **外设**以圆环呈现电量，显示连接方式、充电状态和休眠缓存，支持刷新与打开监视器。
- **专注**将待办同步至桌面和任务栏。支持 25、15、5 分钟及自定义时长，可暂停、继续和重置。收起时显示剩余分钟。

控制中心可独立选择 12 套材质，也可跟随全局。可调背景不透明度（20%–100%）、整体缩放（80%–135%）、字体、颜色、间距与展开圆角。玻璃、玻璃2、茶珀在启用磨砂时取灵动岛所在屏幕的壁纸。收起可选胶囊或 3–8 px 呼吸条，展开可选悬停、单击或双击。滚轮轮换已勾选的指标，切歌、外设和番茄提醒分别控制，悬停提醒时暂停消失计时。

右键灵动岛可更换停靠边缘和收起形态，或打开设置。恢复默认会重新启用灵动岛并保留中转站文件，可单独清空暂存。

#### DeviceBatteryViewer 本地桥接

监视器可在 `%LOCALAPPDATA%\Programs\DeviceBatteryViewer\xingxu_bridge_v1.json` 原子替换 UTF-8 JSON。例如：

```json
{"schema":"xingxu_periph_bridge_v1","threshold":20,"devices":[{"key":"mouse-1","kind":"mouse","name":"无线鼠标","connection":"2.4G","level":36,"charging":false,"stale":false}]}
```

百分比未知时使用 `null`，档位放在 `level_label`。`updated_at` 接受 Unix 秒、毫秒或 ISO 时间。未提供桥接文件时读取旧版 `battery_snapshot_v1.json` 和 `tray_config.json`。

**只运行星叙也可以刷新电量。** 开启灵动岛后，托盘在线时显示「实时联动中」，通过本地文件和注册消息请求刷新或打开监视器。托盘退出后，星叙使用监视器的 `--once` 静默读一次，随后每 120 秒采集。打开外设面板可提前采集，间隔至少 30 秒；手动点「刷新电量」的最短间隔为 10 秒。同一时间只运行一次采集，超过 15 秒自动终止。关闭灵动岛即停止采集。获取的新读数也会更新最低电量胶囊和低电量、充电提醒。

星叙依次从桥接文件记录的便携版路径、默认安装目录和当前用户的卸载注册表项定位程序。源码安装使用 `pythonw.exe` 运行 `launcher_main.py`。「打开监视器」可单独唤起完整界面。未检测到程序或数据目录时，不启动采集轮询。

### 桌面插件
可自由拖动、缩放、吸附对齐和锁定位置。文件夹在插件所在屏幕的可用工作区居中展开，支持 4K、超宽屏、竖屏和不同的 Windows 缩放比例。

| 插件 | 说明 |
|---|---|
| 时间与日期 | 当前时间、日期、星期 |
| 天气 | 实况与多日预报，支持多城市。可在设置或天气插件中切换中国气象局（默认）、全球气象和 wttr.in。重名区县可输入「北京朝阳」这样的省市组合 |
| 系统状态 | CPU、内存、磁盘、网络实时占用 |
| 音乐信息 | 自动识别正在播放的音乐，可切歌、暂停 |
| 歌词显示 | 自动匹配歌词，随播放进度滚动 |
| 待办 | 快速记事、勾选完成或删除 |
| 快捷启动 | Dock 栏，把快捷方式或文件拖进来即可 |
| 日历 | 月历视图，周末标识 |
| 收纳盒 | 常驻桌面，拖入项目后自动排列，双击图标打开。 |
| 文件夹 | 可展开的 136 × 136 桌面收纳框。单击在当前工作区中央展开，拖动移动小框。支持封面、微缩预览、拖入文件或文件夹、拖动排序和右键移除。单击项目打开，默认自动收起，可在控制中心关闭。点空白处、收起按钮或按 Esc 返回桌面。 |
| 相框 | 图片铺满插件，可绑定程序 / 文件 / 文件夹，双击打开 |
| 系统功能入口 | 回收站、此电脑、系统设置、下载、控制面板 |
| FPS 显示 | 游戏 / 前台程序的真实帧率、整局曲线及所在屏幕刷新率 |

**12 套全局样式**按四列三行排列。可在控制中心应用到全部插件与任务栏，也可在桌面右键菜单中单独设置插件。

| 第一列 | 第二列 | 第三列 | 第四列 |
|---|---|---|---|
| 经典 | 拟态 | 玻璃 | 玻璃2 |
| 茶珀 | 深色 | 流金 | 极光 |
| 青岚 | 暖砂 | 素白 | 墨白 |

### 帧率监控

在控制中心打开「帧率监控」，或添加「FPS 显示」桌面插件。每个插件可单独选择智能游戏、前台程序或仅屏幕刷新率。页面顶部和各个插件可独立选择刷新率来源屏幕。默认跟随桌面插件所在屏，指定的扩展屏断开时回退主屏。待机时插件显示所选显示器的 Hz 和帧周期，游戏渲染时显示采集到的 FPS。置顶的 FPS 插件可在全屏时继续刷新。

游戏帧率由 Intel PresentMon 2.6.0 x64 通过 Windows ETW 采集。首次使用可在插件独立设置或帧率监控页选择授权方式。

- **长期使用**：加入性能日志用户组，注销并重新登录或重启 Windows 后生效。
- **立即采集**：同意 Windows 授权后，独立的后台采集器负责本次会话。可随时停止；自动请求授权默认关闭。星叙主窗口保留普通权限，资源管理器拖入文件仍可使用。

「自动监测并记录游戏帧率」默认开启。游戏在后台继续渲染时仍能监测；暂停渲染时保留本局，空闲时间不计入帧率。切换到另一款正在渲染的游戏、游戏退出、手动结束或退出星叙时结算。图表同时绘制平均 FPS 与最近约 3 秒的 1% Low。悬停可查看时段、两条曲线的数值、区间最低与最高帧和帧耗时。图下显示整局统计，选择历史记录时同步切换。旧记录的曲线用区间最低帧近似该采样点的 1% Low。整局平均按总有效帧数和总有效帧耗时计算，最高和最低取活跃秒平均帧率的极值，1% Low 取最慢 1% 帧的平均帧耗时换算。采集会跳过首秒和跨空闲期的间隔。

有效渲染满 10 秒的对局单独保存在 `%APPDATA%\XingXu\fps\`。长局曲线会合并相邻采样并保留极值；只保留最近 5 局，支持删除单局或清空历史。

### 任务栏美化（基于内置 TranslucentTB）
- **10 套任务栏样式**。经典、深色和素白使用纯色。玻璃、玻璃2、茶珀、流金、极光、青岚和暖砂使用各自的亚克力颜色与透明度。「应用到全部」会为拟态配经典任务栏，为墨白配深色任务栏。
- **填充方式**：纯色 / 亚克力（磨砂玻璃）/ 全透明，颜色和透明度可调
- **主屏和副屏共用外观设置**。显示器插拔、休眠唤醒或改分辨率后，星叙会尝试重新应用，也可手动点「重新应用到全部屏幕」
- 某块屏幕上有全屏或最大化窗口时，只有那块屏幕恢复 Windows 默认外观（可关闭）
- 可选同时切换系统深色模式，让任务栏图标和时钟在深色背景上看得清
- 关闭美化、退出或卸载星叙时自动还原任务栏

### 任务栏挂件
时间、日期、天气、歌词短句、系统资源、待办提醒，显示在任务栏上；可选图标 + 文字或纯文字，待办提醒可自定义图标和颜色。

### 音乐与歌词
- 通过系统媒体接口（SMTC）识别 QQ 音乐、网易云音乐、酷狗、Spotify 等正在播放的歌曲
- 歌词来源：本地绑定的 .lrc → 网易云音乐 → LRCLIB，可手动切换下一个匹配
- 支持歌词偏移微调、播放 / 暂停 / 切歌

### 日常交互

- 控制中心、桌面音乐插件与灵动岛支持点击或拖动播放进度。播放器支持 Windows SMTC 进度跳转时，双击桌面完整或双行歌词可从该句播放。
- 移除桌面插件、快捷启动图标、文件夹或收纳盒项目，清空中转站、清理已完成待办，以及删除帧率记录后，可在 5 秒内点击「撤销」。恢复全部默认设置需在 4 秒内再次点击确认。
- 日历可翻月并回到今天，双击待办文字可修改。收纳盒支持内部排序，Dock、收纳盒和文件夹中的项目可修改显示名称或打开所在位置。
- 灵动岛收起时滚轮可轮换内容。按住 Alt 拖动接近中心时会吸附归零。在中转站可通过右键操作文件，或选中后按 Delete、Backspace 移除。
- 单击任务栏天气可刷新温湿度，单击待办可进入专注页，中键点击歌词可播放或暂停。控制中心可定位插件，查看天气结果，在帧率图表上对照两条曲线的采样点。

### 快捷键
| 快捷键 | 作用 |
|---|---|
| Alt + Shift + I | 显示或隐藏灵动岛 |
| `Alt + Shift + D` | 显示 / 隐藏桌面插件 |
| `Alt + Shift + T` | 开启 / 关闭任务栏美化 |
| `Alt + Shift + L` | 锁定 / 解锁歌词插件 |

---

## 📦 安装

1. 在 [GitHub Releases](https://github.com/Xueluoa1/xingxu/releases/latest) 下载对应版本的 Windows 安装程序 `XingXu-<版本号>-Setup.exe`。版本变更见 [更新记录](CHANGELOG.md)。
2. 运行安装程序，选择安装位置（可选创建桌面快捷方式；开机自启可在星叙「设置」中开启）
3. 安装后从开始菜单或托盘图标打开「控制中心」进行设置

**系统要求**：Windows 10 / Windows 11，x64。内置 TranslucentTB 便携版要求 Windows 11。安装程序依赖 .NET Framework 4.x。

**卸载**：在「设置 → 应用」或开始菜单中卸载。卸载时会结束内置的 TranslucentTB、还原任务栏外观；如果你自己装了 TranslucentTB，会还原它原来的配置。可选择是否保留用户数据。

用户数据位置：`%APPDATA%\XingXu`（`config.json`、图片、歌词缓存）。

---

## 🪟 关于内置的 TranslucentTB

任务栏的真透明 / 亚克力效果由开源项目 [TranslucentTB](https://github.com/TranslucentTB/TranslucentTB) 实现，星叙在 `app/ttb/` 中附带了它的**未经修改的便携版**（2026.2，提交 d4636e4）。

星叙与它的关系：

- TranslucentTB 作为**独立进程**运行，星叙不注入、不修改它的代码；
- 星叙只负责把你在「任务栏美化」里的选择写成 TranslucentTB 的 `settings.json`，TranslucentTB 会实时读取并生效；
- 如果检测到你已经安装了 TranslucentTB（如微软商店版），星叙会**优先复用它**，并先备份它原来的配置，退出时还原；
- 没有安装时，使用内置便携版，只在「任务栏美化」开启时运行，关闭或退出时结束；
- 显示器变化后 TranslucentTB 有时只接管主屏，星叙会自动重写配置并重启它，尝试恢复副屏效果；
- 找不到任何 TranslucentTB 时，退回到系统强调色方式给任务栏着色（只有纯色效果）。

TranslucentTB 版权归其贡献者所有，遵循 **GPL-3.0**，许可全文见 `app/ttb/LICENSE.md`，对应源代码见 <https://github.com/TranslucentTB/TranslucentTB/tree/d4636e4>。星叙的非商业条款**不适用于** TranslucentTB 本身。

---

## 🛠 从源码运行

```powershell
git clone https://github.com/Xueluoa1/xingxu.git xingxu
cd xingxu
# 1. 下载 Electron 43 x64 运行时，解压到 electron\ 目录
# 2. 安装依赖
cd app; npm install; cd ..
# 3. 启动
.\electron\electron.exe .\app
```

调试：设置环境变量 `XX_DEBUG=1` 会输出日志；`XX_UD=<目录>` 可使用独立的数据目录，不影响正在使用的配置。

### 打包安装程序

在仓库根目录运行以下命令。请先按上节安装 `app` 的生产依赖，并准备好 Electron 43 x64 运行时。首次打包使用空的 `dist\XingXu` 目录。

```powershell
New-Item -ItemType Directory -Force dist\XingXu | Out-Null
Copy-Item electron\* dist\XingXu -Recurse -Force
Move-Item dist\XingXu\electron.exe dist\XingXu\XingXu.exe -Force
New-Item -ItemType Directory -Force dist\XingXu\resources\app | Out-Null
Copy-Item app\* dist\XingXu\resources\app -Recurse -Force
powershell -NoProfile -ExecutionPolicy Bypass -File build\installer\build.ps1
```

脚本打包应用并调用 .NET Framework 4 的 `csc.exe`，生成 `build\installer\out\XingXu-Setup.exe` 和 `Uninstall.exe`。已有发布目录时可用 `-SourceDir` 指定。已有 `out\payload.zip` 时也可沿用 Git Bash 脚本 `build/installer/build.sh`。

---

## 🗂 目录结构

```
app/
├── main.js        主进程：窗口、状态、天气、歌词、任务栏
├── ttb.js         控制 TranslucentTB（写配置、启动、自愈、还原）
├── tbcolor.js     系统深浅色与强调色（无 TranslucentTB 时的退路）
├── native.js      Win32 调用（koffi）
├── media.ps1      读取系统媒体信息（SMTC）
├── preload.js / broadcast.js
├── fps.js         游戏识别、采集授权与对局生命周期
├── presentmon/    Intel PresentMon 2.6.0 x64 与 MIT 许可证
├── ttb/           内置 TranslucentTB 便携版（GPL-3.0）
└── ui/            控制中心 cc*、桌面插件 desk*、任务栏挂件 bar*
build/
├── gen-icon.js
└── installer/     C# 安装 / 卸载程序
```

---

## 📄 许可

- **星叙自身的代码、界面与文档**：[CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/deed.zh-hans)（署名-非商业性使用）。
  可以自由使用、修改、转载，但须署名「雪落a」并注明出处，**不得用于商业用途**。需要商业授权请到 [xueluo.online](https://xueluo.online) 联系作者。
- **Intel PresentMon 2.6.0**（`app/presentmon/`）采用 MIT 许可，附未修改的官方控制台程序与许可证。星叙通过标准输出读取统计数据。[官方发布](https://github.com/GameTechDev/PresentMon/releases/tag/v2.6.0)
- **TranslucentTB**（`app/ttb/`）：GPL-3.0，版权归 TranslucentTB 贡献者。
- **Electron**、**koffi**：MIT。

完整说明见 [LICENSE](LICENSE)。

> 说明：CC BY-NC 不是 OSI 认可的"开源许可证"，这里的"开源"指源代码完全公开、可自由学习和修改。

---

## 🙏 致谢

- [TranslucentTB](https://github.com/TranslucentTB/TranslucentTB) — 任务栏透明 / 亚克力效果
- [Electron](https://www.electronjs.org/) · [koffi](https://koffi.dev/)
- 歌词数据：网易云音乐、[LRCLIB](https://lrclib.net/) · 天气数据：[中国气象局](https://weather.cma.cn/)、[中央气象台](https://www.nmc.cn/)、[Open-Meteo](https://open-meteo.com/)、[wttr.in](https://wttr.in/)

---

<div align="center">

作者 **雪落a** · B站 **雪落a77** · [xueluo.online](https://xueluo.online)

觉得好用的话，点个 ⭐ Star 支持一下～

</div>
