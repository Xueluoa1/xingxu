param([int]$AppId, [ValidateSet('Tray','Island','Hit','Hidden','Visible','Controller','Owner','CCOpen','CCClosed')]$Action, [string]$Item, [int]$X, [int]$Y)
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Threading;
using System.Runtime.InteropServices;
public static class IslandWindow {
    public static string MenuStatus = "没有发现菜单窗口";
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X,Y; }
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int Left,Top,Right,Bottom; }
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr last,string cls,string title);
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder text,int n);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
    [DllImport("user32")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32")] public static extern bool PostMessage(IntPtr h,int m,int w,int l);
    [DllImport("user32")] static extern IntPtr SendMessage(IntPtr h,int m,int w,int l);
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern int GetMenuString(IntPtr m,int pos,StringBuilder text,int n,uint flags);
    [DllImport("user32")] static extern int GetMenuItemCount(IntPtr m);
    [DllImport("user32")] static extern bool GetMenuItemRect(IntPtr owner,IntPtr menu,uint pos,out Rect rect);
    [DllImport("user32")] static extern void mouse_event(uint flags,uint dx,uint dy,uint data,UIntPtr extra);
    [DllImport("user32")] static extern bool ClientToScreen(IntPtr h,ref Point p);
    [DllImport("user32")] static extern bool GetCursorPos(out Point p);
    [DllImport("user32")] static extern bool SetCursorPos(int x,int y);
    [DllImport("user32")] static extern IntPtr WindowFromPoint(Point p);
    [DllImport("user32")] static extern IntPtr GetAncestor(IntPtr h,uint flag);
    [DllImport("user32")] static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint flags);
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern IntPtr CreateWindowEx(int ex,string cls,string title,uint style,int x,int y,int w,int height,IntPtr parent,IntPtr menu,IntPtr instance,IntPtr param);
    [DllImport("user32")] static extern bool DestroyWindow(IntPtr h);
    [DllImport("user32")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
    public static string Title(IntPtr h){var b=new StringBuilder(260);GetWindowText(h,b,b.Capacity);return b.ToString();}
    public static uint Owner(IntPtr h){uint id;GetWindowThreadProcessId(h,out id);return id;}
    public static IntPtr Find(int pid,string cls,string title){
        var h=IntPtr.Zero;
        while((h=FindWindowEx(IntPtr.Zero,h,cls,null))!=IntPtr.Zero){
            if(pid!=0 && Owner(h)!=pid)continue;
            if(String.IsNullOrEmpty(title) || (title=="controller"?Title(h).StartsWith("星叙 Rust "):Title(h)==title))return h;
        }
        return IntPtr.Zero;
    }
    public static bool Select(IntPtr popup,string label){
        MenuStatus="菜单没有此项";
        var menu=SendMessage(popup,0x1e1,0,0);
        for(int i=0;i<GetMenuItemCount(menu);i++){
            var s=new StringBuilder(128);GetMenuString(menu,i,s,s.Capacity,0x400);
            if(s.ToString()!=label)continue;
            Rect r;if(!GetMenuItemRect(IntPtr.Zero,menu,(uint)i,out r)){MenuStatus="无法读取菜单边界";return false;}
            Point old;GetCursorPos(out old);
            try {
                var p=new Point{X=(r.Left+r.Right)/2,Y=(r.Top+r.Bottom)/2};
                if(!SetCursorPos(p.X,p.Y)){MenuStatus="Windows 不允许移动测试指针";return false;}
                Point actual;GetCursorPos(out actual);
                if(actual.X<r.Left || actual.X>=r.Right || actual.Y<r.Top || actual.Y>=r.Bottom || WindowFromPoint(actual)!=popup){
                    MenuStatus="菜单被遮挡或指针已移开";return false;
                }
                MenuStatus="点击后菜单仍打开";
                mouse_event(2,0,0,0,UIntPtr.Zero);mouse_event(4,0,0,0,UIntPtr.Zero);
                for(int n=0;n<60 && IsWindowVisible(popup);n++)Thread.Sleep(20);
                return !IsWindowVisible(popup);
            } finally {
                Point current;GetCursorPos(out current);
                if(current.X>=r.Left&&current.X<r.Right&&current.Y>=r.Top&&current.Y<r.Bottom)SetCursorPos(old.X,old.Y);
            }
        }
        return false;
    }
    public static void Hit(IntPtr island,int x,int y,bool pass){
        var p=new Point{X=x,Y=y};ClientToScreen(island,ref p);
        Point original;GetCursorPos(out original);
        var button=CreateWindowEx(0x08000088,"BUTTON","星叙点击验收",0x90000003u,p.X-10,p.Y-10,24,24,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero);
        if(button==IntPtr.Zero)throw new Exception("无法创建测试按钮");
        try {
            SetWindowPos(button,island,p.X-10,p.Y-10,24,24,0x10);
            SetCursorPos(p.X,p.Y);Thread.Sleep(280);
            var hit=WindowFromPoint(p);var root=GetAncestor(hit,2);
            if(pass){
                if(hit!=button)throw new Exception("穿透时下方按钮未命中 "+Title(root));
                SendMessage(hit,0x201,1,0x000a000a);SendMessage(hit,0x202,0,0x000a000a);
                if(SendMessage(hit,0xf0,0,0).ToInt32()!=1)throw new Exception("下方按钮未收到点击");
            }else if(root!=island)throw new Exception("恢复后未命中灵动岛 "+Title(root));
        } finally {DestroyWindow(button);SetCursorPos(original.X,original.Y);}
    }
}
'@
function Select-TestMenu {
    $end=[DateTime]::UtcNow.AddSeconds(8)
    do {
        $popup=[IslandWindow]::Find($AppId,'#32768',$null)
        if($popup -ne [IntPtr]::Zero -and [IslandWindow]::Select($popup,$Item)){return}
        Start-Sleep -Milliseconds 50
    }while([DateTime]::UtcNow -lt $end)
    throw "$Item 菜单实测失败：$([IslandWindow]::MenuStatus)"
}
[void][IslandWindow]::SetThreadDpiAwarenessContext([IntPtr](-4))
if($Action -eq 'Owner'){[IslandWindow]::Owner([IslandWindow]::Find(0,'XingXu.Rust.Window',$Item));return}
if($AppId -le 0){throw '需要测试进程 ID'}
$controller=[IslandWindow]::Find($AppId,'XingXu.Rust.Window','controller')
if($controller -eq [IntPtr]::Zero){throw '测试控制器未找到'}
$island=[IslandWindow]::Find($AppId,'XingXu.Rust.Window','星叙 · 灵动岛')
switch($Action){
    'Tray' {[void][IslandWindow]::PostMessage($controller,0x8015,0,0x205);Select-TestMenu}
    'Island' {Select-TestMenu}
    'Controller' {[IslandWindow]::Title($controller)}
    'CCOpen' {if(![IslandWindow]::IsWindowVisible([IslandWindow]::Find($AppId,'XingXu.Rust.Window','星叙 · 控制中心'))){throw '控制中心未打开'}}
    'CCClosed' {if([IslandWindow]::Find($AppId,'XingXu.Rust.Window','星叙 · 控制中心') -ne [IntPtr]::Zero){throw '控制中心没有收在托盘'}}
    'Hit' {[IslandWindow]::Hit($island,$X,$Y,($Item -eq 'pass'))}
    'Hidden' {if($island -eq [IntPtr]::Zero -or [IslandWindow]::IsWindowVisible($island)){throw '灵动岛没有隐藏'}}
    'Visible' {if(![IslandWindow]::IsWindowVisible($island)){throw '灵动岛没有显示'}}
}
