param([int]$AppId,[ValidateSet('desk','deskTop')][string]$Role,[int]$X,[int]$Y,[string]$Text,[switch]$DoubleClick,[switch]$ContextMenu)
$ErrorActionPreference='Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Threading;
public class TodoInput {
    [StructLayout(LayoutKind.Sequential)] struct Point {public int x,y;}
    [StructLayout(LayoutKind.Sequential)] struct Rect {public int x,y,right,bottom;}
    // SendInput uses the size of the largest union member, even for keyboard events.
    [StructLayout(LayoutKind.Explicit,Size=40)] struct Input {
        [FieldOffset(0)] public uint type; [FieldOffset(8)] public ushort key;
        [FieldOffset(10)] public ushort scan; [FieldOffset(12)] public uint flags;
    }
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string cls,string name);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
    [DllImport("user32")] static extern IntPtr GetAncestor(IntPtr h,uint kind);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr h,out Rect rect);
    [DllImport("user32")] static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint flags);
    [DllImport("user32")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32")] static extern bool GetCursorPos(out Point p);
    [DllImport("user32")] static extern bool SetCursorPos(int x,int y);
    [DllImport("user32")] static extern IntPtr WindowFromPoint(Point p);
    [DllImport("user32")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32")] static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);
    [DllImport("user32")] static extern uint SendInput(uint n,Input[] data,int size);
    static void Key(IntPtr win,ushort key,ushort unit,uint flags) {
        if(GetForegroundWindow()!=win)throw new Exception("The test widget does not own keyboard focus.");
        var pair=new[]{new Input{type=1,key=key,scan=unit,flags=flags},new Input{type=1,key=key,scan=unit,flags=flags|2}};
        if(SendInput(2,pair,40)!=2)throw new Exception("SendInput failed");
    }
    public static void Run(uint pid,string title,int x,int y,string text,bool twice,bool contextMenu) {
        SetThreadDpiAwarenessContext(new IntPtr(-4));
        IntPtr h=IntPtr.Zero;uint owner;
        while((h=FindWindowEx(IntPtr.Zero,h,"XingXu.Rust.Window",title))!=IntPtr.Zero){
            GetWindowThreadProcessId(h,out owner);if(owner==pid)break;
        }
        if(h==IntPtr.Zero)throw new Exception("Test widget window not found");
        Point old;GetCursorPos(out old);Rect bounds;GetWindowRect(h,out bounds);
        var target=new Point{x=bounds.x+x,y=bounds.y+y};
        try {
            // Expose only the isolated fixture. SWP_NOACTIVATE leaves focus where the user had it.
            SetWindowPos(h,new IntPtr(-1),0,0,0,0,0x13);
            SetCursorPos(target.x,target.y);
            for(int i=0;i<50&&GetAncestor(WindowFromPoint(target),2)!=h;i++){
                SetWindowPos(h,new IntPtr(-1),0,0,0,0,0x13);
                Thread.Sleep(40);
            }
            for(int click=0;click<(twice?2:1);click++){
                // Activation can return the desktop fixture behind the live desktop before the second click.
                if(click>0 && GetAncestor(WindowFromPoint(target),2)!=h)
                    SetWindowPos(h,new IntPtr(-1),0,0,0,0,0x13);
                Point p;GetCursorPos(out p);
                if(p.x!=target.x||p.y!=target.y)throw new Exception("Pointer moved during input check");
                if(GetAncestor(WindowFromPoint(p),2)!=h)throw new Exception("Another window covers click "+(click+1)+" of the isolated widget");
                mouse_event(contextMenu?8u:2u,0,0,0,UIntPtr.Zero);mouse_event(contextMenu?16u:4u,0,0,0,UIntPtr.Zero);
                Thread.Sleep(55);
            }
            if(contextMenu)return;
            for(int i=0;i<40&&GetForegroundWindow()!=h;i++)Thread.Sleep(40);
            foreach(char c in text)Key(h,0,c,4);
            Key(h,13,0,0);
        } finally {
            if(title.EndsWith("\u684c\u9762\u63d2\u4ef6"))SetWindowPos(h,new IntPtr(1),0,0,0,0,0x13);
            Point last;GetCursorPos(out last);
            if(last.x==target.x&&last.y==target.y)SetCursorPos(old.x,old.y);
        }
    }
}
'@
$suffix=if($Role -eq 'desk'){[string][char]0x684c+[char]0x9762}else{[string][char]0x7f6e+[char]0x9876}
$title=[string][char]0x661f+[char]0x53d9+' '+[char]0xb7+' '+$suffix+[char]0x63d2+[char]0x4ef6
[TodoInput]::Run($AppId,$title,$X,$Y,$Text,[bool]$DoubleClick,[bool]$ContextMenu)
