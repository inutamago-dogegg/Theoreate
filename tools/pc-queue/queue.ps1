# このPCのビルドと窓の試験を通す、ただ一つの入口。使い方は README.md。
$ErrorActionPreference = 'Stop'
$TIMEOUT = 240; $ORPHAN = 241; $REFUSED = 242; $FULL = 243
$utf8 = New-Object Text.UTF8Encoding $false
$dir = Join-Path $PSScriptRoot 'state'
$space = Split-Path $PSScriptRoot # theo-work。控えの数と大きさは space.ps1 が見る
. (Join-Path $PSScriptRoot 'space.ps1')

# 画面でなければ UTF-8 で書く。コマンドの標準出力には何も混ぜない。
function Write-Line([string]$text, [switch]$out) {
    if ($out) { $to = [Console]::Out; $raw = [Console]::IsOutputRedirected }
    else { $to = [Console]::Error; $raw = [Console]::IsErrorRedirected }
    if (-not $raw) { $to.WriteLine($text); return }
    $s = if ($out) { [Console]::OpenStandardOutput() } else { [Console]::OpenStandardError() }
    $b = $utf8.GetBytes($text + "`n")
    $s.Write($b, 0, $b.Length); $s.Flush()
}
function Stop-Refused([string]$text) { Write-Line "[queue] $text"; exit $REFUSED }

# 判断と書き込みの間だけ持つ。落ちれば OS が放す。
function Use-Gate([scriptblock]$work) {
    while ($true) {
        try { $gate = [IO.File]::Open((Join-Path $dir 'gate'), 'OpenOrCreate', 'ReadWrite', 'None'); break }
        catch [IO.IOException] { Start-Sleep -Milliseconds 50 }
    }
    try { & $work } finally { $gate.Dispose() }
}
# 控えを移す、減らすのは一度に一つの仕事だけ。順番の入口はふさがない。
function Use-Space([scriptblock]$work) {
    while ($true) {
        try { $lock = [IO.File]::Open((Join-Path $dir 'space'), 'OpenOrCreate', 'ReadWrite', 'None'); break }
        catch [IO.IOException] { Start-Sleep -Milliseconds 200 }
    }
    try { & $work } finally { $lock.Dispose() }
}
# 自分のほかに動いている仕事。
function Get-Running { @(Use-Gate { Read-Tickets } | Where-Object { $_.slot -and $_.id -ne $me.id }) }
# 札は持ち主のプロセスが開いている間だけ存在する。消せた札は、停電などで残った物。
function Read-Tickets {
    foreach ($f in [IO.Directory]::GetFiles($dir, '*.json')) {
        try { [IO.File]::Delete($f); continue } catch [IO.IOException], [UnauthorizedAccessException] { }
        try {
            $s = [IO.File]::Open($f, 'Open', 'Read', 'ReadWrite, Delete')
            $r = New-Object IO.StreamReader $s, $utf8
            try { $t = $r.ReadToEnd() | ConvertFrom-Json } finally { $r.Dispose() }
            if ($t) { $t }
        }
        catch [IO.IOException], [UnauthorizedAccessException] { }
    }
}
function Get-Age([long]$ticks) { ([DateTime]::UtcNow.Ticks - $ticks) / [double][TimeSpan]::TicksPerMinute }
function Format-Ticket($t) {
    $text = '{0} {1} {2:0.0}分' -f $t.tool, $t.kind, (Get-Age $(if ($t.slot) { $t.started } else { $t.created }))
    if ($t.slot) { $text += '(上限{0}分)' -f $t.minutes }
    "$text  $($t.folder)  $($t.command)"
}
function Get-Label([string]$slot) { if ($slot -eq 'window') { '窓' } else { "枠$slot" } }

