# 星叙 Rust 版

基于雪落a的星叙 v1.5.0（2186958b812e24c8e7f377dac871742208b865d0）重写 Windows x64 宿主。控制中心、桌面插件、灵动岛与任务栏挂件沿用原版 HTML、CSS、JavaScript 和 13 套预设。Rust 管理窗口、配置、文件拖放和 Windows 系统接口。运行时使用系统的 Microsoft Edge WebView2。

## v1.5.4 使用提示

- 右键灵动岛即可选择收起态形态和展开风格。菜单标记当前选项，修改后会自动保存并同步到控制中心。
- 贴边刘海使用连续的反向圆角轮廓。控制中心的四角描边随系统圆角对齐，保留窗口投影。

- 桌面系统监测条在待机时随读数直接更新，鼠标悬停时保留平滑过渡。灵动岛收起后的像素贴纸按整像素浮动，周期仍为 1.8 秒。

- 在设置中使用「完整备份」可把图片、贴纸、图标、本地歌词和邮箱绑定信息保存到一个 JSON 文件中，上限为 256 MiB。请妥善保管备份。邮箱授权码保存在当前 Windows 用户的本地加密文件中，换机需要重新授权。「导出配置」保留轻量导出方式。
- 首次启动时，程序会核对旧版图片与 Rust 目录中的副本，将旧版引用迁移到当前目录，保留原文件。重新导入时遇到缺少或重复的插件标识、异常尺寸，按提示检查后再导入。
- 单击任务栏歌词可显示或隐藏桌面歌词。灵动岛已隐藏或启用鼠标穿透时，点击待办挂件会在控制中心打开待办，并保留灵动岛原来的模式。
- 在控制中心用 Tab 和方向键移动焦点，按空格或回车操作开关。对局记录未写入时，可在帧率监控中重试保存。
- 每次发布请递增 Cargo.toml 的三段数字版本并更新 Cargo.lock。主程序和安装向导从相同的版本号生成 Windows 文件资源。构建需要 Windows SDK 的 rc.exe 或 LLVM MinGW 的 x86_64-w64-mingw32-windres。

## 启动

- 联网电脑使用 `XingXu-Rust-v1.5.4-x64-Setup.exe`。检测到已有 WebView2 时，向导直接安装星叙。如果缺少运行时，向导会从微软下载引导程序，验证数字签名后自动安装运行时。
- 断网电脑使用 `XingXu-Rust-v1.5.4-x64-Setup-Offline.exe`。向导已内置微软的 x64 WebView2 完整安装程序，无需另外下载。在线和离线版本共用同一个星叙安装包。两种向导均保留已有的 WebView2，不会为星叙卸载或降级系统运行时。
- 选择安装目录和是否创建桌面快捷方式，点击「安装星叙」。升级会读取已有安装位置，同版本可以使用任一向导打开星叙或修复安装。安装运行时失败时，请按提示重试。星叙要等检测通过后才会开始安装。
- 直接运行 MSI 或便携版需提前安装 [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/zh-cn/microsoft-edge/webview2/)。
- 使用便携包时，解压整个 ZIP，运行 dist 目录里的「星叙.exe」。请将同目录的 WebView2Loader.dll、ttb 和 presentmon 文件夹一起保留。
- 右键系统托盘中的星叙图标，选择「重启星叙」可重新启动程序。控制中心打开时会重新打开，收在托盘时会在后台重启。
- 在「控制中心 → 灵动岛 → 胶囊内容与灵动提醒」开启「自动轮播」，可设置每项停留 2 至 60 秒。右键灵动岛选择「暂时隐藏灵动岛」或「鼠标穿透」可操作下方窗口，到托盘右键菜单恢复显示或鼠标交互。
- 按住 Alt 拖动灵动岛可以沿当前屏幕边缘调整位置，靠近中点会自动居中。操作引导里的试拖只用于练习，结束后回到原位置。同一设置页可开启邮箱验证码提醒和管理绑定邮箱。
- 在「帧率监控」可查看对局曲线、删除单局或清空记录，操作后有 5 秒可以撤销。1% Low 按最慢 1% 帧的平均耗时换算。
- 将本地文件拖入灵动岛中转站，再按住文件拖到资源管理器即可复制。Esc 取消。开启「成功投递后移出中转站」仅移除暂存引用。

## 配置与旧版并行

首次正常启动会读取 %APPDATA%\XingXu\config.json，同时将图片、图标、歌词和 FPS 历史复制到 %APPDATA%\XingXu-Rust。若两个版本绑定的邮箱 ID、地址、服务器和端口一致，星叙会为缺少授权的邮箱迁移本机加密凭据。配置备份包含邮箱绑定信息，授权码单独保存在当前 Windows 用户的加密存储中。导入早期 Rust 版导出的空邮箱列表时会沿用当前绑定。

如果配置损坏，控制中心会打开恢复布局。恢复期间的修改单独保存，旧素材会保留。在设置中导入有效备份或重置配置后，原文件会备份为同目录的 `config.damaged-*.json`。

运行对照测试时先退出旧版，以免两个程序同时响应桌面热键或控制同一任务栏。

