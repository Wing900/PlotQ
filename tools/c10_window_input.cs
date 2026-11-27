// Win32-only acceptance helper. No hooks, drivers or system setting changes.
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class C10Input {
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X,Y; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left,Top,Right,Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT {
        public int dx,dy; public uint mouseData,dwFlags,time; public UIntPtr extra;
    }
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT {
        public ushort vk,scan; public uint flags,time; public UIntPtr extra;
    }
    [StructLayout(LayoutKind.Explicit)] struct UNION {
        [FieldOffset(0)] public MOUSEINPUT mouse;
        [FieldOffset(0)] public KEYBDINPUT key;
    }
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public UNION data; }
    [StructLayout(LayoutKind.Sequential)] struct MONITORINFO {
        public int size; public RECT monitor,work; public uint flags;
    }
    [StructLayout(LayoutKind.Sequential)] struct GUIINFO {
        public int size; public uint flags;
        public IntPtr active,focus,capture,menuOwner,moveSize,caret; public RECT caretRect;
    }
    public class MonitorData {
        public long Handle; public int Left,Top,Right,Bottom; public uint DpiX,DpiY;
    }
    delegate bool MonitorCallback(IntPtr monitor,IntPtr dc,ref RECT rect,IntPtr data);
    [DllImport("user32.dll",SetLastError=true)] static extern uint SendInput(uint count,INPUT[] data,int size);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT p);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h,ref POINT p);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h,uint flags);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out RECT r);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out RECT r);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr SetCapture(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ReleaseCapture();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint from,uint to,bool attach);
    [DllImport("user32.dll")] static extern bool BringWindowToTop(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int command);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint msg,IntPtr w,IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc,IntPtr rect,MonitorCallback callback,IntPtr data);
    [DllImport("user32.dll")] static extern bool GetMonitorInfo(IntPtr h,ref MONITORINFO info);
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread,ref GUIINFO info);
    [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr h,int kind,out uint x,out uint y);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr CreateWindowEx(uint ex,string cls,string title,uint style,int x,int y,int w,int h,IntPtr parent,IntPtr menu,IntPtr instance,IntPtr param);
    [DllImport("user32.dll")] public static extern bool DestroyWindow(IntPtr h);

    static void Send(INPUT input) {
        if (SendInput(1,new INPUT[]{input},Marshal.SizeOf(typeof(INPUT))) != 1)
            throw new Win32Exception(Marshal.GetLastWin32Error(),"SendInput failed");
    }
    public static void Button(bool down) {
        INPUT i=new INPUT(); i.data.mouse.dwFlags=down?2u:4u; Send(i);
    }
    public static void Key(ushort vk) {
        INPUT i=new INPUT(); i.type=1; i.data.key.vk=vk; Send(i);
        i.data.key.flags=2; Send(i);
    }
    public static void Wheel(int delta) {
        INPUT i=new INPUT(); i.data.mouse.dwFlags=0x800;
        i.data.mouse.mouseData=unchecked((uint)delta); Send(i);
    }
    public static POINT Cursor() { POINT p; if (!GetCursorPos(out p)) throw new Exception("GetCursorPos failed"); return p; }
    public static POINT Origin(IntPtr h) { POINT p=new POINT(); if (!ClientToScreen(h,ref p)) throw new Exception("ClientToScreen failed"); return p; }
    public static RECT Client(IntPtr h) { RECT r; if (!GetClientRect(h,out r)) throw new Exception("GetClientRect failed"); return r; }
    public static RECT Bounds(IntPtr h) { RECT r; if (!GetWindowRect(h,out r)) throw new Exception("GetWindowRect failed"); return r; }
    public static void Guard(IntPtr h,uint expected,bool foreground) {
        uint pid; GetWindowThreadProcessId(h,out pid);
        if (!IsWindow(h)||pid!=expected) throw new Exception("Test HWND no longer belongs to target PID");
        if (foreground&&GetForegroundWindow()!=h) throw new Exception("Test HWND lost foreground; refusing input");
    }
    public static void GuardPointer(IntPtr h,uint expected) {
        Guard(h,expected,true);
        if (GetAncestor(WindowFromPoint(Cursor()),2)!=h)
            throw new Exception("Pointer is not over test HWND; refusing input");
    }
    public static void Activate(IntPtr h,uint expected) {
        Guard(h,expected,false);
        uint pid; uint foregroundThread=GetWindowThreadProcessId(GetForegroundWindow(),out pid);
        uint caller=GetCurrentThreadId();
        bool attached=foregroundThread!=0 && foregroundThread!=caller && AttachThreadInput(caller,foregroundThread,true);
        try { ShowWindow(h,9); BringWindowToTop(h); SetForegroundWindow(h); }
        finally { if (attached) AttachThreadInput(caller,foregroundThread,false); }
    }
    public static IntPtr Capture(IntPtr h) {
        uint pid; uint thread=GetWindowThreadProcessId(h,out pid);
        GUIINFO info=new GUIINFO(); info.size=Marshal.SizeOf(typeof(GUIINFO));
        if (!GetGUIThreadInfo(thread,ref info)) throw new Exception("GetGUIThreadInfo failed");
        return info.capture;
    }
    public static IntPtr FocusHelper() {
        IntPtr h=CreateWindowEx(0,"STATIC","GX acceptance focus helper",0x10CF0000,30,30,200,100,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero,IntPtr.Zero);
        if (h==IntPtr.Zero) throw new Exception("Focus helper creation failed");
        return h;
    }
    public static MonitorData[] Monitors() {
        List<MonitorData> list=new List<MonitorData>();
        MonitorCallback cb=delegate(IntPtr h,IntPtr dc,ref RECT rect,IntPtr data) {
            MONITORINFO info=new MONITORINFO(); info.size=Marshal.SizeOf(typeof(MONITORINFO));
            if (!GetMonitorInfo(h,ref info)) return false;
            uint x=0,y=0;
            try { if (GetDpiForMonitor(h,0,out x,out y)!=0) {x=0;y=0;} } catch (EntryPointNotFoundException) { }
            list.Add(new MonitorData {Handle=h.ToInt64(),Left=info.work.Left,Top=info.work.Top,Right=info.work.Right,Bottom=info.work.Bottom,DpiX=x,DpiY=y});
            return true;
        };
        if (!EnumDisplayMonitors(IntPtr.Zero,IntPtr.Zero,cb,IntPtr.Zero)) throw new Exception("Monitor enumeration failed");
        return list.ToArray();
    }
}