$first = 'Theopuzzle', 'Theocore'
$rest = 'Theorenone', 'Theorenderer', 'Theotale'
# Theopuzzle と Theocore は区別せず来た順。ほかは $rest の順。
function Select-Waiting($all, [string]$kind, $order) {
    @($all | Where-Object { -not $_.slot -and $_.kind -eq $kind -and $order -contains $_.tool } |
            Sort-Object { if ($first -contains $_.tool) { -1 } else { [array]::IndexOf($order, $_.tool) } }, { [long]$_.created }, id)
}
# 空いた枠に入る札を決める。誰が計算しても同じ答えになる。
function Get-Plan($all) {
    $used = @($all | ForEach-Object { $_.slot })
    $plan = @{}
    if ($used -notcontains 'window') {
        $w = @(Select-Waiting $all 'window' ($first + $rest))
        if ($w.Count) { $plan['window'] = $w[0].id }
    }
    $own = @(Select-Waiting $all 'build' $first)
    $other = @(Select-Waiting $all 'build' $rest)
    $i = 0; $j = 0
    if ($used -notcontains '1' -and $own.Count) { $plan['1'] = $own[$i++].id }
    if ($used -notcontains '2') {
        if ($other.Count) { $plan['2'] = $other[$j++].id }
        elseif ($own.Count -gt $i) { $plan['2'] = $own[$i++].id }
    }
    if ($used -notcontains '1' -and -not $plan['1'] -and $other.Count -gt $j) { $plan['1'] = $other[$j].id }
    $plan
}

# -File 経由の -- は param では受け取れないため、自分で読む。
$tools = $first + $rest
$Tool = ''; $Kind = 'build'; $Minutes = 0.0; $Status = $false; $Command = @()
for ($i = 0; $i -lt $args.Count; $i++) {
    $a = [string]$args[$i]
    if ($a -eq '-Status') { $Status = $true }
    elseif ($a -in '-Tool', '-Kind', '-Minutes') {
        $v = [string]$args[++$i]
        if ($a -eq '-Tool') { $Tool = $tools | Where-Object { $_ -eq $v }; if (-not $Tool) { Stop-Refused "-Tool は $($tools -join '、') のどれかです" } }
        elseif ($a -eq '-Kind') { $Kind = 'build', 'window' | Where-Object { $_ -eq $v }; if (-not $Kind) { Stop-Refused '-Kind は build か window です' } }
        elseif (-not [double]::TryParse($v, 'Float', [cultureinfo]::InvariantCulture, [ref]$Minutes) -or -not ($Minutes -gt 0 -and $Minutes -le 240)) { Stop-Refused '-Minutes は 240 までの分です' }
    }
    elseif ($a -ne '--' -and $a.StartsWith('-')) { Stop-Refused "知らない指定です: $a" }
    else {
        if ($a -eq '--') { $i++ }
        $Command = @($args | Select-Object -Skip $i | ForEach-Object { [string]$_ })
        break
    }
}
[void][IO.Directory]::CreateDirectory($dir)
if ($Status) {
    $all = @(Use-Gate { Read-Tickets })
    Write-Line '動いているもの' -out
    foreach ($s in '1', '2', 'window') {
        $t = $all | Where-Object { $_.slot -eq $s } | Select-Object -First 1
        Write-Line ("  {0}  {1}" -f (Get-Label $s), $(if ($t) { Format-Ticket $t } else { '空き' })) -out
    }
    Write-Line '待っているもの(次に入る順)' -out
    $w = @(Select-Waiting $all 'build' ($first + $rest)) + @(Select-Waiting $all 'window' ($first + $rest))
    if ($w.Count) { $w | ForEach-Object { Write-Line "  $(Format-Ticket $_)" -out } } else { Write-Line '  なし' -out }
    exit 0
}