独立配置可用以下命令启动。相对路径基于当前工作目录。--profile 模式使用单独的互斥锁、WebView2 缓存和配置，跳过全局热键、登录启动和任务栏着色设置。

~~~powershell
& '.\dist\星叙.exe' --profile '.\test-profile'
& '.\dist\星叙.exe' --profile '.\test-profile' --quit
~~~

--hidden 用于登录时启动到托盘。--quit 会请求同配置实例正常退出。--restore-taskbar 可在退出后恢复本版本记录的 TranslucentTB 配置。卸载程序保留 Rust 版个人配置。

## 功能与验证范围

| 功能 | 本版实现 |
|---|---|
| 桌面和灵动岛 | 五种窗口角色、托盘与热键、按需建窗、置顶层、透明命中区、DPI 与负屏幕坐标、待办、专注计时器和限时撤销 |
| 文件 | 原生拖入路径、独立 STA 上的 Shell 拖出、按目标回执扣减、文件夹选择器、Shell 图标、打开与定位文件 |
| 剪贴板 | 会话内文字与图片、隐私格式过滤、去重、主动清空、PNG 和常见 24/32 位 DIB 位图 |
| 媒体 | Windows SMTC 播放控制、播放时间校正、封面取色、本地歌词、网易云逐字与翻译歌词、多候选切换，以及 LRCLIB 回退。可用 CoreAudio 调节音量 |
| 系统与天气 | Windows CPU、内存、系统盘、网络计数器，复用原版城市匹配与天气源，网络请求由宿主限时执行 |
| 任务栏 | TranslucentTB 样式、注册表着色回退、可选 Windows 深浅色联动、退出时还原。托盘可切换任务栏挂件及开机自启 |
| FPS | 通过 PresentMon 记录前台游戏帧率。可使用已有权限，或在控制中心请求 Windows 授权临时采集、将当前账户加入性能日志用户组 |
| 外设和灵动岛提醒 | 对接 DeviceBatteryViewer，包括离线静默采集、打开监视器、电量和连接变化。支持换歌、音量、麦克风、大小写锁定与数字锁定提示，以及通知队列和悬停 |
| 邮箱验证码 | 在控制中心绑定支持 TLS IMAP 的邮箱，通过只读会话监测新邮件，在灵动岛提示和复制验证码。授权信息使用 Windows DPAPI 加密保存 |
| 图片和图标 | 导入配置时刷新收纳盒等条目的图标，导出时嵌入缓存图标。撤销期间和新素材提交前保留文件，配置保存后按引用回收 |

对照环境、采样方法和各场景的 CPU 与内存实测见[性能报告](https://github.com/Xueluoa1/xingxu/blob/v1.5.4/docs/performance-v1.5.4.md)。

## 从源码构建

在 rust 目录中使用 PowerShell 7。Windows x64 需安装 Rust、WebView2 Runtime 与对应链接器。默认目标为 MSVC，需要 Visual Studio C++ Build Tools 和 Windows SDK。也可使用 Rust 的 x86_64-pc-windows-gnullvm 目标配合 LLVM-MinGW。Cargo.lock 固定 Rust 依赖。

~~~powershell
.\build.ps1 -Test
.\build.ps1 -Target x86_64-pc-windows-gnullvm -WixBin 'C:\Tools\wix314' -Test
~~~

要同时生成两种 EXE，请在上面带 WiX 的构建命令中增加 `-WebView2Installer <微软 x64 离线安装程序路径>`。下载地址、归档地址和校验值见 `installer/webview2-x64.json`。更换版本时，先从[微软官方页面](https://developer.microsoft.com/zh-cn/microsoft-edge/webview2/)获取 Evergreen 独立安装程序 x64，核对文件架构、来源和微软签名，再更新固定的下载地址和 SHA-256。构建会拒绝签名错误或哈希不匹配的文件。两种发行向导必须嵌入同一次构建的 MSI。

构建脚本在 dist 生成便携目录，在 release 生成 ZIP。指定 WiX 3.14 工具目录时也会生成 MSI，并使用系统 .NET Framework 4 编译器将 MSI 嵌入独立的中文 EXE 安装向导。-Test 会运行 Rust 用例，再使用系统 WebView2 打开五个隐藏页面并写出 smoke.json。Windows 图标与版本资源来源于 assets/app.rc 和 assets/icon.ico，由 build.rs 在构建时编译。`-ProductCode` 仅供维护者在同一版本内重新封装兼容的安装包时使用。常规构建请省略，发新版时递增版本号并生成新标识。

## 署名与许可

星叙原作及界面作者为雪落a（B 站「雪落a77」），采用 CC BY-NC 4.0。此版本的改动包括 Rust 系统宿主、WebView2 桥接、拖放与交付。项目许可见 LICENSE。[星叙原版](https://github.com/Xueluoa1/xingxu/releases/tag/v1.5.0)

TranslucentTB 2026.2.0 与 Intel PresentMon 2.6.0 作为独立程序分发，原声明分别位于便携目录的 ttb/LICENSE.md 和 presentmon/LICENSE.txt，源码中见 assets 下的同名目录。[TranslucentTB 对应源码](https://github.com/TranslucentTB/TranslucentTB/tree/d4636e4) · [PresentMon 源码](https://github.com/GameTechDev/PresentMon)
