// Load the shipping EXE under .NET Framework, not a second copy of its source.
// Only detection and process launch are substituted for the missing-runtime scenarios.
using System;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;

class WebView2Probe
{
    static Type runtime;
    const BindingFlags Flags = BindingFlags.NonPublic | BindingFlags.Static;
    static object Call(string name, params object[] args)
    {
        try { return runtime.GetMethod(name, Flags).Invoke(null, args); }
        catch (TargetInvocationException e) { throw e.InnerException; }
    }
    static void Require(bool ok, string message)
    {
        if (!ok) throw new Exception(message);
    }
    static void Reject(Action f, string token)
    {
        try { f(); } catch (Exception e) {
            if (e.Message.Contains(token)) return;
            throw;
        }
        throw new Exception("Expected failure: " + token);
    }

    static void Main(string[] args)
    {
        string file = Path.GetFullPath(args[0]);
        bool offline = args[1] == "offline";
        var assembly = Assembly.LoadFile(file);
        runtime = assembly.GetType("XingXu.WebView2", true);
        Require((bool)runtime.GetProperty("Offline", Flags).GetValue(null, null) == offline, "wrong edition");
        const string embedded = "MicrosoftEdgeWebView2RuntimeInstallerX64.exe";
        Require((Array.IndexOf(assembly.GetManifestResourceNames(), embedded) >= 0) == offline, "unexpected runtime payload");
        foreach (string v in new string[]{null,"","0.0.0.0","1.2","0.0.0","invalid","-1.0.0.1","3.0.a.0"})
            Require(!(bool)Call("ValidVersion", v), "accepted invalid pv: "+v);
        foreach (var v in new[]{"0.0.0.1","158.0.4370.61"})
            Require((bool)Call("ValidVersion", v), "rejected valid pv: "+v);

        var originalProxy = WebRequest.DefaultWebProxy;
        WebRequest.DefaultWebProxy = new WebProxy("http://127.0.0.1:1");
        int steps = 0;
        Action<string> status = s=>{ Console.WriteLine(s); steps++; };
        // Never call the production launcher on machines without an installed runtime.
        Require((bool)Call("Installed"), "Run the existing-installation probe on a machine with WebView2");
        Call("Ensure", new Action<string>(s=>{status(s);if(steps>1)throw new Exception("present runtime not skipped");}));
        Require(steps == 1, "no detection");
        Console.WriteLine("Existing runtime: skipped");

        Func<bool> missing = ()=>false;
        Func<string,int> never = p=>{throw new Exception("unexpected launch");};
        if (!offline) {
            Reject(()=>Call("EnsureCore",missing,never,status),"离线安装包");
            Console.WriteLine("Blocked download: halted and suggested offline package");
            WebRequest.DefaultWebProxy = originalProxy;
        }
        // Offline extraction keeps the deliberately unusable proxy throughout.
        string payload = null;
        int launches = 0;
        bool ready = false;
        Func<bool> detected = ()=>ready;
        Func<string,int> record = p=>{
            launches++; payload = p;
            var f = new FileInfo(p);
            Require(f.Exists && (offline ? f.Length > 100000000 : f.Length < 16777216),"incorrect payload");
            using (var sha = SHA256.Create())
            using (var stream = File.OpenRead(p)) {
                string hash = BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "");
                Console.WriteLine("Verified {0}, {1} bytes, SHA256 {2}", f.Name, f.Length, hash);
                if (offline) Require(hash == args[3], "offline hash mismatch");
            }
            ready = true;
            return 0;
        };
        Call("EnsureCore", detected, record, status);
        Require(launches == 1 && ready && !File.Exists(payload) && !Directory.Exists(Path.GetDirectoryName(payload)), "launch or cleanup failed");
        Call("EnsureCore",detected,never,status);
        Require(launches==1,"unexpected repeat");

        Func<string,int> fail = p=>{payload=p;return 1603;};
        Reject(()=>Call("EnsureCore",missing,fail,status),"0x00000643");
        Require(!File.Exists(payload), "payload remained after failure");
        Func<string,int> noInstall = p=>0;
        Reject(()=>Call("EnsureCore",missing,noInstall,status),"仍未检测到");
        Func<string,int> reboot = p=>3010;
        Reject(()=>Call("EnsureCore",missing,reboot,status),"重启");
        using (var bad = File.OpenRead(file))
            Reject(()=>Call("Verify",bad),offline?"校验失败":"签名无效");

        using (var src = assembly.GetManifestResourceStream("XingXu-Rust.msi"))
        using (var target = File.Open(args[2], FileMode.CreateNew, FileAccess.Write))
            src.CopyTo(target);
        Console.WriteLine("PASS {0}: pv, present, missing (simulated detection and launch), real payload, failure, post-check, reboot, invalid file, cleanup, MSI",args[1]);
    }
}