if (-not $Minutes) { $Minutes = if ($Kind -eq 'window') { 30 } else { 40 } }
if (-not $Tool) { Stop-Refused '-Tool を指定してください' }
if (-not $Command) { Stop-Refused '-- の後に実行するものを指定してください' }
$env:PCQUEUE_INSIDE | Where-Object { $_ } | ForEach-Object {
    Stop-Refused '順番を持っている処理の中から、もう一度順番を取ることはできません(自分を待って止まるため)'
}
$own = @($Command | Select-Object -Skip 1)
$name = [IO.Path]::GetFileNameWithoutExtension($Command[0])
if ($Kind -eq 'build' -and $name -eq 'cargo') {
    for ($i = 0; $i -lt $own.Count -and $own[$i] -ne '--'; $i++) {
        if ($own[$i] -match '^(-j|--jobs)$') { $i++; $head = ''; $jobs = $own[$i] }
        elseif ($own[$i] -match '^(-j=?|--jobs=)(.+)$') { $head = $Matches[1]; $jobs = $Matches[2] }
        else { continue }
        if ($jobs -notmatch '^\d{1,4}$' -or [int]$jobs -lt 1) { Stop-Refused '-j は 1 から 3 までです。省けば 3 になります' }
        if ([int]$jobs -gt 3) {
            Write-Line "[queue] -j $jobs を 3 に下げました(本人がPCを使えるように、上限は 3)"
            $own[$i] = $head + '3'
        }
    }
}
# CommandLineToArgvW の規則で囲む。
function Format-Argument([string]$a) {
    if ($a -and $a -notmatch '[\s"]') { return $a }
    '"' + ([regex]::Replace(([regex]::Replace($a, '(\\*)"', '$1$1\"')), '(\\+)$', '$1$1')) + '"'
}
$exe = Get-Command $Command[0] -CommandType Application, ExternalScript -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $exe) { Stop-Refused "見つかりません: $($Command[0])" }
$line = (@($Command[0]) + $own | ForEach-Object { Format-Argument $_ }) -join ' '
$app = $exe.Path
switch ([IO.Path]::GetExtension($app).ToLowerInvariant()) {
    { $_ -in '.cmd', '.bat' } {
        if (@($own | Where-Object { $_ -match '["%\r\n]' }).Count) { Stop-Refused 'cmd の引数に " と % は使えません' }
        $call = (@($app) + $own | ForEach-Object { '"' + $_ + '"' }) -join ' '
        $app = $env:ComSpec
        $run = "`"$app`" /d /s /v:off /c `"$call`""
    }
    '.ps1' {
        $run = (@('powershell.exe', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $app) + $own |
                ForEach-Object { Format-Argument $_ }) -join ' '
        $app = Join-Path $PSHOME 'powershell.exe'
    }
    default { $run = (@($app) + $own | ForEach-Object { Format-Argument $_ }) -join ' ' }
}

Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;
public sealed class QueueJob : IDisposable {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Startup {
        public int cb; public string a, desktop, title; public int x, y, w, h, cw, ch, fill, flags;
        public short show, cb2; public IntPtr r2, input, output, error;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Info { public IntPtr process, thread; public int pid, tid; }
    [StructLayout(LayoutKind.Sequential)]
    struct Limits {
        public long processTime, jobTime; public uint flags; public UIntPtr min, max; public uint active;
        public UIntPtr affinity; public uint priority, scheduling;
        public ulong r0, r1, r2, w0, w1, w2; public UIntPtr m0, m1, m2, m3;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Accounting { public long a, b, c, d; public uint faults, total, active, terminated; }
    const string K = "kernel32.dll";
    [DllImport(K, CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateJobObject(IntPtr a, string n);
    [DllImport(K, SetLastError = true)] static extern bool SetInformationJobObject(IntPtr j, int c, ref Limits l, int n);
    [DllImport(K, SetLastError = true)] static extern bool QueryInformationJobObject(IntPtr j, int c, out Accounting a, int n, IntPtr r);
    [DllImport(K, SetLastError = true)] static extern bool AssignProcessToJobObject(IntPtr j, IntPtr p);
    [DllImport(K, SetLastError = true)] static extern bool TerminateJobObject(IntPtr j, uint code);
    [DllImport(K, SetLastError = true)] static extern bool TerminateProcess(IntPtr p, uint code);
    [DllImport(K, CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CreateProcess(string app, System.Text.StringBuilder line, IntPtr pa, IntPtr ta, bool inherit, uint flags, IntPtr env, string dir, ref Startup s, out Info i);
    [DllImport(K, SetLastError = true)] static extern uint ResumeThread(IntPtr t);
    [DllImport(K, SetLastError = true)] static extern uint WaitForSingleObject(IntPtr h, uint ms);
    [DllImport(K, SetLastError = true)] static extern bool GetExitCodeProcess(IntPtr p, out uint code);
    [DllImport(K)] static extern bool CloseHandle(IntPtr h);
    [DllImport(K)] static extern IntPtr GetStdHandle(int n);
    [DllImport(K)] static extern IntPtr GetCurrentProcess();
    [DllImport(K, SetLastError = true)]
    static extern bool DuplicateHandle(IntPtr sp, IntPtr h, IntPtr tp, out IntPtr copy, uint access, bool inherit, uint options);
    IntPtr job, process;
    static Exception Last() { return new Win32Exception(Marshal.GetLastWin32Error()); }
    static IntPtr Std(int n) {
        IntPtr h = GetStdHandle(n), copy;
        if (h == IntPtr.Zero || h == new IntPtr(-1)) return IntPtr.Zero;
        return DuplicateHandle(GetCurrentProcess(), h, GetCurrentProcess(), out copy, 0, true, 2) ? copy : IntPtr.Zero;
    }
    // 止めたまま作り、組に入れてから動かす。このプロセスが消えると、組の子孫も OS が終わらせる。
    public QueueJob(string app, string line, string dir) {
        job = CreateJobObject(IntPtr.Zero, null);
        if (job == IntPtr.Zero) throw Last();
        var l = new Limits();
        // 呼び出した側が低い優先度でも、普通の優先度で動かす。低いと、本人のアプリやCodexに負けて進まない。
        l.flags = 0x2000u | 0x20u;
        l.priority = 0x20;
        if (!SetInformationJobObject(job, 9, ref l, Marshal.SizeOf(typeof(Limits)))) throw Last();
        var s = new Startup();
        s.cb = Marshal.SizeOf(typeof(Startup));
        s.flags = 0x100;
        s.input = Std(-10); s.output = Std(-11); s.error = Std(-12);
        Info i;
        bool ok = CreateProcess(app, new System.Text.StringBuilder(line), IntPtr.Zero, IntPtr.Zero, true, 0x4, IntPtr.Zero, dir, ref s, out i);
        var failure = ok ? null : Last();
        foreach (var h in new[] { s.input, s.output, s.error }) if (h != IntPtr.Zero) CloseHandle(h);
        if (failure != null) throw failure;
        process = i.process;
        if (!AssignProcessToJobObject(job, process)) {
            failure = Last();
            TerminateProcess(process, 1);
            throw failure;
        }
        ResumeThread(i.thread);
        CloseHandle(i.thread);
    }
    public bool Wait(uint ms) { return WaitForSingleObject(process, ms) == 0; }
    public int Code { get { uint c; if (!GetExitCodeProcess(process, out c)) throw Last(); return unchecked((int)c); } }
    // 残った子孫を終わらせ、いなくなるまで待つ。
    public bool Finish() {
        TerminateJobObject(job, 1);
        for (int n = 0; n < 200; n++) {
            Accounting a;
            if (QueryInformationJobObject(job, 1, out a, Marshal.SizeOf(typeof(Accounting)), IntPtr.Zero) && a.active == 0) return true;
            Thread.Sleep(50);
        }
        return false;
    }
    public void Dispose() { CloseHandle(process); CloseHandle(job); }
}
'@

# 呼び出した側が先に消えたら、待つのも動かすのもやめる。
$parent = $null
$self = Get-CimInstance Win32_Process -Filter "ProcessId=$PID"
$p = Get-Process -Id $self.ParentProcessId -ErrorAction SilentlyContinue
try {
    if ($p) { [void]$p.Handle; if ($p.StartTime -le (Get-Process -Id $PID).StartTime) { $parent = $p } else { $p = $null } }
}
catch { $p = $true } # 別の権限で動く呼び出し元は見張れない。枠の後始末には影響しない。
if (-not $p) { Write-Line '[queue] 呼び出した側がすでに終わっています'; exit $ORPHAN }

$me = [pscustomobject]@{
    id = '{0:D20}-{1}' -f [DateTime]::UtcNow.Ticks, $PID; tool = $Tool; kind = $Kind; minutes = $Minutes
    created = [DateTime]::UtcNow.Ticks; started = 0; slot = ''; folder = (Get-Location).ProviderPath; command = $line; target = [string]$env:CARGO_TARGET_DIR
}
function Write-Ticket {
    $b = $utf8.GetBytes(($me | ConvertTo-Json -Compress))
    $ticket.SetLength(0); $ticket.Write($b, 0, $b.Length); $ticket.Flush()
}
# 終わった仕事を一行ずつ残す。書けなくても、仕事の結果は変えない。
function Write-Record {
    try {
        $end = [DateTime]::UtcNow
        $from = if ($me.started) { [long]$me.started } else { $end.Ticks }
        $row = @($end.ToLocalTime().ToString('yyyy-MM-dd HH:mm:ss'), $me.tool, $me.kind, $me.slot,
            [int](($from - $me.created) / [TimeSpan]::TicksPerSecond), [int](($end.Ticks - $from) / [TimeSpan]::TicksPerSecond),
            $code, $me.folder, $me.command) | ForEach-Object { ([string]$_) -replace '\s+', ' ' }
        Use-Gate { [IO.File]::AppendAllText((Join-Path $PSScriptRoot 'runs.tsv'), ($row -join "`t") + "`n", $utf8) }
    }
    catch { Write-Line "[queue] 記録を残せません: $($_.Exception.Message)" }
}
$ticket = $null; $job = $null; $code = $REFUSED
try {
    Use-Gate {
        # DeleteOnClose: 正常に終わっても落ちても、札は OS が消す。
        $script:ticket = [IO.FileStream]::new((Join-Path $dir "$($me.id).json"), [IO.FileMode]::CreateNew, [IO.FileAccess]::ReadWrite, [IO.FileShare]::Read, 4096, [IO.FileOptions]::DeleteOnClose)
        Write-Ticket
    }
    $shown = ''; $quiet = [Diagnostics.Stopwatch]::StartNew()
    while (-not $me.slot) {
        if ($parent -and $parent.HasExited) { $code = $ORPHAN; return }
        $all = @(Use-Gate {
                $all = @(Read-Tickets)
                $plan = Get-Plan $all
                foreach ($s in $plan.Keys) { if ($plan[$s] -eq $me.id) { $me.slot = $s; $me.started = [DateTime]::UtcNow.Ticks } }
                if ($me.slot) { Write-Ticket }
                $all
            })
        if ($me.slot) { break }
        $busy = @($all | Where-Object { $_.slot -and ($_.kind -eq $Kind) } | Sort-Object slot)
        $ahead = @($all | Where-Object { -not $_.slot -and $_.kind -eq $Kind -and $_.id -ne $me.id }).Count
        $key = ($busy.id -join ',') + "/$ahead"
        if ($key -ne $shown -or $quiet.Elapsed.TotalMinutes -ge 5) {
            Write-Line "[queue] 順番を待っています(ほかに待っているもの $ahead 件)"
            foreach ($t in $busy) { Write-Line "[queue]   $(Get-Label $t.slot)  $(Format-Ticket $t)" }
            $shown = $key; $quiet.Restart()
        }
        Start-Sleep -Milliseconds 1000
    }
    if ($Kind -eq 'build') {
        $here = Get-WorkFolder $space $me
        if (-not $STOP_FOLDERS) { $many = Get-FolderNotice $space $Tool; if ($many) { Write-Line "[queue] $many" } }
        $problem = Use-Space {
            if ($here) { Move-Copy $space $here (Get-Running) | ForEach-Object { Write-Line "[queue] $_" } }
            Limit-Copies $space $here (Get-Running) | ForEach-Object { Write-Line "[queue] $_" }
            Get-SpaceProblem $space $Tool
        }
        if ($problem) { Write-Line "[queue] ビルドを始めません。$problem"; $code = $FULL; return }
    }
    # 窓の仕事も、控えを減らしている途中なら終わるまで待つ。この後に減らす仕事からは、この札が見える。
    else { Use-Space { } }
    $env:PCQUEUE_INSIDE = $me.id
    # link.exe が使う mspdbsrv を回ごとに分ける。共有すると、片方の終わりがもう片方を壊す。
    $env:_MSPDBSRV_ENDPOINT_ = $me.id
    if ($Kind -eq 'build') { $env:CARGO_BUILD_JOBS = '3' }
    $job = New-Object QueueJob $app, $run, $me.folder
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        if ($job.Wait(500)) { $code = $job.Code; break }
        if ($parent -and $parent.HasExited) { $code = $ORPHAN; break }
        if ($clock.Elapsed.TotalMinutes -ge $Minutes) {
            Write-Line "[queue] 上限の $Minutes 分を過ぎたので、始めた処理を子孫ごと終わらせました(終了コード $TIMEOUT)"
            $code = $TIMEOUT; break
        }
    }
}
catch { Write-Line "[queue] 実行できません: $($_.Exception.Message)" }
finally {
    if ($job) {
        if (-not $job.Finish()) { Write-Line '[queue] 終わらない子プロセスが残っています' }
        $job.Dispose()
        # 太ったまま次まで置かない。失敗しても仕事の結果は変えない。
        if ($Kind -eq 'build') {
            try { Use-Space { Limit-Copies $space $here (Get-Running) | ForEach-Object { Write-Line "[queue] $_" } } }
            catch { Write-Line "[queue] 控えを減らせません: $($_.Exception.Message)" }
        }
    }
    if ($ticket) { $ticket.Dispose(); Write-Record }
    [Environment]::Exit($code)
}
