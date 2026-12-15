using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Forms;

[assembly: AssemblyTitle("星叙 Rust 安装程序")]
[assembly: AssemblyProduct("星叙 Rust")]
[assembly: AssemblyCompany("雪落a")]
[assembly: AssemblyVersion(XingXu.Package.Version + ".0")]
[assembly: AssemblyFileVersion(XingXu.Package.Version + ".0")]

namespace XingXu
{
    static class App
    {
        internal const string Name = "星叙 Rust", Version = Package.Version, Author = "雪落a";

        [DllImport("msi.dll", CharSet = CharSet.Unicode)]
        static extern int MsiQueryProductState(string product);
        [DllImport("msi.dll", CharSet = CharSet.Unicode)]
        static extern int MsiGetComponentPath(string product, string component, StringBuilder path, ref uint length);
        [DllImport("msi.dll", CharSet = CharSet.Unicode)]
        static extern uint MsiGetProductInfo(string product, string property, StringBuilder value, ref uint length);
        [DllImport("msi.dll", CharSet = CharSet.Unicode)]
        static extern uint MsiEnumRelatedProducts(string upgrade, uint reserved, uint index, StringBuilder product);
        [DllImport("msi.dll", CharSet = CharSet.Unicode)]
        static extern int MsiQueryFeatureState(string product, string feature);

        internal static bool Installed { get { return MsiQueryProductState(Package.ProductCode) == 5; } }
        internal static string InstalledExe()
        {
            string file = HostPath(Package.ProductCode);
            return File.Exists(file) ? file : null;
        }
        static string HostPath(string product)
        {
            var buffer = new StringBuilder(32768);
            uint length = (uint)buffer.Capacity;
            if (MsiGetComponentPath(product, Package.HostComponent, buffer, ref length) != 3)
                return null;
            return buffer.ToString();
        }
        internal static string InitialDirectory(out bool desktop)
        {
            var product = new StringBuilder(39);
            for (uint i = 0; MsiEnumRelatedProducts(Package.UpgradeCode, 0, i, product) == 0; i++) {
                var registered = product.ToString();
                var file = HostPath(registered);
                if (!String.IsNullOrEmpty(file)) {
                    desktop = MsiQueryFeatureState(registered, "DesktopShortcut") == 3;
                    return Path.GetDirectoryName(file);
                }
            }
            desktop = true;
            try {
                var drive = new DriveInfo("D");
                if (drive.IsReady && drive.DriveType == DriveType.Fixed && drive.AvailableFreeSpace > 1L << 30)
                    return @"D:\Apps\XingXu-Rust";
            } catch (IOException) { }
            return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "XingXu-Rust");
        }

        static string SourceName(bool repair)
        {
            if (!repair) return Package.FileName;
            // Secure repair looks for the name recorded at first installation, even for a renamed MSI.
            var buffer = new StringBuilder(260);
            uint length = (uint)buffer.Capacity;
            if (MsiGetProductInfo(Package.ProductCode, "PackageName", buffer, ref length) != 0)
                return Package.FileName;
            string name = buffer.ToString();
            if (name.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0 ||
                !name.EndsWith(".msi", StringComparison.OrdinalIgnoreCase))
                return Package.FileName;
            return name;
        }

