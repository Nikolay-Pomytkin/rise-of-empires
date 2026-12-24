# try-windows.ps1 <package.zip> <out folder> <part,...>: behaves like a player with the Windows package. The game's programs can't reach the network.
param([string]$Zip, [string]$Out, [string]$Parts = "facts,menu,match,broken,twice,small,user", [int]$Minutes = 5)
$ErrorActionPreference = 'Continue'; $here = $PSScriptRoot
New-Item -ItemType Directory -Force $Out | Out-Null; $Out = (Resolve-Path $Out).Path; $Zip = (Resolve-Path $Zip).Path
Add-Type -Path "$here/Hands.cs" -ReferencedAssemblies System.Drawing.Common, System.Drawing.Primitives, System.Collections, System.Runtime, System.Runtime.InteropServices, System.Diagnostics.Process, System.Threading.Thread, System.ComponentModel.Primitives, Microsoft.Win32.Primitives, System.Private.Windows.GdiPlus -ErrorAction SilentlyContinue
if (-not ('Hands' -as [type])) { Add-Type -Path "$here/Hands.cs" -ReferencedAssemblies System.Drawing.Common, System.Drawing.Primitives, System.Collections, System.Runtime.InteropServices, System.Threading.Thread }
[Hands]::SetProcessDPIAware() | Out-Null
function Say($t) { $l = "[$((Get-Date).ToString('HH:mm:ss'))] $t"; Write-Host $l; Add-Content "$Out/report.txt" $l -Encoding utf8 }
Say (Get-CimInstance Win32_OperatingSystem | ForEach-Object { "$($_.Caption) $($_.Version)" }); Say "screen: $([Hands]::Screen(1920, 1080))"

$games = "C:\Spiele für Jürgen\Äpfel & Birnen (2)"; $alone = "C:\Spiele für Jürgen\Nur das Programm"; $dir = "$games\Rise of Empires"; $exe = "$dir\Rise of Empires.exe"
New-Item -ItemType Directory -Force $games, $alone | Out-Null
# As the Explorer's "Extract All" does it, which is what most players use.
$t = Get-Date; $shell = New-Object -ComObject Shell.Application; $shell.Namespace($games).CopyHere($shell.Namespace($Zip).Items(), 0x14)
Say "unpacked by the Explorer in $([int]((Get-Date) - $t).TotalSeconds) s: $((Get-ChildItem $games -Recurse -File | Measure-Object Length -Sum | ForEach-Object { "$($_.Count) files, $([int]($_.Sum/1MB)) MB" })), zip $([int]((Get-Item $Zip).Length/1MB)) MB, longest path $((Get-ChildItem $games -Recurse -File | ForEach-Object { $_.FullName.Length } | Measure-Object -Maximum).Maximum)"
Copy-Item $exe "$alone\Rise of Empires.exe"

# No network for it: a rule for each place it runs from, and the server's name leads nowhere. First see that such a rule holds.
Set-NetFirewallProfile -All -Enabled True -DefaultOutboundAction Allow; Copy-Item C:\Windows\System32\curl.exe "$games\probe.exe"
foreach ($p in $exe, "$alone\Rise of Empires.exe", "$games\probe.exe") { New-NetFirewallRule -DisplayName "off $p" -Direction Outbound -Program $p -Action Block | Out-Null }
Add-Content C:\Windows\System32\drivers\etc\hosts "`n127.0.0.1 server.rise-of-empires.com`n127.0.0.1 rise-of-empires.com"; ipconfig /flushdns | Out-Null
& "$games\probe.exe" -s -m 8 -o NUL https://example.com; if ($LASTEXITCODE -eq 0) { Say "THE NETWORK IS NOT BLOCKED, so nothing is started"; exit 1 }; Say "the network is blocked for the game (a probe got error $LASTEXITCODE)"

