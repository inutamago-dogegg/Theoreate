# space.ps1 を、一時フォルダの小さな作り物で確かめる。上限は小さく置き換える。
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
$bad = 0
function Check($label, [bool]$ok, $note = '') { Write-Host $(if ($ok) { 'OK' } else { "NG ($note)" }) $label; if (-not $ok) { $script:bad++ } }
. (Join-Path $PSScriptRoot 'space.ps1')
$top = Join-Path ([IO.Path]::GetTempPath()) "控え 試験 $PID"
$LIMIT_FREE = 0
$MB = 1MB / 1GB
function Reset { if (Test-Path -LiteralPath $top) { cmd.exe /d /c rd /s /q "$top" }; [void][IO.Directory]::CreateDirectory($top) }
function Put([string]$path, [int]$kb = 1) { $f = Join-Path $top $path; [void][IO.Directory]::CreateDirectory((Split-Path $f)); [IO.File]::WriteAllBytes($f, (New-Object byte[] ($kb * 1KB))) }
function Has([string]$path) { Test-Path -LiteralPath (Join-Path $top $path) }
function Age([string]$name, [int]$hours) { Get-ChildItem -LiteralPath "$top\$name\target" -Recurse -Directory | ForEach-Object { $_.LastWriteTimeUtc = [DateTime]::UtcNow.AddHours(-$hours) } }
function Copy-Of([string]$name, [int]$hours, [int]$kb = 100) {
    Put "$name\target\debug\deps\a.rlib" $kb; Put "$name\target\debug\deps\t.exe" $kb; Put "$name\target\debug\deps\t.pdb" $kb
    Put "$name\target\debug\incremental\x\y" $kb; Put "$name\target\debug\app.exe"; Put "$name\target\memo.md"; Age $name $hours
}
function Job([string]$tool, [string]$folder, [string]$command = 'cargo test') { [pscustomobject]@{ tool = $tool; folder = $folder; command = $command; slot = '1'; id = 'x' } }
try {
    Reset; Copy-Of 'Theopuzzle-a' 5; Copy-Of 'Theopuzzle-b' 1; Copy-Of 'Theorenone-a' 0; Put 'Theopuzzle-new\src\a.rs'
    $m = Move-Copy $top "$top\Theopuzzle-new" @()
    Check '同じツールの一番新しい控えを移す' ((Has 'Theopuzzle-new\target\debug\deps\a.rlib') -and -not (Has 'Theopuzzle-b\target\debug\deps') -and (Has 'Theopuzzle-a\target\debug\deps') -and (Has 'Theorenone-a\target\debug\deps')) $m
    Check '元の場所に exe とメモが残る' ((Has 'Theopuzzle-b\target\debug\app.exe') -and (Has 'Theopuzzle-b\target\memo.md') -and -not (Has 'Theopuzzle-new\target\debug\app.exe'))
    $m = Move-Copy $top "$top\Theopuzzle-new" @()
    Check '自分の控えがあれば移さない' (-not $m -and (Has 'Theopuzzle-a\target\debug\deps')) $m

    Reset; Copy-Of 'Theopuzzle-a' 5; Copy-Of 'Theopuzzle-b' 1; Put 'Theopuzzle-new\src\a.rs'
    [void](Move-Copy $top "$top\Theopuzzle-new" @(Job 'Theopuzzle' "$top\Theopuzzle-b\sub"))
    Check '動いている仕事の控えは移さず、空いている物を使う' ((Has 'Theopuzzle-b\target\debug\deps') -and -not (Has 'Theopuzzle-a\target\debug\deps') -and (Has 'Theopuzzle-new\target\debug\deps'))
    foreach ($t in @("$top\Theopuzzle-new", "cargo test --manifest-path $top\Theopuzzle-a\Cargo.toml", ''), @("$top\Theopuzzle-new", 'bash -c "cd ../Theopuzzle-a && cargo test"', ''), @("$top\Theopuzzle-new", 'cargo test', "$top\Theopuzzle-a\target")) {
        Reset; Copy-Of 'Theopuzzle-a' 5; Put 'Theopuzzle-new\src\a.rs'
        $j = Job 'Theopuzzle' $t[0] $t[1]; $j | Add-Member target $t[2]
        $LIMIT_TOOL = 0; [void](Limit-Copies $top '' @($j)); $LIMIT_TOOL = 20
        Check "別の場所から使う仕事の控えも残す [$($t[1]) $($t[2])]" (Has 'Theopuzzle-a\target\debug\deps\a.rlib')
    }
    Reset; Copy-Of 'Theopuzzle-a' 5; Put 'Theopuzzle-new\src\a.rs'
    $m = Move-Copy $top "$top\Theopuzzle-new" @(Job 'Theopuzzle' "$top\logs-x" 'node run.mjs')
    Check '場所の分からない仕事があれば移さない' ((Has 'Theopuzzle-a\target\debug\deps') -and -not $m) $m
    $open = [IO.File]::Open("$top\Theopuzzle-a\target\debug\incremental\x\y", 'Open', 'Read', 'None')
    try { $m = Move-Copy $top "$top\Theopuzzle-new" @() } finally { $open.Dispose() }
    Check '途中で移せなければ元に戻す' ((Has 'Theopuzzle-a\target\debug\deps\a.rlib') -and (Has 'Theopuzzle-a\target\debug\incremental\x\y') -and -not (Has 'Theopuzzle-new\target\debug\deps')) $m

    Reset; 1..4 | ForEach-Object { Copy-Of "Theopuzzle-$_" $_ }; Copy-Of 'Theorenone-a' 9; Copy-Of 'Other' 9
    [void](Limit-Copies $top "$top\Theopuzzle-4" @(Job 'Theopuzzle' "$top\Theopuzzle-3"))
    $left = (1..4 | Where-Object { Has "Theopuzzle-$_\target\debug\deps" }) -join ' '
    Check '控えは二つまで。使っている物と今の場所を残す' ($left -eq '3 4') $left
    Check 'ほかのツールと、Theoでない物に触らない' ((Has 'Theorenone-a\target\debug\incremental') -and (Has 'Other\target\debug\deps'))
    Check '消した後もメモと exe が残る' ((Has 'Theopuzzle-1\target\memo.md') -and (Has 'Theopuzzle-1\target\debug\app.exe'))

    foreach ($x in @(350, 'rlib exe'), @(150, 'rlib'), @(50, '')) {
        Reset; Copy-Of 'Theopuzzle-a' 1; $LIMIT_TOOL = $x[0] / 1MB
        [void](Limit-Copies $top "$top\Theopuzzle-a" @())
        $left = @(if (Has 'Theopuzzle-a\target\debug\deps\a.rlib') { 'rlib' }; if (Has 'Theopuzzle-a\target\debug\deps\t.exe') { 'exe' }; if (Has 'Theopuzzle-a\target\debug\incremental') { 'incremental' }) -join ' '
        Check "上限 $($x[0])KB で残る物は [$($x[1])]" ($left -eq $x[1]) $left
    }
    $LIMIT_TOOL = 20

    Reset; Copy-Of 'Theopuzzle-a' 1; Put 'keep\deps\z'; Put 'Theopuzzle-link\src\a'
    cmd.exe /d /c mklink /J "$top\Theopuzzle-link\target" "$top\keep" | Out-Null
    cmd.exe /d /c mklink /J "$top\Theopuzzle-a\target\debug\deps\out" "$top\keep" | Out-Null
    $LIMIT_TOOL = 0; [void](Limit-Copies $top '' @()); $LIMIT_TOOL = 20
    Check 'リンクの先は消さない' ((Has 'keep\deps\z') -and -not (Has 'Theopuzzle-a\target\debug\deps') -and (Has 'Theopuzzle-link\target\deps\z'))

    Reset; Put 'keep\deps\z'; [void][IO.Directory]::CreateDirectory("$top\Theopuzzle-a\target")
    cmd.exe /d /c mklink /J "$top\Theopuzzle-a\target\debug" "$top\keep" | Out-Null
    $LIMIT_TOOL = 0; [void](Limit-Copies $top '' @()); $LIMIT_TOOL = 20
    Check 'debug がリンクでも、その先は消さない' (Has 'keep\deps\z')

    # 単体で減らす時。何か動いている間と、ほかの仕事が控えを見ている間は減らさない。
    Reset; 1..3 | ForEach-Object { Copy-Of "Theopuzzle-$_" $_ }; Put 'tools\state\x.json'
    Copy-Item (Join-Path $PSScriptRoot 'space.ps1') "$top\tools"
    function Trim { & powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$top\tools\space.ps1" -Trim | Out-Null; @(1..3 | Where-Object { Has "Theopuzzle-$_\target\debug\deps" }).Count }
    Check '動いている仕事があれば減らさない' ((Trim) -eq 3)
    Remove-Item -LiteralPath "$top\tools\state\x.json"
    $open = [IO.File]::Open("$top\tools\state\space", 'OpenOrCreate', 'ReadWrite', 'None')
    try { Check '控えを見ている仕事があれば減らさない' ((Trim) -eq 3) } finally { $open.Dispose() }
    Check '何も動いていなければ二つまで減らす' ((Trim) -eq 2)

    Reset; Copy-Of 'Theopuzzle-a' 1
    Check '上限の中なら始めてよい' (-not (Get-SpaceProblem $top 'Theopuzzle'))
    $LIMIT_ALL = 100 / 1MB; Check '全体の上限を超えたら断る' ((Get-SpaceProblem $top 'Theopuzzle') -match '上限'); $LIMIT_ALL = 80
    $LIMIT_FREE = 1e6; Check '空きが少なければ断る' ((Get-SpaceProblem $top 'Theopuzzle') -match '空き'); $LIMIT_FREE = 0
    $n = Get-WorkSize $top; Put 'Theopuzzle-big\a' 5000
    Check '上限の中なら、しばらく前の値を使う' ((Get-WorkSize $top).gb -eq $n.gb)
    $SIZE_HOURS = 0; Check '時間が過ぎたら数え直す' ((Get-WorkSize $top).gb -gt $n.gb); $SIZE_HOURS = 3
    1..11 | ForEach-Object { Put "Theopuzzle-w$_\.git" }; Put 'Theopuzzle-ship\.git'; Put 'Theopuzzle-main\.git'
    $STOP_FOLDERS = $false; Check '知らせるだけの時は断らない' (-not (Get-SpaceProblem $top 'Theopuzzle') -and (Get-FolderNotice $top 'Theopuzzle')); $STOP_FOLDERS = $true
    Check '作業フォルダが多すぎれば断る' ((Get-SpaceProblem $top 'Theopuzzle') -match '11 個')
    Check 'ほかのツールは断らない' (-not (Get-SpaceProblem $top 'Theorenone'))
    $f = Get-WorkFolder $top (Job 'Theopuzzle' $top "bash -c `"cd $($top.Replace('\','/'))/Theopuzzle-a && x`"")
    Check '命令の中の場所が分かる' ($f -eq "$top\Theopuzzle-a") $f
}
finally { cmd.exe /d /c rd /s /q "$top" }
Write-Host $(if ($bad) { "失敗 $bad 件" } else { '全部合格' })
exit $bad
