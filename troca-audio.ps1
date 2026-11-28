# Troca a saida de audio quando o headset MCHOSE V9 PRO liga ou desliga.
# Escuta (somente leitura) o canal HID COL05 do receptor USB:
#   55-65-00     headset desligado
#   55-11-01     headset ligado
#   55-65-xx>0   headset ligado
# Uso: sem parametros fica rodando; -Listar mostra as saidas ativas e sai.
param([switch]$Listar)

# ---- Preferencias (parte do nome que aparece no menu de som) ----
$Headset = 'MCHOSE V9 PRO'
$Reservas = @('Echo Dot', 'VG34WQML5A')   # ordem de preferencia com o headset desligado
$Receptor = 'HID\VID_291D&PID_385D&MI_00&COL05*'
$LogFile = Join-Path $PSScriptRoot 'troca-audio.log'

Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

[StructLayout(LayoutKind.Sequential)] public struct PropKey { public Guid fmtid; public int pid; }
[StructLayout(LayoutKind.Sequential)] public struct PropVar { public ushort vt, r1, r2, r3; public IntPtr p, p2; }

[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator {
  [PreserveSig] int EnumAudioEndpoints(int flow, int mask, out IMMDeviceCollection list);
  [PreserveSig] int GetDefaultAudioEndpoint(int flow, int role, out IMMDevice dev);
}
[ComImport, Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceCollection {
  [PreserveSig] int GetCount(out int count);
  [PreserveSig] int Item(int index, out IMMDevice dev);
}
[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice {
  [PreserveSig] int Activate(ref Guid iid, int ctx, IntPtr args, out IntPtr obj);
  [PreserveSig] int OpenPropertyStore(int access, out IPropertyStore store);
  [PreserveSig] int GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
}
[ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IPropertyStore {
  [PreserveSig] int GetCount(out int count);
  [PreserveSig] int GetAt(int index, out PropKey key);
  [PreserveSig] int GetValue(ref PropKey key, out PropVar value);
}
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumeratorClass {}

// Interface nao documentada do Windows, usada por trocadores de audio para definir o padrao.
[ComImport, Guid("F8679F50-850A-41CF-9C72-430F290290C8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IPolicyConfig {
  void m1(); void m2(); void m3(); void m4(); void m5(); void m6(); void m7(); void m8(); void m9(); void m10();
  [PreserveSig] int SetDefaultEndpoint([MarshalAs(UnmanagedType.LPWStr)] string id, int role);
}
[ComImport, Guid("870AF99C-171D-4F9E-AF0D-E63DF40C2BC9")] class PolicyConfigClass {}

public class AudioDev { public string Id; public string Name; }

public static class Audio {
  [DllImport("ole32.dll")] static extern int PropVariantClear(ref PropVar v);

  static AudioDev Describe(IMMDevice d) {
    AudioDev r = new AudioDev();
    d.GetId(out r.Id);
    IPropertyStore s;
    Marshal.ThrowExceptionForHR(d.OpenPropertyStore(0, out s));
    PropKey k = new PropKey { fmtid = new Guid("a45c254e-df1c-4efd-8020-67d146a850e0"), pid = 14 };
    PropVar v;
    Marshal.ThrowExceptionForHR(s.GetValue(ref k, out v));
    r.Name = v.vt == 31 ? Marshal.PtrToStringUni(v.p) : "";
    PropVariantClear(ref v);
    return r;
  }
  public static AudioDev[] ActiveOutputs() {
    IMMDeviceEnumerator e = (IMMDeviceEnumerator)new MMDeviceEnumeratorClass();
    IMMDeviceCollection c;
    Marshal.ThrowExceptionForHR(e.EnumAudioEndpoints(0, 1, out c));
    int n; c.GetCount(out n);
    List<AudioDev> list = new List<AudioDev>();
    for (int i = 0; i < n; i++) { IMMDevice d; c.Item(i, out d); list.Add(Describe(d)); }
    return list.ToArray();
  }
  public static AudioDev DefaultOutput() {
    IMMDeviceEnumerator e = (IMMDeviceEnumerator)new MMDeviceEnumeratorClass();
    IMMDevice d;
    return e.GetDefaultAudioEndpoint(0, 1, out d) == 0 ? Describe(d) : null;
  }
  public static void SetDefault(string id) {
    IPolicyConfig p = (IPolicyConfig)new PolicyConfigClass();
    for (int role = 0; role < 3; role++) Marshal.ThrowExceptionForHR(p.SetDefaultEndpoint(id, role));
  }
}

public static class HidFile {
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
  public static extern SafeFileHandle CreateFile(string n, uint access, uint share, IntPtr sa, uint disp, uint flags, IntPtr t);
}
'@

function Write-Log([string]$Text) {
    if ((Test-Path $LogFile) -and (Get-Item $LogFile).Length -gt 200KB) { Remove-Item $LogFile }
    Add-Content -Path $LogFile -Value "$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') $Text"
}

function Find-Output([string]$Name) {
    [Audio]::ActiveOutputs() | Where-Object { $_.Name -like "*$Name*" } | Select-Object -First 1
}

function Set-HeadsetState([bool]$On) {
    $current = [Audio]::DefaultOutput()
    if ($On) {
        $target = Find-Output $Headset
    } else {
        # So troca se o som estiver no headset; uma escolha manual por outra saida e respeitada.
        if ($current -and $current.Name -notlike "*$Headset*") { Write-Log "desligado; saida ja e $($current.Name)"; return }
        $target = $null
        foreach ($name in $Reservas) { $target = Find-Output $name; if ($target) { break } }
    }
    if (-not $target) { Write-Log "nenhuma saida disponivel para trocar (ligado=$On)"; return }
    [Audio]::SetDefault($target.Id)
    Write-Log "ligado=$On -> $($target.Name)"
}

if ($Listar) {
    [Audio]::ActiveOutputs() | ForEach-Object { "ativa: $($_.Name)" }
    "padrao: $(([Audio]::DefaultOutput()).Name)"
    return
}

$created = $false
$mutex = New-Object Threading.Mutex($true, 'Local\TrocaAudioHeadset', [ref]$created)
if (-not $created) { return }

Write-Log 'iniciado'
$state = $null
while ($true) {
    $stream = $null
    try {
        $dev = Get-PnpDevice -PresentOnly -Class HIDClass -ErrorAction Stop | Where-Object InstanceId -like $Receptor | Select-Object -First 1
        if ($dev) {
            $path = '\\?\' + $dev.InstanceId.Replace('\', '#') + '#{4d1e55b2-f16f-11cf-88cb-001111000030}'
            $handle = [HidFile]::CreateFile($path, [uint32]2147483648, 3, [IntPtr]::Zero, 3, [uint32]1073741824, [IntPtr]::Zero)
            if ($handle.IsInvalid) { throw "nao abriu o receptor" }
            $stream = New-Object IO.FileStream($handle, [IO.FileAccess]::Read, 64, $true)
            $buffer = New-Object byte[] 64
            Write-Log 'escutando o receptor'
            while ($true) {
                $n = $stream.ReadAsync($buffer, 0, 64).GetAwaiter().GetResult()
                if ($n -lt 3 -or $buffer[0] -ne 0x55) { continue }
                Write-Log "sinal $([BitConverter]::ToString($buffer, 0, 4))"
                $new = $null
                if ($buffer[1] -eq 0x65) { $new = $buffer[2] -ne 0 }
                elseif ($buffer[1] -eq 0x11 -and $buffer[2] -eq 1) { $new = $true }
                if ($null -ne $new -and $new -ne $state) {
                    $state = $new
                    # Da um instante para o Windows e o receptor estabilizarem.
                    Start-Sleep -Milliseconds 500
                    try { Set-HeadsetState $new } catch { Write-Log "erro ao trocar: $($_.Exception.Message)" }
                }
            }
        }
    } catch {
        Write-Log "receptor indisponivel: $($_.Exception.Message)"
        $state = $null
    } finally {
        if ($stream) { $stream.Dispose() }
    }
    Start-Sleep -Seconds 5
}
