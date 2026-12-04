# The OS's power and session messages, sent to one running app's hidden
# "HoploDexSystemMessages" window (src-tauri/src/platform/windows.rs) as
# Windows sends them, for e2e/support/systemNotices.ts (#36). A session end
# goes to every top-level window of the app, tao's own hidden one included
# (#349), "HoploDexSystemMessages" last. The app's own window procedures and
# everything after them run as at a real sleep, lock or sign-out; only the
# sender is a stand-in. Nothing is sent to the OS: the computer doesn't
# sleep, lock or sign out.
#
#   system-message.ps1 -ProcessId PID -Notice Suspend      PBT_APMSUSPEND
#   system-message.ps1 -ProcessId PID -Notice Resume       PBT_APMRESUMEAUTOMATIC
#   system-message.ps1 -ProcessId PID -Notice Lock         WTS_SESSION_LOCK
#   system-message.ps1 -ProcessId PID -Notice Unlock       WTS_SESSION_UNLOCK
#   system-message.ps1 -ProcessId PID -Notice EndSession   WM_QUERYENDSESSION, then
#                                                          WM_ENDSESSION, to each window,
#                                                          for a sign-out
param(
    [Parameter(Mandatory)][int]$ProcessId,
    [Parameter(Mandatory)][ValidateSet('Suspend', 'Resume', 'Lock', 'Unlock', 'EndSession')][string]$Notice
)
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class SystemMessage {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr result);

    const uint SMTO_ABORTIFHUNG = 0x0002;

    /// The process's top-level windows, its hidden system-messages window
    /// (never visible) last.
    public static IntPtr[] Windows(uint pid) {
        var others = new List<IntPtr>();
        IntPtr hidden = IntPtr.Zero;
        EnumWindows((h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            var name = new StringBuilder(64);
            GetClassNameW(h, name, name.Capacity);
            if (p == pid) {
                if (name.ToString() == "HoploDexSystemMessages") hidden = h; else others.Add(h);
            }
            return true;
        }, IntPtr.Zero);
        if (hidden == IntPtr.Zero) throw new Exception("no system-messages window for process " + pid);
        others.Add(hidden);
        return others.ToArray();
    }

    /// The hidden window.
    public static IntPtr Window(uint pid) {
        var windows = Windows(pid);
        return windows[windows.Length - 1];
    }

    /// Sends the message and waits for the window procedure, which holds a
    /// suspend up to 2 s and a session end up to 5 s for the app's lock.
    /// Returns what it answered, or null when the send failed or timed out
    /// (a session end can take the window with it).
    public static long? Send(IntPtr window, uint message, long wparam, long lparam) {
        IntPtr result;
        IntPtr sent = SendMessageTimeoutW(window, message, (IntPtr)wparam, (IntPtr)lparam,
            SMTO_ABORTIFHUNG, 15000, out result);
        return sent == IntPtr.Zero ? (long?)null : result.ToInt64();
    }
}
'@

$WM_QUERYENDSESSION = 0x0011
$WM_ENDSESSION = 0x0016
$WM_POWERBROADCAST = 0x0218
$WM_WTSSESSION_CHANGE = 0x02B1
# 0x80000000, which PowerShell would read as a negative Int32.
$ENDSESSION_LOGOFF = [long]2147483648
$sessionId = (Get-Process -Id $ProcessId).SessionId

function Send-Message([uint32]$message, [long]$wparam, [long]$lparam, $expected, [IntPtr]$window = [SystemMessage]::Window($ProcessId)) {
    $answer = [SystemMessage]::Send($window, $message, $wparam, $lparam)
    if ($null -ne $expected -and $answer -ne $expected) {
        throw "message 0x$('{0:X}' -f $message) was answered $answer, not $expected"
    }
}

switch ($Notice) {
    # TRUE, as an application that lets the sleep go on answers.
    'Suspend' { Send-Message $WM_POWERBROADCAST 0x4 0 1 }
    'Resume' { Send-Message $WM_POWERBROADCAST 0x12 0 1 }
    'Lock' { Send-Message $WM_WTSSESSION_CHANGE 0x7 $sessionId 0 }
    'Unlock' { Send-Message $WM_WTSSESSION_CHANGE 0x8 $sessionId 0 }
    'EndSession' {
        # As Windows does: every window is asked first, and the hidden one
        # lets it through; then each is told it ends. The hidden window
        # answers by closing and exiting, so no answer is expected. Its
        # windows are listed once, before the session end can take any away.
        $windows = [SystemMessage]::Windows($ProcessId)
        foreach ($window in $windows) {
            $expected = if ($window -eq $windows[-1]) { 1 } else { $null }
            Send-Message $WM_QUERYENDSESSION 0 $ENDSESSION_LOGOFF $expected $window
        }
        foreach ($window in $windows) { Send-Message $WM_ENDSESSION 1 $ENDSESSION_LOGOFF $null $window }
    }
}
