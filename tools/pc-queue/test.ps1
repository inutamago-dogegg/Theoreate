# queue.ps1 を一時フォルダへ写し、待つだけの軽い処理で確かめる。
param([switch]$Plan) # -Plan: 順番の決め方だけを、何も起動せずに確かめる
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
$script:bad = 0
function Check($label, [bool]$ok, $note = '') {
    Write-Host $(if ($ok) { 'OK' } else { "NG ($note)" }) $label
    if (-not $ok) { $script:bad++ }
}
# 本物の関数だけを取り出す。
$ast = [Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'queue.ps1'), [ref]$null, [ref]$null)
foreach ($n in $ast.FindAll({ param($x) $x -is [Management.Automation.Language.FunctionDefinitionAst] -and $x.Name -in 'Select-Waiting', 'Get-Plan' }, $true)) { . ([scriptblock]::Create($n.Extent.Text)) }
foreach ($n in $ast.EndBlock.Statements | Where-Object { $_.Extent.Text -match '^\$(first|rest) =' }) { . ([scriptblock]::Create($n.Extent.Text)) }
# 「ツールの頭文字と番号、@枠」で札を並べ、入る札を返す。
function Plan([string]$text) {
    $names = @{ p = 'Theopuzzle'; c = 'Theocore'; r = 'Theorenone'; d = 'Theorenderer'; t = 'Theotale' }
    $order = 0
    $all = @($text -split ' ' | Where-Object { $_ } | ForEach-Object {
            $id, $slot = $_ -split '@'
            [pscustomobject]@{ id = $id; tool = $names[$id.TrimStart('w').Substring(0, 1)]; kind = $(if ($id[0] -eq 'w') { 'window' } else { 'build' }); slot = [string]$slot; created = ++$order }
        })
    $plan = Get-Plan $all
    ($plan.Keys | Sort-Object | ForEach-Object { "$($_)=$($plan[$_])" }) -join ' '
}
foreach ($c in @(
        @('', ''), @('p1', '1=p1'), @('r1', '2=r1'), @('p1 c1', '1=p1 2=c1'), @('r1 r2', '1=r2 2=r1'),
        @('t1 d1 r1', '1=d1 2=r1'), @('c1 p1 t1', '1=c1 2=t1'), @('c1@1 c2 p1 r1 t1', '2=r1'), @('r1@2 c1 p1 r2', '1=c1'),
        @('p1@1 r1@2 p2 r2', ''), @('p1@1 p2', '2=p2'), @('p1@1 p2 t1', '2=t1'), @('r1@1 p1 p2', '2=p1'), @('r1@1 p1 r2', '2=r2'),
        @('p2@2 p1@1 t1', ''), @('p1@2 c1 t1', '1=c1'), @('p1@2 t1', '1=t1'), @('r2 r1', '1=r1 2=r2'),
        @('wt1 wp1', 'window=wp1'), @('p1 c1 p2', '1=p1 2=c1'), @('wt1 wc1 wp1', 'window=wc1'), @('wt1@window wp1 p1', '1=p1'), @('p1@1 r1@2 wd1 wr1 p2', 'window=wr1'))) {
    $got = Plan $c[0]
    Check "順番 [$($c[0])] -> [$($c[1])]" ($got -eq $c[1]) $got
}
if ($Plan) { Write-Host $(if ($bad) { "失敗 $bad 件" } else { '全部合格' }); exit $bad }