$roaming = [Environment]::GetFolderPath('ApplicationData'); $local = [Environment]::GetFolderPath('LocalApplicationData')
function Settings($s) { New-Item -ItemType Directory -Force "$roaming\rise-rts" | Out-Null; [IO.File]::WriteAllText("$roaming\rise-rts\settings.ron", $s) }
function Forget { Remove-Item -Recurse -Force "$roaming\rise-rts", "$local\rise-rts" -ErrorAction SilentlyContinue }
function Begin($name, $program = $exe, $env = @{}) { foreach ($k in $env.Keys) { [Environment]::SetEnvironmentVariable($k, $env[$k]) }
  $p = Start-Process -FilePath $program -WorkingDirectory C:\Windows -PassThru -RedirectStandardOutput "$Out/$name.out.log" -RedirectStandardError "$Out/$name.log"; $null = $p.Handle
  foreach ($k in $env.Keys) { [Environment]::SetEnvironmentVariable($k, $null) }; $p }
function Of($p) { [Hands]::All() | Where-Object { $_.Split('|')[1] -eq "$($p.Id)" } }
function Window($p, $seconds = 40) { $until = (Get-Date).AddSeconds($seconds); while ((Get-Date) -lt $until -and -not $p.HasExited) { $w = Of $p | Where-Object { $_.Split('|')[3] -eq 'Rise of Empires' -and $_.Split('|')[2] -ne '#32770' } | Select-Object -First 1; if ($w) { return [IntPtr][long]$w.Split('|')[0] }; Start-Sleep -Milliseconds 100 }; return [IntPtr]::Zero }
function Shot($name) { [Hands]::Shot("$Out\$name.png", 1) }
function Memory($p) { $p.Refresh(); "in use $([int]($p.WorkingSet64/1MB)) MB, at most $([int]($p.PeakWorkingSet64/1MB)) MB, its own $([int]($p.PrivateMemorySize64/1MB)) MB, $($p.Threads.Count) threads, $([int]$p.TotalProcessorTime.TotalSeconds) s of processor" }
function Finish($p, $name) { $t = Get-Date; $w = Window $p 1; if ($w -ne [IntPtr]::Zero) { [Hands]::Close($w) }; if ($p.WaitForExit(20000)) { Say "${name}: closed by the window's cross in $([math]::Round(((Get-Date) - $t).TotalSeconds, 1)) s, code $($p.ExitCode)" } else { Say "${name}: STILL RUNNING 20 s after the cross; killed"; $p.Kill() } }
function Problems($name) { Get-Content "$Out/$name.log", "$Out/$name.out.log" -Encoding utf8 -ErrorAction SilentlyContinue | ForEach-Object { $_ -replace "`e\[[0-9;]*m", '' } | Where-Object { $_ -match 'WARN|ERROR|panick|rror:' } | ForEach-Object { $_ -replace '^\S+Z\s+', '' } | Group-Object | Sort-Object Count -Descending | Select-Object -First 12 | ForEach-Object { Say "      $($_.Count) x $($_.Name.Substring(0, [Math]::Min(300, $_.Name.Length)))" } }
function Files($root) { Get-ChildItem "$root\rise-rts" -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object { "$($_.FullName) ($($_.Length))" } }

