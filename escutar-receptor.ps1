# Escuta (somente leitura) os canais HID do receptor do headset e registra os relatorios recebidos.
param([int]$Seconds = 90, [string]$Match = 'VID_291D&PID_385D')

Add-Type @'
using System;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
public static class Hid {
  [StructLayout(LayoutKind.Sequential)] public struct CAPS {
    public ushort Usage, UsagePage, InputLen, OutputLen, FeatureLen;
    [MarshalAs(UnmanagedType.ByValArray, SizeConst = 27)] public ushort[] Rest;
  }
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
  public static extern SafeFileHandle CreateFile(string n, uint access, uint share, IntPtr sa, uint disp, uint flags, IntPtr t);
  [DllImport("hid.dll")] public static extern bool HidD_GetPreparsedData(SafeFileHandle h, out IntPtr p);
  [DllImport("hid.dll")] public static extern bool HidD_FreePreparsedData(IntPtr p);
  [DllImport("hid.dll")] public static extern int HidP_GetCaps(IntPtr p, out CAPS c);
}
'@

$devs = Get-PnpDevice -PresentOnly -Class HIDClass | Where-Object InstanceId -like "HID\$Match*" | Sort-Object InstanceId
$channels = foreach ($d in $devs) {
    $path = '\\?\' + $d.InstanceId.Replace('\', '#') + '#{4d1e55b2-f16f-11cf-88cb-001111000030}'
    $col = if ($d.InstanceId -match 'COL\d+') { $matches[0] } else { 'COL?' }
    $caps = New-Object Hid+CAPS
    $q = [Hid]::CreateFile($path, 0, 3, [IntPtr]::Zero, 3, 0, [IntPtr]::Zero)
    if (-not $q.IsInvalid) {
        $pp = [IntPtr]::Zero
        if ([Hid]::HidD_GetPreparsedData($q, [ref]$pp)) {
            [void][Hid]::HidP_GetCaps($pp, [ref]$caps)
            [void][Hid]::HidD_FreePreparsedData($pp)
        }
        $q.Dispose()
    }
    # 0x80000000 = GENERIC_READ, 0x40000000 = FILE_FLAG_OVERLAPPED
    $h = [Hid]::CreateFile($path, [uint32]2147483648, 3, [IntPtr]::Zero, 3, [uint32]1073741824, [IntPtr]::Zero)
    $err = [Runtime.InteropServices.Marshal]::GetLastWin32Error()
    $ok = -not $h.IsInvalid -and $caps.InputLen -gt 0
    Write-Output ('{0} usagePage=0x{1:X4} usage=0x{2:X2} entrada={3} saida={4} feature={5} leitura={6}' -f $col, $caps.UsagePage, $caps.Usage, $caps.InputLen, $caps.OutputLen, $caps.FeatureLen, $(if ($ok) { 'ok' } else { "nao (erro $err)" }))
    if ($ok) {
        $fs = [IO.FileStream]::new($h, [IO.FileAccess]::Read, $caps.InputLen, $true)
        $buf = [byte[]]::new($caps.InputLen)
        [pscustomobject]@{ Col = $col; Stream = $fs; Buffer = $buf; Task = $fs.ReadAsync($buf, 0, $buf.Length) }
    } else { $h.Dispose() }
}
# Linhas de diagnostico saem pelo pipeline junto com os canais; separa os dois.
$channels | Where-Object { $_ -is [string] }
$open = @($channels | Where-Object { $_ -isnot [string] })

Write-Output "Escutando $($open.Count) canais por $Seconds s, inicio $(Get-Date -Format 'HH:mm:ss')"
$clock = [Diagnostics.Stopwatch]::StartNew()
$count = 0
while ($open.Count -and $clock.Elapsed.TotalSeconds -lt $Seconds) {
    $tasks = [Threading.Tasks.Task[]]@($open.Task)
    $i = [Threading.Tasks.Task]::WaitAny($tasks, 250)
    if ($i -lt 0) { continue }
    $c = $open[$i]
    if ($c.Task.IsFaulted) {
        Write-Output "$($c.Col) falhou na leitura: $($c.Task.Exception.InnerException.Message)"
        $open = @($open | Where-Object { $_ -ne $c })
        continue
    }
    $n = $c.Task.Result
    Write-Output ('{0,6:N1}s {1} {2}' -f $clock.Elapsed.TotalSeconds, $c.Col, [BitConverter]::ToString($c.Buffer, 0, $n))
    $count++
    $c.Task = $c.Stream.ReadAsync($c.Buffer, 0, $c.Buffer.Length)
}
Write-Output "Fim. Relatorios recebidos: $count"
foreach ($c in $open) { $c.Stream.Dispose() }
