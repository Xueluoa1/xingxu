param([int]$AppId,[Parameter(Mandatory)][string]$File,[switch]$WaitOnly,[switch]$SaveAs)
$ErrorActionPreference='Stop'
$filePath=if($SaveAs){[IO.Path]::GetFullPath($File)}else{(Resolve-Path -LiteralPath $File).Path}
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class FixtureFileDialog {
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string cls,string title);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint pid);
    [DllImport("user32")] static extern IntPtr GetDlgItem(IntPtr hwnd,int id);
    [DllImport("user32")] static extern int GetDlgCtrlID(IntPtr hwnd);
    [DllImport("user32")] static extern IntPtr GetParent(IntPtr hwnd);
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd,StringBuilder value,int n);
    delegate bool EnumChild(IntPtr hwnd,IntPtr arg);
    [DllImport("user32")] static extern bool EnumChildWindows(IntPtr hwnd,EnumChild callback,IntPtr arg);
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr hwnd,uint message,IntPtr w,string text,uint flags,uint timeout,out IntPtr result);
    [DllImport("user32")] static extern bool PostMessage(IntPtr hwnd,uint message,IntPtr w,IntPtr l);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32")] static extern bool IsWindowEnabled(IntPtr hwnd);
    public static void Pick(uint owner,string file,bool waitOnly){
        var dialog=IntPtr.Zero;var controls=new StringBuilder();
        for(int j=0;j<100;j++){
            var h=IntPtr.Zero;
            while((h=FindWindowEx(IntPtr.Zero,h,"#32770",null))!=IntPtr.Zero){
                uint pid;GetWindowThreadProcessId(h,out pid);
                if(pid!=owner||!IsWindowVisible(h)||!IsWindowEnabled(h))continue;
                dialog=h;
                if(waitOnly)return;
                var combo=GetDlgItem(h,0x47c);
                var edit=GetDlgItem(h,0x480);
                if(combo!=IntPtr.Zero){
                    var box=FindWindowEx(combo,IntPtr.Zero,"ComboBox",null);
                    if(box!=IntPtr.Zero)combo=box;
                    var child=FindWindowEx(combo,IntPtr.Zero,"Edit",null);
                    if(child!=IntPtr.Zero)edit=child;
                }
                if(edit==IntPtr.Zero){
                    controls.Clear();
                    EnumChildWindows(h,delegate(IntPtr child,IntPtr unused){
                        var cls=new StringBuilder(100);GetClassName(child,cls,100);
                        int id=GetDlgCtrlID(child);controls.Append(cls+"#"+id+" ");
                        if(cls.ToString()!="Edit")return true;
                        if(id==1001){edit=child;return false;}
                        for(var p=child;p!=h&&p!=IntPtr.Zero;p=GetParent(p)){
                            if(GetDlgCtrlID(p)==0x47c||GetDlgCtrlID(p)==0x480){edit=child;return false;}
                        }
                        return true;
                    },IntPtr.Zero);
                }
                if(edit==IntPtr.Zero||!IsWindowVisible(edit)){Thread.Sleep(100);continue;}
                Thread.Sleep(300);
                IntPtr result;
                if(SendMessageTimeout(edit,12,IntPtr.Zero,file,2,2500,out result)==IntPtr.Zero)continue;
                Thread.Sleep(200);
                var accept=GetDlgItem(h,1);
                if(accept==IntPtr.Zero||!IsWindowEnabled(accept))continue;
                PostMessage(accept,0xF5,IntPtr.Zero,IntPtr.Zero);
                for(int n=0;n<25;n++){
                    Thread.Sleep(80);
                    if(!IsWindowVisible(h))return;
                }
            }
            Thread.Sleep(100);
        }
        if(dialog!=IntPtr.Zero)PostMessage(dialog,0x10,IntPtr.Zero,IntPtr.Zero);
        throw new Exception("File picker "+dialog+" controls: "+controls);
    }
}
'@
[FixtureFileDialog]::Pick($AppId,$filePath,[bool]$WaitOnly)
