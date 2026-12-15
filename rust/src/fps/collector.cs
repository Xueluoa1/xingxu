// Compiled in the protected staging directory by Windows PowerShell after UAC.
// The host can enable/disable capture. Only Windows supplies the target PID.
using System;
using System.IO;
using System.Diagnostics;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Threading;

public static class XingXuForegroundCollector {
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    static uint Foreground() {
        uint pid = 0;
        IntPtr window = GetForegroundWindow();
        if (window != IntPtr.Zero) GetWindowThreadProcessId(window, out pid);
        return pid;
    }
    static Process Start(string exe, string arguments, bool capture) {
        var info = new ProcessStartInfo(exe, arguments);
        info.UseShellExecute = false;
        info.CreateNoWindow = true;
        info.WorkingDirectory = Environment.SystemDirectory;
        info.RedirectStandardOutput = capture;
        info.EnvironmentVariables["PATH"] = Environment.SystemDirectory;
        return Process.Start(info);
    }
    static void Stop(string exe, string session, Process capture) {
        if (capture == null) return;
        try {
            if (!capture.HasExited) {
                using (var stop = Start(exe, "--session_name " + session + " --terminate_existing_session", false)) {
                    if (!stop.WaitForExit(2500)) stop.Kill();
                }
                if (!capture.WaitForExit(800)) capture.Kill();
            }
        } finally { capture.Dispose(); }
    }
    sealed class Slot {
        public uint pid;
        public Process held, capture;
        public string session = "XingXuFPS-" + Guid.NewGuid().ToString("N");
        public void Clear(string exe) {
            try { Stop(exe, session, capture); }
            finally {
                capture = null; pid = 0;
                if (held != null) held.Dispose();
                held = null;
            }
        }
        public void Set(string exe, uint target, int slot, StreamWriter writer, volatileState state) {
            if (target == pid && capture != null && !capture.HasExited && !held.HasExited) return;
            Clear(exe);
            // The owner can retain a previously selected process. New captures are
            // accepted only for the OS foreground window and a held process handle.
            if (target == 0 || target != Foreground() || target > Int32.MaxValue) return;
            try {
                held = Process.GetProcessById((int)target);
                var handle = held.Handle;
                if (held.HasExited || target != Foreground()) { Clear(exe); return; }
            } catch (ArgumentException) { Clear(exe); return; }
              catch (InvalidOperationException) { Clear(exe); return; }
              catch (System.ComponentModel.Win32Exception) { Clear(exe); return; }
            string args = "--output_stdout --no_console_stats --no_track_gpu --no_track_input --exclude_dropped --qpc_time_ms --terminate_on_proc_exit --session_name " + session + " --process_id " + target;
            capture = Start(exe, args, true);
            string prefix = slot + "|" + target + "|";
            capture.OutputDataReceived += delegate(object sender, DataReceivedEventArgs e) {
                if (e.Data == null || e.Data.Length > 8192) return;
                try { lock(writer) writer.WriteLine(prefix + e.Data); }
                catch(IOException) { state.disconnected = true; }
                catch(ObjectDisposedException) { state.disconnected = true; }
            };
            capture.BeginOutputReadLine();
            pid = target;
        }
    }
    public static void Run(TcpClient owner, string exe) {
        var stream = owner.GetStream();
        var writer = new StreamWriter(stream, new System.Text.UTF8Encoding(false));
        writer.NewLine = "\n";
        writer.AutoFlush = true;
        writer.WriteLine("READY");
        var reader = new BinaryReader(stream);
        Slot[] slots = {new Slot(), new Slot()};
        uint[] targets = {0,0};
        volatileState state = new volatileState();
        try {
            while (!state.disconnected) {
                if (owner.Client.Poll(250000, SelectMode.SelectRead)) {
                    int command = stream.ReadByte();
                    if (command == 0) {targets[0] = 0; targets[1] = 0;}
                    else if (command == 1) {
                        targets[0] = reader.ReadUInt32(); targets[1] = reader.ReadUInt32();
                    } else break;
                }
                for (int slot=0;slot<slots.Length;slot++) slots[slot].Set(exe, targets[slot], slot, writer, state);
            }
        } catch (EndOfStreamException) {
            // The owner closed the socket during a target update.
        } finally {
            try { slots[0].Clear(exe); } finally { slots[1].Clear(exe); }
        }
    }
    private sealed class volatileState { public volatile bool disconnected; }
}