foreach ($part in $Parts.Split(',')) { Say "=== $part"; switch ($part) {
  'facts' {
    $objdump = 'C:\mingw64\bin\objdump.exe'; if (Test-Path $objdump) { Say ("needs: " + ((& $objdump -p $exe | Select-String 'DLL Name: (.*)' | ForEach-Object { $_.Matches[0].Groups[1].Value }) -join ' ')) ; Say ((& $objdump -p $exe | Select-String 'Subsystem' | Select-Object -First 1).Line) }
    Say "icons in the program: $([Hands]::Icons($exe)); version: '$((Get-Item $exe).VersionInfo.FileVersion)'; signed: $((Get-AuthenticodeSignature $exe).Status)"
    Say "C runtime here: $((Get-ChildItem C:\Windows\System32\vcruntime140*.dll | ForEach-Object Name) -join ' ')"
    Say "Vulkan here: $(Test-Path C:\Windows\System32\vulkan-1.dll); graphics: $((Get-CimInstance Win32_VideoController | ForEach-Object Name) -join ', '); sound: $((Get-CimInstance Win32_SoundDevice | ForEach-Object Name) -join ', '), service $((Get-Service Audiosrv).Status)"
  }
  'menu' { Forget; Settings '(share_usage: false)'
    $p = Begin menu; [Hands]::Watch($Out, 'start', 14) | Where-Object { $_ -notmatch 'change 0\.[0-4]' } | ForEach-Object { Say "      $_" }
    $w = Window $p 5; if ($w -eq [IntPtr]::Zero) { Say "NO WINDOW" } else { Say "its windows: $((Of $p) -join '  ')"; Say "drawing on $([Hands]::Client($w))" }; Shot menu; Say (Memory $p)
    Finish $p menu; Problems menu; Say "left behind: $((Files $roaming) + (Files $local) -join ', ')"; Copy-Item "$roaming\rise-rts\settings.ron" "$Out/settings-after-first-start.ron" -ErrorAction SilentlyContinue }
  'match' { Forget; Settings '(share_usage: false, tutorial_offered: true)'
    $p = Begin match; $w = Window $p; Start-Sleep 9; [Hands]::SetForegroundWindow($w) | Out-Null; Shot match-menu; [Hands]::Click($w, 170, 380, $false); foreach ($s in 2, 3, 5, 6) { Start-Sleep $s; Shot "match-load-$s" }
    Say "in the match after 16 s: $(Memory $p)"
    foreach ($m in 1..$Minutes) { foreach ($s in 1..3) { [Hands]::Key(0x27, 800); [Hands]::Key(0x25, 800); [Hands]::Box($w, 420, 180, 860, 480); [Hands]::Click($w, 500 + 60 * $s, 250 + 40 * $s, $true); [Hands]::Wheel(120); [Hands]::Wheel(-120); Start-Sleep 15 }
      if ($p.HasExited) { Say "IT ENDED in minute ${m}: code $($p.ExitCode)"; break }; Shot "match-min-$m"; Say "minute ${m}: $(Memory $p)" }
    [Hands]::Key(0x1B, 60); Start-Sleep 1; Shot match-pause; [Hands]::Click($w, 640, 314, $false); Start-Sleep 2; Shot match-saved
    Say "saves: $((Files $local) -join ', ')"; [Hands]::Click($w, 640, 604, $false); if ($p.WaitForExit(15000)) { Say "match: Exit Game in the pause menu ends it, code $($p.ExitCode)" } else { Shot match-not-gone; Finish $p match }; Problems match; Copy-Item "$roaming\rise-rts\settings.ron" "$Out/settings-after-match.ron" -ErrorAction SilentlyContinue }
  'broken' { Settings '(share_usage: false, tutorial_offered: true)'
    function One($name, $about, $program, $env) { $p = Begin $name $program $env; Start-Sleep 7; Shot $name; $seen = (Of $p) -join '  '
      if ($p.HasExited) { Say "$name ($about): gone, code $('0x{0:X8}' -f $p.ExitCode), windows: '$seen'" } else { Say "$name ($about): still there after 7 s, windows: $seen"; Finish $p $name }; Problems $name }
    One no-graphics 'only Vulkan is asked for, and there is none' $exe @{ WGPU_BACKEND = 'vulkan' }
    One weak-graphics 'only the limits of WebGL2' $exe @{ WGPU_SETTINGS_PRIO = 'webgl2' }
    One no-assets 'the program without its assets folder, as when started inside the zip' "$alone\Rise of Empires.exe" @{}
    # A PC that never had Microsoft's C++ runtime, which is what Windows comes as.
    $away = Get-ChildItem C:\Windows\System32\vcruntime140.dll, C:\Windows\System32\vcruntime140_1.dll -ErrorAction SilentlyContinue
    foreach ($f in $away) { takeown /f $f.FullName | Out-Null; icacls $f.FullName /grant "*S-1-5-32-544:F" | Out-Null; Rename-Item $f.FullName "$($f.Name).away" }
    $path = $env:PATH; $env:PATH = 'C:\Windows\System32;C:\Windows'; try { $p = Begin no-runtime; Start-Sleep 7; Shot no-runtime; Say "no-runtime (Windows as it comes, without Microsoft's C++ runtime): $(if ($p.HasExited) { "gone, code 0x{0:X8}" -f $p.ExitCode } else { 'still there' }), windows: $(([Hands]::All() | Where-Object { $_ -match '#32770|Rise of Empires' }) -join '  ')"; if (-not $p.HasExited) { Finish $p no-runtime } } catch { Say "no-runtime: $_" }; $env:PATH = $path
    foreach ($f in $away) { Rename-Item "$($f.FullName).away" $f.Name } }
  'smoke' { Forget; $t = Get-Date; $env:CI = '1'; $env:PYTHONUTF8 = '1'; python -m pip install -q Pillow; python "$here/try-package.py" $Zip "$Out/smoke" 2>&1 | ForEach-Object { Say "      $_" }; Say "smoke took $([int]((Get-Date) - $t).TotalSeconds) s, code $LASTEXITCODE" }
  'twice' { Settings '(share_usage: false, tutorial_offered: true)'
    $a = Begin first; $null = Window $a; Start-Sleep 5; $b = Begin second; $null = Window $b; Start-Sleep 7; Shot twice; Say "first $(if ($a.HasExited) {'gone'} else {'runs'}), second $(if ($b.HasExited) {'gone'} else {'runs'})"; Finish $a first; Finish $b second; Problems second }
  'small' { Settings '(share_usage: false, tutorial_offered: true)'; Say "screen: $([Hands]::Screen(1366, 768))"
    $p = Begin small; $w = Window $p; Start-Sleep 9; Shot small-menu; $r = New-Object Hands+RECT; [Hands]::GetWindowRect($w, [ref]$r) | Out-Null; Say "on 1366x768 the window reaches from $($r.L),$($r.T) to $($r.R),$($r.B) and draws on $([Hands]::Client($w)); room beside the task bar: $((Add-Type -AssemblyName System.Windows.Forms -PassThru | Out-Null); [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea)"
    [Hands]::Click($w, 170, 380, $false); Start-Sleep 14; Shot small-match; Finish $p small; Say "screen: $([Hands]::Screen(1920, 1080))" }
  'user' { # somebody whose name has such letters
    $name = 'Jürgen Müßig'; $pw = "Ro3!" + [guid]::NewGuid().ToString('N').Substring(0, 12); $secret = ConvertTo-SecureString $pw -AsPlainText -Force; New-LocalUser $name -Password $secret -ErrorAction Stop | Out-Null; Add-LocalGroupMember -SID S-1-5-32-545 -Member $name -ErrorAction SilentlyContinue
    $who = New-Object PSCredential("$env:COMPUTERNAME\$name", $secret); icacls "C:\Spiele für Jürgen" /grant "*S-1-5-32-545:(OI)(CI)RX" /T /Q | Out-Null
    # Its first command makes the profile, and switches the reports off before the game ever runs there.
    Start-Process powershell -Credential $who -LoadUserProfile -WorkingDirectory C:\Windows -Wait -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', "`"`$d = [Environment]::GetFolderPath('ApplicationData') + '\rise-rts'; New-Item -ItemType Directory -Force `$d | Out-Null; [IO.File]::WriteAllText(`$d + '\settings.ron', '(share_usage: false, tutorial_offered: true)')`""
    $home2 = Get-ChildItem C:\Users -Directory | Where-Object Name -like 'J*rgen*' | Select-Object -First 1; Say "home: $($home2.FullName); settings there: $(Test-Path "$($home2.FullName)\AppData\Roaming\rise-rts\settings.ron")"
    if (Test-Path "$($home2.FullName)\AppData\Roaming\rise-rts\settings.ron") { $p = Start-Process $exe -Credential $who -LoadUserProfile -WorkingDirectory C:\Windows -PassThru; $null = $p.Handle; $w = Window $p; Start-Sleep 9; [Hands]::SetForegroundWindow($w) | Out-Null; [Hands]::Click($w, 170, 380, $false); Start-Sleep 14; [Hands]::Key(0x1B, 60); Start-Sleep 1; [Hands]::Click($w, 640, 314, $false); Start-Sleep 2; Shot user-saved
      Finish $p user; Say "left behind: $((Files "$($home2.FullName)\AppData\Roaming") + (Files "$($home2.FullName)\AppData\Local") -join ', ')" } }
} }
Get-ChildItem $Out -Filter 'start-*.jpg' | Select-Object -Skip 40 | Remove-Item
exit 0
