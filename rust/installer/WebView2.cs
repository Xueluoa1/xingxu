using Microsoft.Win32;
using System;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Threading;

namespace XingXu
{
    // Keep the prerequisite independent from the WebView and the application MSI.
    // WindowsInstaller is entered only after a second successful runtime check.
    static class WebView2
    {
        const string Client = @"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
        const string BootstrapUrl = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
        const string OfflineFile = "MicrosoftEdgeWebView2RuntimeInstallerX64.exe";
        const string OnlineFile = "MicrosoftEdgeWebview2Setup.exe";
        const int MaxBootstrapBytes = 16 * 1024 * 1024;
        internal static bool Offline { get { return Package.RuntimeHash.Length != 0; } }
        internal static string Edition { get { return Offline ? "离线版" : "在线版"; } }

        internal static bool ValidVersion(string raw)
        {
            Version v;
            return Version.TryParse(raw, out v) && v.Revision >= 0 && v > new Version(0, 0, 0, 0);
        }

        static bool HasVersion(RegistryHive hive)
        {
            try {
                using (var root = RegistryKey.OpenBaseKey(hive, RegistryView.Registry32))
                using (var key = root.OpenSubKey(Client))
                    return key != null && ValidVersion(key.GetValue("pv", null, RegistryValueOptions.DoNotExpandEnvironmentNames) as string);
            } catch (UnauthorizedAccessException) { return false; }
              catch (System.Security.SecurityException) { return false; }
              catch (IOException) { return false; }
        }

        internal static bool Installed()
        {
            return HasVersion(RegistryHive.LocalMachine) || HasVersion(RegistryHive.CurrentUser);
        }

        internal static void Ensure(Action<string> report)
        {
            EnsureCore(Installed, RunInstaller, report);
        }

        internal static void EnsureCore(Func<bool> detected, Func<string, int> launch, Action<string> report)
        {
            report("正在检测 WebView2 运行时…");
            if (detected()) return;

            string dir = Path.Combine(Path.GetTempPath(), "XingXu-WebView2-" + Guid.NewGuid().ToString("N"));
            string path = Path.Combine(dir, Offline ? OfflineFile : OnlineFile);
            Directory.CreateDirectory(dir);
            try {
                report(Offline ? "正在提取内置的 WebView2 安装程序…" : "正在从微软下载 WebView2 引导程序…");
                using (var output = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None)) {
                    if (Offline) {
                        using (var resource = typeof(WebView2).Assembly.GetManifestResourceStream(OfflineFile)) {
                            if (resource == null) throw new InvalidDataException("离线运行时缺失，请重新获取星叙离线安装包。");
                            resource.CopyTo(output);
                        }
                    } else {
                        try { Download(output); }
                        catch (WebException e) {
                            if (e.Response != null) e.Response.Close();
                            throw new IOException("无法从微软下载 WebView2。请检查网络后重试，或使用星叙离线安装包。\n" + e.Message, e);
                        }
                    }
                }
                report("正在验证 WebView2 安装程序的微软数字签名…");
                // Deny replacement and writes between signature verification and execution.
                int code;
                using (var locked = File.Open(path, FileMode.Open, FileAccess.Read, FileShare.Read)) {
                    Verify(locked);
                    if (detected()) return; // Another installer may have finished meanwhile.
                    report(Offline ? "正在离线安装 WebView2，请稍候…" : "正在下载并安装 WebView2，请保持网络连接…");
                    code = launch(path);
                }
                if (code == 3010 || code == 1641)
                    throw new InvalidOperationException("WebView2 安装需要重启 Windows。重启后请再次运行星叙安装程序。");
                if (code == 0) {
                    for (int i = 0; i < 20; i++) {
                        if (detected()) return;
                        Thread.Sleep(250);
                    }
                }
                if (detected()) return;
                string hint = Offline ? "请检查系统安装权限和磁盘空间后重试。" : "请检查网络后重试，或使用星叙离线安装包。";
                throw new InvalidOperationException("安装后仍未检测到 WebView2（返回码 0x" + code.ToString("X8") + "）。" + hint);
            } finally {
                try { File.Delete(path); Directory.Delete(dir); }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
        }

        static int RunInstaller(string path)
        {
            var start = new ProcessStartInfo(path, "/silent /install") {
                UseShellExecute = false, WorkingDirectory = Path.GetDirectoryName(path)
            };
            using (var p = Process.Start(start)) {
                p.WaitForExit();
                return p.ExitCode;
            }
        }