        internal static int Install(bool repair, string log, string installDir, bool desktop)
        {
            var name = SourceName(repair);
            var dir = Path.Combine(Path.GetTempPath(), "XingXu-Setup-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(dir);
            var msi = Path.Combine(dir, name);
            try
            {
                using (var input = typeof(App).Assembly.GetManifestResourceStream("XingXu-Rust.msi"))
                using (var output = new FileStream(msi, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                    input.CopyTo(output);
                var args = "/i \"" + msi + "\" /qb /norestart /L*v \"" + log + "\"";
                if (repair) args += " REINSTALL=ALL REINSTALLMODE=vomus";
                else {
                    if (installDir.Length < 4 || !Char.IsLetter(installDir[0]) || installDir[1] != ':' ||
                        (installDir[2] != '\\' && installDir[2] != '/') || installDir.IndexOf('"') >= 0)
                        throw new IOException("请选择磁盘中的完整安装文件夹。");
                    string target = Path.GetFullPath(installDir).TrimEnd(Path.DirectorySeparatorChar);
                    if (target.Length <= 2) throw new IOException("请选择磁盘中的安装子文件夹。");
                    args += " INSTALLDIR=\"" + target + "\" ADDLOCAL=" + (desktop ? "Main,DesktopShortcut" : "Main");
                    if (!desktop) args += " REMOVE=DesktopShortcut";
                }
                var start = new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, "msiexec.exe"), args);
                start.UseShellExecute = false;
                using (var process = Process.Start(start)) { process.WaitForExit(); return process.ExitCode; }
            }
            finally
            {
                try { File.Delete(msi); Directory.Delete(dir); } catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
        }
    }

    sealed class SetupForm : StarForm
    {
        readonly Label status = new Label();
        readonly Button primary, secondary, close, browse;
        readonly TextBox location = new TextBox();
        readonly CheckBox desktopLink = new CheckBox();
        bool busy;

        internal SetupForm() : base(448, 398)
        {
            Text = "星叙 Rust 安装程序";
            AutoScaleMode = AutoScaleMode.None;
            Add("close", "", R(405, 12, 30, 30), Close);
            status.Bounds = Rectangle.Round(R(16, 137, 416, 48));
            status.TextAlign = ContentAlignment.MiddleCenter;
            status.BackColor = Color.Transparent;
            status.ForeColor = C.Ink2;
            Controls.Add(status);
            bool desktop;
            location.Text = App.InitialDirectory(out desktop);
            location.AccessibleName = "安装位置";
            location.Bounds = Rectangle.Round(R(34, 197, 287, 28));
            Controls.Add(location);
            browse = MakeButton(332, 82);
            browse.Bounds = Rectangle.Round(R(332, 193, 82, 30));
            browse.Text = "浏览…";
            browse.Click += delegate {
                using (var picker = new FolderBrowserDialog()) {
                    picker.Description = "选择安装位置，将在其中创建 XingXu-Rust 文件夹";
                    if (Directory.Exists(location.Text)) picker.SelectedPath = location.Text;
                    if (picker.ShowDialog(this) != DialogResult.OK) return;
                    var path = picker.SelectedPath.TrimEnd('\\');
                    location.Text = String.Equals(Path.GetFileName(path), "XingXu-Rust", StringComparison.OrdinalIgnoreCase)
                        ? picker.SelectedPath : Path.Combine(picker.SelectedPath, "XingXu-Rust");
                }
            };
            desktopLink.Text = "创建桌面快捷方式";
            desktopLink.FlatStyle = FlatStyle.System;
            desktopLink.Checked = desktop;
            desktopLink.BackColor = Color.Transparent;
            desktopLink.Bounds = Rectangle.Round(R(34, 232, 262, 28));
            Controls.Add(desktopLink);
            primary = MakeButton(46, 138);
            secondary = MakeButton(194, 112);
            close = MakeButton(316, 84);
            close.Text = "关闭";
            close.Click += delegate { Close(); };
            secondary.Text = "修复安装";
            secondary.Click += delegate { BeginInstall(true); };
            primary.Click += delegate {
                string exe = App.InstalledExe();
                if (App.Installed && exe != null) {
                    if (WebView2.Installed()) OpenApp(exe);
                    else BeginInstall(false, exe);
                }
                else BeginInstall(App.Installed);
            };
            AcceptButton = primary;
            CancelButton = close;
            ShowActions(null);
        }

        Button MakeButton(int x, int width)
        {
            var button = new Button();
            button.Bounds = Rectangle.Round(R(x, 282, width, 38));
            button.UseVisualStyleBackColor = true;
            Controls.Add(button);
            return button;
        }

        void ShowActions(string message)
        {
            bool installed = App.Installed;
            bool canOpen = installed && App.InstalledExe() != null;
            primary.Text = canOpen ? "打开星叙" : installed ? "修复安装" : "安装星叙";
            secondary.Visible = canOpen;
            location.Visible = browse.Visible = desktopLink.Visible = !installed;
            location.Enabled = browse.Enabled = desktopLink.Enabled = true;
            primary.Enabled = secondary.Enabled = close.Enabled = true;
            primary.Left = canOpen ? P(46) : P(104);
            close.Left = canOpen ? P(316) : P(260);
            string runtime = WebView2.Installed() ? "已检测到 WebView2，将使用现有版本。"
                : WebView2.Offline ? "缺少 WebView2，将从本安装包自动安装。"
                : "缺少 WebView2，将从微软自动下载并安装。";
            status.Text = message ?? (canOpen ? "当前版本已安装，可以打开星叙控制中心。"
                : installed ? "已找到安装记录，点击修复可恢复程序文件。" : "将为当前 Windows 用户安装星叙。") + Environment.NewLine + runtime;
        }

        void OpenApp(string path)
        {
            try
            {
                Process.Start(new ProcessStartInfo(path) { WorkingDirectory = Path.GetDirectoryName(path), UseShellExecute = false });
                Close();
            }
            catch (Exception e) { MessageBox.Show(this, e.Message, "无法打开星叙", MessageBoxButtons.OK, MessageBoxIcon.Error); }
        }

        void BeginInstall(bool repair, string openAfter = null)
        {
            if (busy) return;
            busy = true;
            primary.Enabled = secondary.Enabled = close.Enabled = location.Enabled = browse.Enabled = desktopLink.Enabled = false;
            status.Text = "正在检测 WebView2 运行时…";
            var log = Path.Combine(Path.GetTempPath(), "XingXu-Setup-" + Guid.NewGuid().ToString("N") + ".log");
            var worker = new BackgroundWorker { WorkerReportsProgress = true };
            worker.ProgressChanged += delegate(object sender, ProgressChangedEventArgs args) {
                status.Text = (string)args.UserState;
            };
            string target = location.Text.Trim();
            bool desktop = desktopLink.Checked;
            worker.DoWork += delegate(object sender, DoWorkEventArgs args) {
                WebView2.Ensure(delegate(string step) { worker.ReportProgress(0, step); });
                if (openAfter != null) return;
                worker.ReportProgress(0, repair ? "正在修复星叙…" : "正在安装星叙…");
                args.Result = App.Install(repair, log, target, desktop);
            };
            worker.RunWorkerCompleted += delegate(object sender, RunWorkerCompletedEventArgs args) {
                busy = false;
                worker.Dispose();
                if (args.Error == null)
                {
                    if (openAfter != null) { ShowActions(null); OpenApp(openAfter); return; }
                    int code = (int)args.Result;
                    if (code == 0 && App.InstalledExe() != null)
                    {
                        ShowActions(repair ? "修复完成，可以打开星叙控制中心。" : "安装完成，可以打开星叙控制中心。");
                        return;
                    }
                    if (code == 3010 || code == 1641) { ShowActions("Windows 提示需重启电脑才能完成安装。"); return; }
                    if (code == 1602) { ShowActions("已取消安装。"); return; }
                    string error = code == 0 ? "无法定位已安装的程序。" : new Win32Exception(code).Message + " (" + code + ")";
                    ShowFailure(error, log);
                }
                else ShowFailure(args.Error.Message, log);
            };
            worker.RunWorkerAsync();
        }

        void ShowFailure(string reason, string log)
        {
            ShowActions("安装未完成。");
            MessageBox.Show(this, reason + (File.Exists(log) ? "\n\n安装日志\n" + log : ""),
                "星叙安装未完成", MessageBoxButtons.OK, MessageBoxIcon.Error);
        }

        protected override void OnFormClosing(FormClosingEventArgs e)
        {
            if (busy && e.CloseReason == CloseReason.UserClosing) e.Cancel = true;
            base.OnFormClosing(e);
        }

        protected override void Draw(Graphics g) { Header(g); Footer(g, 347); }
    }

    static class Program
    {
        [STAThread]
        static void Main()
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Application.Run(new SetupForm());
        }
    }
}
