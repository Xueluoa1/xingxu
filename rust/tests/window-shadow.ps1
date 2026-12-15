param([Parameter(Mandatory)][int]$AppProcess)
$ErrorActionPreference='Stop'
Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;
public static class ShadowProbe {
  [StructLayout(LayoutKind.Sequential)] struct Rect { public int left,top,right,bottom; }
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr last,string cls,string title);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out Rect r);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint flags);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h,int state);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr mode);
  [DllImport("dwmapi.dll")] static extern int DwmFlush();
  public static string Run(uint pid) {
    SetThreadDpiAwarenessContext((IntPtr)(-4));
    var h=IntPtr.Zero;
    uint owner;
    do {
      h=FindWindowEx(IntPtr.Zero,h,"XingXu.Rust.Window","星叙 · 控制中心");
      if(h==IntPtr.Zero)throw new Exception("未找到测试控制中心");
      GetWindowThreadProcessId(h,out owner);
    } while (owner!=pid);
    Rect r;if(!GetWindowRect(h,out r))throw new Exception("无法读取窗口边界");
    var result=new System.Collections.Generic.List<string>();
    using(var bg=new Form()){
      bg.FormBorderStyle=FormBorderStyle.None;bg.ShowInTaskbar=false;bg.StartPosition=FormStartPosition.Manual;
      bg.Bounds=Rectangle.FromLTRB(r.left-144,r.top-72,r.right+144,r.bottom+144);
      bg.Show();ShowWindow(bg.Handle,5);
      foreach(int shade in new[]{232,76}){
        bg.BackColor=Color.FromArgb(shade,shade,shade);
        SetWindowPos(bg.Handle,(IntPtr)(-1),r.left-144,r.top-72,r.right-r.left+288,r.bottom-r.top+216,0x50);
        bg.Refresh();Application.DoEvents();Thread.Sleep(300);DwmFlush();
        using(var sample=new Bitmap(1,132)){
          using(var g=Graphics.FromImage(sample)){
            g.CopyFromScreen((r.left+r.right)/2,r.bottom,0,0,sample.Size);
          }
          int baseline=sample.GetPixel(0,2).R;
          if(Math.Abs(sample.GetPixel(0,128).R-baseline)>2 || Math.Abs(baseline-shade)>20)
            throw new Exception(String.Format("测试底色被遮挡 {0}/{1}/{2}",shade,baseline,sample.GetPixel(0,128).R));
          SetWindowPos(h,(IntPtr)(-1),0,0,0,0,0x43);
          Thread.Sleep(350);DwmFlush();
          using(var g=Graphics.FromImage(sample)){g.CopyFromScreen((r.left+r.right)/2,r.bottom,0,0,sample.Size);}
          int near=sample.GetPixel(0,2).R, mid=sample.GetPixel(0,8).R, tail=sample.GetPixel(0,60).R, far=sample.GetPixel(0,128).R;
          if(Math.Abs(far-baseline)>3 || near>=far-2 || mid<=near || mid>tail || tail>far)
            throw new Exception(String.Format("窗口底部投影未呈现渐变，底色 {0}，2/8/60/128 像素为 {1}/{2}/{3}/{4}",shade,near,mid,tail,far));
          result.Add(String.Format("{0}={1}/{2}/{3}/{4}",shade,near,mid,tail,far));
        }
      }
      SetWindowPos(h,(IntPtr)(-2),0,0,0,0,0x13);
    }
    return String.Join(", ",result.ToArray());
  }
}
'@
[ShadowProbe]::Run($AppProcess)