        static void Download(Stream output)
        {
            ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            var url = new Uri(BootstrapUrl);
            for (int hop = 0; hop <= 6; hop++) {
                if (url.Scheme != Uri.UriSchemeHttps || !url.IsDefaultPort || url.UserInfo.Length != 0)
                    throw new InvalidDataException("WebView2 下载地址无效，请改用星叙离线安装包。");
                var req = (HttpWebRequest)WebRequest.Create(url);
                req.AllowAutoRedirect = false;
                req.Timeout = 30000;
                req.ReadWriteTimeout = 30000;
                using (var response = (HttpWebResponse)req.GetResponse()) {
                    int status = (int)response.StatusCode;
                    if (status == 301 || status == 302 || status == 303 || status == 307 || status == 308) {
                        var location = response.Headers["Location"];
                        if (String.IsNullOrEmpty(location)) break;
                        url = new Uri(url, location);
                        continue;
                    }
                    if (status != 200 || response.ContentLength > MaxBootstrapBytes) break;
                    using (var stream = response.GetResponseStream()) {
                        var buffer = new byte[65536];
                        int read, total = 0;
                        while ((read = stream.Read(buffer, 0, buffer.Length)) != 0) {
                            total += read;
                            if (total > MaxBootstrapBytes) throw new InvalidDataException("WebView2 下载内容大小异常。");
                            output.Write(buffer, 0, read);
                        }
                        if (total > 0 && (response.ContentLength < 0 || response.ContentLength == total)) return;
                    }
                    break;
                }
            }
            throw new InvalidDataException("WebView2 下载不完整。请重试或使用星叙离线安装包。");
        }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        struct TrustFile
        {
            internal uint Size;
            [MarshalAs(UnmanagedType.LPWStr)] internal string Path;
            internal IntPtr Handle, KnownSubject;
        }

        [StructLayout(LayoutKind.Sequential)]
        struct TrustData
        {
            internal uint Size;
            internal IntPtr Policy, ClientData;
            internal uint UiChoice, RevocationChecks, UnionChoice;
            internal IntPtr File;
            internal uint StateAction;
            internal IntPtr State, Url;
            internal uint Flags, Context;
            internal IntPtr SignatureSettings;
        }

        [DllImport("wintrust.dll", ExactSpelling = true)]
        static extern int WinVerifyTrust(IntPtr hwnd, ref Guid action, ref TrustData data);

        internal static void Verify(FileStream input)
        {
            if (Offline) {
                using (var sha = SHA256.Create()) {
                    if (BitConverter.ToString(sha.ComputeHash(input)).Replace("-", "") != Package.RuntimeHash)
                        throw new InvalidDataException("WebView2 离线组件校验失败，请重新获取安装包。");
                }
            }
            var action = new Guid("00AAC56B-CD44-11D0-8CC2-00C04FC295EE");
            var file = new TrustFile { Size = (uint)Marshal.SizeOf(typeof(TrustFile)), Path = input.Name };
            var data = new TrustData {
                Size = (uint)Marshal.SizeOf(typeof(TrustData)), UiChoice = 2, UnionChoice = 1,
                // WTD_CACHE_ONLY_URL_RETRIEVAL: the offline path must work without a network.
                Flags = Offline ? 0x1000u : 0u,
                File = Marshal.AllocHGlobal((int)file.Size)
            };
            try {
                Marshal.StructureToPtr(file, data.File, false);
                try {
                    int result = WinVerifyTrust(new IntPtr(-1), ref action, ref data);
                    if (result != 0) throw new InvalidDataException("WebView2 数字签名无效（0x" + result.ToString("X8") + "），已停止安装。");
                } finally { Marshal.DestroyStructure(data.File, typeof(TrustFile)); }
            } finally { Marshal.FreeHGlobal(data.File); }

            using (var signer = new X509Certificate2(X509Certificate.CreateFromSignedFile(input.Name))) {
                var info = FileVersionInfo.GetVersionInfo(input.Name);
                if (signer.GetNameInfo(X509NameType.SimpleName, false) != "Microsoft Corporation" ||
                    !String.Equals(info.OriginalFilename, "MicrosoftEdgeUpdateSetup.exe", StringComparison.OrdinalIgnoreCase))
                    throw new InvalidDataException("文件并非预期的微软 WebView2 安装程序，已停止安装。");
            }
        }
    }
}