$top = Join-Path ([IO.Path]::GetTempPath()) "順番 試験 $PID"
$root = Join-Path $top 'tools' # queue.ps1 は、一つ上のフォルダを theo-work とみなす
$work = Join-Path $root '作業 フォルダ'
[void](New-Item -ItemType Directory $work)
Copy-Item (Join-Path $PSScriptRoot 'queue.ps1'), (Join-Path $PSScriptRoot 'space.ps1') $root
$queue = Join-Path $root 'queue.ps1'
$log = Join-Path $root 'log'
$utf8 = New-Object Text.UTF8Encoding $false
# 始まりを記録し、合図のファイルができるまで待つ。混んでいても進むよう、軽い cmd で書く。
[IO.File]::WriteAllText((Join-Path $root 'child.cmd'), "@echo off`r`necho %~1 %CARGO_BUILD_JOBS%.>>`"%~dp0log`"`r`n:wait`r`nif exist `"%~dp0go-%~1`" exit /b %2`r`nping -n 2 127.0.0.1 >nul`r`ngoto wait`r`n")
# 子孫を一つ作って待つ。
$mark = 1000000 + $PID
[IO.File]::WriteAllText((Join-Path $root 'tree.cmd'), "@echo off`r`nstart `"`" /b ping -n $mark 127.0.0.1 >nul`r`nping -n 300 127.0.0.1 >nul`r`n")
[IO.File]::WriteAllText((Join-Path $root 'code.ps1'), 'param($a) Write-Output "[$a]"; exit 9')
function Leaf { [bool](Get-CimInstance Win32_Process -Filter "Name='ping.exe'" | Where-Object { $_.CommandLine -match " $mark " }) }
function Priority($name) {
    (Get-CimInstance Win32_Process -Filter "Name='cmd.exe'" | Where-Object { $_.CommandLine -match "child.cmd`" `"$name`"" }).Priority
}
$started = @()
function Wait-For([scriptblock]$ok, $seconds = 240) {
    $c = [Diagnostics.Stopwatch]::StartNew()
    while (-not (& $ok)) { if ($c.Elapsed.TotalSeconds -gt $seconds) { return $false }; Start-Sleep -Milliseconds 200 }
    $true
}
# 子が書いている間も読める形で開く。
function Lines {
    if (-not (Test-Path $log)) { return @() }
    $f = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite, Delete')
    $r = New-Object IO.StreamReader $f, $utf8
    try { @($r.ReadToEnd() -split "`r`n" | Where-Object { $_ }) } finally { $r.Dispose() }
}
function Names { @(Lines | ForEach-Object { ($_ -split ' ')[0] }) }
function Tickets { @(Get-ChildItem (Join-Path $root 'state') -Filter *.json -ErrorAction SilentlyContinue).Count }
function Launch($options, $command) {
    $p = Start-Process powershell.exe "-NoProfile -ExecutionPolicy Bypass -File `"$queue`" $options -- $command" -WorkingDirectory $work -WindowStyle Hidden -PassThru
    [void]$p.Handle
    $script:started += $p
    $p
}
function Child($tool, $name, $kind = 'build', $code = 0) {
    $n = Tickets
    $p = Launch "-Tool $tool -Kind $kind" "`"$root\child.cmd`" $name $code"
    [void](Wait-For { (Tickets) -gt $n -or $p.HasExited })
    $p
}
function Go($name) { [IO.File]::WriteAllText("$root\go-$name", '') }
function Run($options, $command) {
    $i = New-Object Diagnostics.ProcessStartInfo 'powershell.exe', "-NoProfile -ExecutionPolicy Bypass -File `"$queue`" $options -- $command"
    $i.WorkingDirectory = $work; $i.UseShellExecute = $false; $i.CreateNoWindow = $true
    $i.RedirectStandardOutput = $true; $i.RedirectStandardError = $true
    $i.StandardOutputEncoding = $utf8; $i.StandardErrorEncoding = $utf8
    $p = [Diagnostics.Process]::Start($i)
    $e = $p.StandardError.ReadToEndAsync(); $o = $p.StandardOutput.ReadToEnd(); $p.WaitForExit()
    [pscustomobject]@{ code = $p.ExitCode; out = $o; err = $e.Result }
}
try {
    # 1. 引数、フォルダ、出力、終了コード
    [IO.File]::WriteAllText("$root\args.py", "import sys,os,json`nsys.stdout.buffer.write(json.dumps([sys.argv[1:],os.getcwd()],ensure_ascii=False).encode())`nsys.stderr.write('E')`nsys.exit(int(sys.argv[1]))`n", $utf8)
    $r = Run '-Tool Theotale' "py -I `"$root\args.py`" 101 `"日本 語`" -p --nocapture -- --x `"a\`"b`" `"c d\\`" -Status"
    $j = $r.out | ConvertFrom-Json
    Check '終了コードをそのまま返す' ($r.code -eq 101) "$($r.code) $($r.err)"
    Check '引数が変わらない' (($j[0] -join '|') -eq '101|日本 語|-p|--nocapture|--|--x|a"b|c d\|-Status') $r.out
    Check '呼んだフォルダで動く' ($j[1] -eq $work) $j[1]
    Check '出力に何も混ぜない' ($r.out.StartsWith('[') -and $r.err -eq 'E') $r.err
    Check '-j 0 を断る' ((Run '-Tool Theotale' 'cargo test -j 0').code -eq 242)
    # cargo の代わりに引数を書くだけの物を置き、渡った -j を見る。
    [IO.File]::WriteAllText("$root\cargo.cmd", "@echo off`r`necho %*`r`n")
    foreach ($x in @('-j 4', '-j 3'), @('-j8', '-j3'), @('--jobs=4', '--jobs=3'), @('--jobs 2', '--jobs 2'), @('-- -j 4', '-- -j 4')) {
        $r = Run '-Tool Theotale' "`"$root\cargo.cmd`" test $($x[0])"
        $got = $r.out.Trim() -replace '"'
        Check "cargo test $($x[0]) は $($x[1]) で動く" ($r.code -eq 0 -and $got -eq "test $($x[1])" -and [bool]$r.err -eq ($x[0] -ne $x[1])) "$got $($r.err)"
    }
    Check 'ないコマンドを断る' ((Run '-Tool Theotale' 'no-such-command').code -eq 242)

    $r = Run '-Tool Theotale' "`"$root\code.ps1`" `"日 本`""
    Check 'ps1 も動く' ($r.code -eq 9 -and $r.out) "$($r.code) $($r.err)"

    # 2. 二本まで、優先順、窓は別枠
    $all = @{}
    $all.r1 = Child Theorenone r1; [void](Wait-For { (Names) -contains 'r1' })
    $all.p1 = Child Theopuzzle p1; [void](Wait-For { (Names) -contains 'p1' })
    Check '二本が同時に動く' ((Names) -contains 'r1' -and (Names) -contains 'p1') ((Names) -join ' ')
    Check '普通の優先度と -j 3' ((Priority r1) -eq 8 -and (Priority p1) -eq 8 -and ((Lines) -join ',') -eq 'r1 3.,p1 3.') "$(Priority r1) $(Priority p1) $((Lines) -join ',')"
    foreach ($x in @('Theotale', 't'), @('Theorenderer', 'd'), @('Theocore', 'c'), @('Theopuzzle', 'p2'), @('Theorenone', 'r2')) { $all[$x[1]] = Child $x[0] $x[1] }
    $all.w1 = Child Theotale w1 window; [void](Wait-For { (Names) -contains 'w1' })
    $all.w2 = Child Theopuzzle w2 window
    Start-Sleep 3
    Check '三本目からは待ち、窓は別枠で一つ' (((Names) -join ' ') -eq 'r1 p1 w1') ((Names) -join ' ')
    Check '窓は普通の優先度' ((Priority w1) -eq 8) (Priority w1)
    $s = [Diagnostics.Process]::Start((New-Object Diagnostics.ProcessStartInfo 'powershell.exe', "-NoProfile -ExecutionPolicy Bypass -File `"$queue`" -Status" -Property @{ UseShellExecute = $false; RedirectStandardOutput = $true; StandardOutputEncoding = $utf8; CreateNoWindow = $true }))
    $text = $s.StandardOutput.ReadToEnd(); $s.WaitForExit()
    Write-Host $text
    Check '-Status に動くものと待つものとフォルダが出る' ($text -match '枠1  Theopuzzle' -and $text -match '枠2  Theorenone' -and $text -match '窓  Theotale' -and $text.Contains($work) -and ([regex]::Matches($text, '(?m)^  The')).Count -eq 6)
    # p1 は枠1、r1 は枠2にいる。
    Go w1; [void](Wait-For { (Names) -contains 'w2' }); Go w2
    foreach ($step in @('p1', 'c'), @('r1', 'r2'), @('c', 'p2'), @('r2', 'd'), @('p2', 't')) {
        Go $step[0]
        $next = $step[1]
        $ok = Wait-For { (Names) -contains $next }
        Check "$($step[0]) の次は $next" ($ok -and (Names)[-1] -eq $next) ((Names) -join ' ')
    }
    Go d; Go t
    foreach ($p in $all.Values) { [void]$p.WaitForExit(240000) }
    Check '全部が終わり、札が残らない' (@($all.Values | Where-Object { -not $_.HasExited -or $_.ExitCode }).Count -eq 0 -and (Tickets) -eq 0)

    # 3. ほかが待っていなければ、Theopuzzle と Theocore が両方の枠を使える
    $a = Child Theopuzzle a; $b = Child Theocore b
    Check '空いていれば二本とも使う' (Wait-For { (Names) -contains 'a' -and (Names) -contains 'b' })

    # 4. 動いている側と待っている側が落ちる
    $k = Child Theorenone k; $l = Child Theorenderer l
    $k.Kill(); $a.Kill()
    Check '落ちたら枠が空き、落ちた待ちは飛ばす' (Wait-For { (Names) -contains 'l' }) ((Names) -join ' ')
    Go b; Go l; [void]$b.WaitForExit(240000); [void]$l.WaitForExit(240000)
    $t = Launch '-Tool Theocore' "`"$root\tree.cmd`""
    $alive = Wait-For { Leaf }
    $t.Kill()
    Check '入口が落ちたら、孫まで終わる' ($alive -and (Wait-For { -not (Leaf) } 60))
    # 呼び出した側だけが落ちる
    $outer = Start-Process powershell.exe "-NoProfile -Command `"& powershell -NoProfile -ExecutionPolicy Bypass -File '$queue' -Tool Theocore -- '$root\tree.cmd'; exit`"" -WorkingDirectory $work -WindowStyle Hidden -PassThru
    $started += $outer
    $alive = Wait-For { Leaf }
    $outer.Kill()
    Check '呼び出した側が落ちたら、処理も札も消える' ($alive -and (Wait-For { -not (Leaf) -and (Tickets) -eq 0 } 60))

    # 5. 上限時間
    $t = Launch '-Tool Theocore -Minutes 0.3' "`"$root\tree.cmd`""
    $alive = Wait-For { Leaf }
    [void]$t.WaitForExit(240000)
    Check '上限で子孫ごと終わり、専用のコード' ($alive -and $t.ExitCode -eq 240 -and -not (Leaf)) "$alive $($t.ExitCode)"
    $rows = @([IO.File]::ReadAllLines((Join-Path $root 'runs.tsv'), $utf8) | ForEach-Object { , ($_ -split "`t") })
    Check '終わった仕事が一行ずつ残る' (@($rows | Where-Object { $_.Count -ne 9 }).Count -eq 0 -and $rows[-1][1] -eq 'Theocore' -and $rows[-1][6] -eq '240' -and [int]$rows[-1][5] -ge 18 -and $rows[-1][7] -eq $work) ($rows[-1] -join '|')
}
finally {
    foreach ($p in $started) { if (-not $p.HasExited) { $p.Kill() } }
    Start-Sleep 2
    Remove-Item -Recurse -Force $top -ErrorAction SilentlyContinue
}
Write-Host $(if ($bad) { "失敗 $bad 件" } else { '全部合格' })
exit $bad
