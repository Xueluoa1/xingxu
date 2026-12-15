# v1.5.4 安装包与构建验证

2026-12-15 · Windows x64 · [下载 Release](https://github.com/Xueluoa1/xingxu/releases/tag/v1.5.4)

## 安装方式

两种 EXE 都会先检测系统 WebView2。已有运行时则跳过补装。缺少时，在线版从微软下载引导程序，离线版直接解出完整的 x64 安装程序。完成签名验证后再运行，检查运行时就绪后才安装星叙。安装或下载失败时可重试，也可以改用离线版。离线安装并不提供离线天气、联网歌词或邮件服务。

### 安装包 SHA-256

星叙向导本身未使用代码签名证书。向导会校验微软 WebView2 安装组件的签名。下载后可以运行 `Get-FileHash .\XingXu-Rust-v1.5.4-x64-Setup*.exe -Algorithm SHA256`，将结果与下方对应文件核对。

- `XingXu-Rust-v1.5.4-x64-Setup.exe`（4,900,352 字节）

  `c1b124e2251f0643c59b60eda175ce29e898b3c8a7d74f519cc2c3957307d968`
- `XingXu-Rust-v1.5.4-x64-Setup-Offline.exe`（300,306,944 字节）

  `e0e7da65416607fbd441eaf14bb505d97f4ad8c98f0deb8fb606554c95d5f8c6`

## 验证结果

| 项目 | 核对结果 |
|---|---|
| Rust 测试 | 55 项通过，0 项失败。独立 Windows 窗口站剪贴板用例需要额外权限，按测试默认设置跳过 1 项 |
| 已有运行时 | 本机 WebView2 158.0.4370.61。两个向导均跳过补装 |
| 在线补装路径 | 实际下载 1,993,952 字节的微软引导程序并验证签名。网络故障时停止并提示可用离线版 |
| 离线补装路径 | 在不可用代理下提取 295,406,344 字节的完整运行时安装程序。微软签名及[固定哈希](../rust/installer/webview2-x64.json)均匹配 |
| 异常分支 | 检查无效文件、安装失败、需要重启和安装后仍未检测到运行时的处理 |
| 交付文件 | 在线、离线 EXE 内的 MSI 逐字节相同。分别管理解包，各自 17 个文件与构建目录一致。各通过 8 个控制中心页面与 520 个灵动岛布局检查 |
| 升级条件 | 验证只升级更低版本，保留降级阻止和同版不同构建保护 |
| 安装、修复和卸载 | 用独立测试产品标识和解出的程序文件完成一次安装。移走测试目录内的 WebView2Loader.dll 后修复成功，两个阶段均核对 17 个文件。测试产品随后卸载。未对日常安装执行这些操作 |

**验证边界**。本机已安装共享 WebView2。缺失检测和运行时安装进程的返回值由测试程序模拟，下载、提取、哈希和签名验证使用实际文件。没有卸载系统运行时，也没有在完全缺失 WebView2 的新系统上完成全流程。

### 迁移验证

此前在同一台电脑上用本地 v1.5.4 在线向导的安装逻辑，从 Rust v1.5.3 覆盖升级。Windows Installer 已移除旧版本登记，安装位置、桌面快捷方式与登录启动目标保持一致。升级前后配置文件哈希一致，15 个可见桌面插件、6 张素材和 2 个邮箱绑定保留。两份本地加密授权文件内容一致，未登录邮箱收发邮件。

公开包重新构建以去掉编译机用户目录路径，沿用同一版本及产品标识。上面的覆盖升级结果来自先前的本地构建。公开包另行完成了表中验证。仓库仅保存汇总结果。

## 构建与复核

在 [rust/](../rust/) 目录使用 PowerShell 7。环境见[构建说明](../rust/README.md#从源码构建)。本次采用 Rust 的 `x86_64-pc-windows-gnullvm` 目标和 LLVM-MinGW、WiX 3.14，按 Cargo.lock 锁定依赖。以下示例使用独立 PowerShell 会话，路径需按本机安装位置设置。

~~~powershell
$wix = 'C:\Tools\wix314'
$runtime = 'C:\Tools\MicrosoftEdgeWebView2RuntimeInstallerX64.exe'
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$env:USERPROFILE=build-user"
    "--remap-path-prefix=$((Get-Location).Path)=xingxu"
    "--remap-path-prefix=$cargoHome=cargo"
) -join [char]31
.\build.ps1 -Target x86_64-pc-windows-gnullvm -WixBin $wix -WebView2Installer $runtime -Test -ReleaseDir release/v1.5.4 -PortableDir release/v1.5.4/dist
.\tests\package-v151.ps1 -Folder release/v1.5.4 -ExpectedVersion 1.5.4
.\tests\setup-webview2.ps1 -Folder release/v1.5.4 -Version 1.5.4 -Edition both
~~~

常规构建会生成新的 Windows Installer 产品标识。发布同一版本时，两个向导必须从同一份 MSI 生成。不要把自行构建的同号安装包用作其他构建的修复源。签名、标识和生成时间等都会影响文件哈希，下列值仅用于核对本次发行文件。

| 文件 | SHA-256 |
|---|---|
| 两个向导内的 MSI | `cacbe4e5dfef21f3849346563d63707e930d8fb088ada0ef42a2bddd064dadf7` |
| 星叙.exe | `bdb5c2a89198299ed47260329c9e6ca8096978d14735588969dc753afdf6e8cf` |

[查看程序体积和运行占用对比](performance-v1.5.4.md)
