# theo-work が太り続けないようにする。queue.ps1 がビルドの前後に読み込んで使う。
# 単体でも動く: space.ps1 で今の量を出し、space.ps1 -Trim で上限まで減らす。
param([switch]$Trim)
$LIMIT_TOOL = 20; $LIMIT_ALL = 80; $LIMIT_FREE = 30; $LIMIT_COPIES = 2; $LIMIT_FOLDERS = 10 # GB と個数
$STOP_FOLDERS = $true # 作業フォルダが多すぎる時に止める。$false なら知らせるだけ
$SIZE_HOURS = 3 # theo-work 全体は数え直すのに時間がかかるので、この時間は前の値を使う
$notWork = 'ship', 'ideas', 'main' # 数に入れない
$spaceTools = 'Theopuzzle', 'Theocore', 'Theorenone', 'Theorenderer', 'Theotale'
$spaceParts = 'deps', 'build', 'examples', 'incremental', '.fingerprint'
$spaceProfiles = 'debug', 'release'

if (-not ('TheoSpace' -as [type])) {
    Add-Type -TypeDefinition @'
using System.Collections.Generic; using System.IO; using System.Threading.Tasks;
public static class TheoSpace {
    // リンク(ジャンクション)の先は数えない。
    public static long Size(string root) {
        long total = 0; var next = new Stack<string>(); next.Push(root);
        while (next.Count > 0) {
            try {
                foreach (var e in new DirectoryInfo(next.Pop()).EnumerateFileSystemInfos()) {
                    if ((e.Attributes & FileAttributes.Directory) == 0) total += ((FileInfo)e).Length;
                    else if ((e.Attributes & FileAttributes.ReparsePoint) == 0) next.Push(e.FullName);
                }
            } catch (IOException) { } catch (System.UnauthorizedAccessException) { }
        }
        return total;
    }
    public static long[] Sizes(string[] roots) {
        var r = new long[roots.Length];
        Parallel.For(0, r.Length, new ParallelOptions { MaxDegreeOfParallelism = 4 }, i => { r[i] = Size(roots[i]); });
        return r;
    }
}
'@
}

function Test-Link([string]$path) { [bool]([IO.File]::GetAttributes($path) -band [IO.FileAttributes]::ReparsePoint) }
function Get-SpaceTool([string]$name) { $spaceTools | Where-Object { $name -eq $_ -or $name -like "$_-*" } | Select-Object -First 1 }
# 組み立ての控え(cargo の途中物)を持つフォルダ。target がリンクの物は数えない。
function Get-Copies([string]$root) {
    foreach ($d in Get-ChildItem -LiteralPath $root -Directory -Force) {
        $tool = Get-SpaceTool $d.Name
        $target = Join-Path $d.FullName 'target'
        if (-not $tool -or (Test-Link $d.FullName) -or -not (Test-Path -LiteralPath $target) -or (Test-Link $target)) { continue }
        $dirs = @(foreach ($p in $spaceProfiles) { if (-not (Test-Path -LiteralPath "$target\$p") -or (Test-Link "$target\$p")) { continue }; foreach ($s in $spaceParts) { $q = "$target\$p\$s"; if ((Test-Path -LiteralPath $q) -and -not (Test-Link $q)) { Get-Item -LiteralPath $q -Force } } })
        if ($dirs.Count) {
            [pscustomobject]@{ folder = $d.FullName; name = $d.Name; tool = $tool; dirs = $dirs
                last = ($dirs | Measure-Object LastWriteTimeUtc -Maximum).Maximum; bytes = [long]0 }
        }
    }
}
function Measure-Copies($copies) {
    foreach ($c in $copies) { $c.bytes = [long]([TheoSpace]::Sizes([string[]]@($c.dirs.FullName | Where-Object { Test-Path -LiteralPath $_ })) | Measure-Object -Sum).Sum }
}
# リンクの中へは入らずに消す。使用中で消せない物は残る。
function Remove-Tree([string]$path) { if (Test-Path -LiteralPath $path) { cmd.exe /d /c rd /s /q "$path" 2>$null | Out-Null } }
# 仕事が使うかもしれないフォルダの全部。呼んだ場所、命令の中に書かれた場所、組み立ての置き場所の指定から集める。
function Get-WorkFolders([string]$root, $ticket) {
    $head = [regex]::Escape($root.TrimEnd('\') + '\')
    foreach ($text in "$($ticket.folder)\", ([string]$ticket.command).Replace('/', '\'), ([string]$ticket.target).Replace('/', '\')) {
        foreach ($m in [regex]::Matches($text, "(?i)$head([^\\`"\s]+)")) {
            $n = $m.Groups[1].Value
            if (Get-SpaceTool $n) { Join-Path $root $n }
        }
    }
}
# この仕事の場所。先に見つかった一つ。
function Get-WorkFolder([string]$root, $ticket) { Get-WorkFolders $root $ticket | Select-Object -First 1 }
# 動いている仕事が使っているかもしれない控え。場所が分からない仕事は、そのツールの全部を使っているとみなす。
function Test-Busy($copy, $running, [string]$root) {
    foreach ($t in $running) {
        $f = @(Get-WorkFolders $root $t)
        if ($f -contains $copy.folder -or (-not $f.Count -and $t.tool -eq $copy.tool)) { return $true }
        # ..\名前 のような書き方でも、名前が出てくれば使っているとみなす。
        if ("$($t.command) $($t.target)" -match "(?i)(^|[\\/`"'\s=])$([regex]::Escape($copy.name))($|[\\/`"'\s;&])") { return $true }
    }
    $false
}
# 新しい場所で一から組み立てず、同じツールの空いている控えを移す。名前を変えるだけなので、書き込みは増えない。
# できあがった exe などは元の場所に残すので、後の窓の試験は自分の版を開く。
function Move-Copy([string]$root, [string]$folder, $running) {
    $target = Join-Path $folder 'target'
    if (-not (Test-Path -LiteralPath $folder) -or (Test-Link $folder) -or ((Test-Path -LiteralPath $target) -and (Test-Link $target))) { return }
    if (@($spaceProfiles | Where-Object { (Test-Path -LiteralPath "$target\$_") -and (Test-Link "$target\$_") }).Count) { return }
    $copies = @(Get-Copies $root)
    if ($copies.folder -contains $folder) { return }
    $tool = Get-SpaceTool (Split-Path $folder -Leaf)
    $from = $copies | Where-Object { $_.tool -eq $tool -and -not (Test-Busy $_ $running $root) } | Sort-Object last -Descending | Select-Object -First 1
    if (-not $from) { return }
    $done = @()
    try {
        foreach ($d in $from.dirs) {
            $to = $target + $d.FullName.Substring((Join-Path $from.folder 'target').Length)
            [void][IO.Directory]::CreateDirectory((Split-Path $to))
            [IO.Directory]::Move($d.FullName, $to)
            $done += , @($d.FullName, $to)
        }
        "組み立ての控えを $($from.name) から移しました"
    }
    catch {
        # 途中までの控えは使わせない。元に戻す。
        foreach ($p in $done) { [IO.Directory]::Move($p[1], $p[0]) }
        "控えを移せませんでした: $($_.Exception.Message)"
    }
}
# 控えの数と大きさを上限まで減らす。作り直しが軽い物から順に。$folder(今の仕事の場所)は最後にする。
function Limit-Copies([string]$root, [string]$folder, $running) {
    foreach ($g in @(Get-Copies $root) | Group-Object tool) {
        $list = @($g.Group | Sort-Object @{ e = { $_.folder -eq $folder }; Descending = $true }, @{ e = 'last'; Descending = $true })
        $idle = @($list | Where-Object { -not (Test-Busy $_ $running $root) })
        $over = $list.Count - $LIMIT_COPIES
        for ($i = $idle.Count - 1; $i -ge 0 -and $over -gt 0; $i--, $over--) {
            $idle[$i].dirs | ForEach-Object { Remove-Tree $_.FullName }
            "$($idle[$i].name) の古い控えを消しました"
        }
        $list = @($list | Where-Object { Test-Path -LiteralPath $_.dirs[0].FullName })
        $idle = @($idle | Where-Object { Test-Path -LiteralPath $_.dirs[0].FullName })
        [array]::Reverse($idle)
        $steps = @(
            @('増分の控え', { param($c) foreach ($p in $spaceProfiles) { Remove-Tree "$($c.folder)\target\$p\incremental" } }),
            @('試験の実行ファイル', { param($c) foreach ($p in $spaceProfiles) {
                        Get-ChildItem -LiteralPath "$($c.folder)\target\$p\deps" -Filter *.exe -File -ErrorAction SilentlyContinue | ForEach-Object {
                            Remove-Item -LiteralPath $_.FullName, ([IO.Path]::ChangeExtension($_.FullName, '.pdb')) -Force -ErrorAction SilentlyContinue } } }),
            @('控えの全部', { param($c) $c.dirs | ForEach-Object { Remove-Tree $_.FullName } }))
        foreach ($s in $steps) {
            foreach ($c in $idle) {
                Measure-Copies $list
                $size = ($list | Measure-Object bytes -Sum).Sum / 1GB
                if ($size -le $LIMIT_TOOL) { break }
                & $s[1] $c
                "$($g.Name) の控えが {0:0.0}GB で上限 $($LIMIT_TOOL)GB を超えたので、$($c.name) の$($s[0])を消しました" -f $size
            }
        }
    }
}
# 作業フォルダが多すぎれば、その文を返す。
function Get-FolderNotice([string]$root, [string]$tool) {
    $n = @(Get-ChildItem -LiteralPath $root -Directory -Force | Where-Object {
            (Get-SpaceTool $_.Name) -eq $tool -and $notWork -notcontains ($_.Name -replace '^[^-]+-') -and (Test-Path -LiteralPath (Join-Path $_.FullName '.git')) }).Count
    if ($n -gt $LIMIT_FOLDERS) { "$tool の作業フォルダが $n 個あります(上限 $LIMIT_FOLDERS 個)。使い終わった物を片付けてください" }
}
# 全体の大きさ。上限の中と分かっている間は、前に数えた値を使う。
function Get-WorkSize([string]$root) {
    $file = Join-Path $root 'tools\state\size.txt'
    try {
        $gb = [double]::Parse([IO.File]::ReadAllText($file), [cultureinfo]::InvariantCulture)
        if ($gb -le $LIMIT_ALL -and [IO.File]::GetLastWriteTimeUtc($file) -gt [DateTime]::UtcNow.AddHours(-$SIZE_HOURS)) { return [pscustomobject]@{ gb = $gb; top = '' } }
    }
    catch { }
    $dirs = @(Get-ChildItem -LiteralPath $root -Directory -Force)
    $sizes = [TheoSpace]::Sizes([string[]]$dirs.FullName)
    $gb = ($sizes | Measure-Object -Sum).Sum / 1GB
    try { [void][IO.Directory]::CreateDirectory((Split-Path $file)); [IO.File]::WriteAllText($file, $gb.ToString([cultureinfo]::InvariantCulture)) } catch { }
    $top = 0..($dirs.Count - 1) | Sort-Object { - $sizes[$_] } | Select-Object -First 5 | ForEach-Object { '{0} {1:0.0}GB' -f $dirs[$_].Name, ($sizes[$_] / 1GB) }
    [pscustomobject]@{ gb = $gb; top = $top -join '、' }
}
# 始めてよければ何も返さない。だめなら理由を返す。
function Get-SpaceProblem([string]$root, [string]$tool) {
    $free = (New-Object IO.DriveInfo ([IO.Path]::GetPathRoot($root))).AvailableFreeSpace / 1GB
    if ($free -lt $LIMIT_FREE) { return "空きが {0:0}GB しかありません(下限 $($LIMIT_FREE)GB)" -f $free }
    if ($STOP_FOLDERS) { $many = Get-FolderNotice $root $tool; if ($many) { return $many } }
    $size = Get-WorkSize $root
    if ($size.gb -gt $LIMIT_ALL) { "theo-work が {0:0}GB で、上限 $($LIMIT_ALL)GB を超えています。先に片付けてください。大きい順: $($size.top)" -f $size.gb }
}

if ($MyInvocation.InvocationName -ne '.') {
    $root = Split-Path $PSScriptRoot
    if ((Split-Path $PSScriptRoot -Leaf) -ne 'tools') { 'tools フォルダの中で使ってください'; exit 242 }
    # 使っている物を消さないよう、順番待ちの入口で何か動いている間は減らさない。
    # 減らす間は入口と同じ鍵を持つので、後から来た仕事は終わるまで待つ。
    if ($Trim) {
        $state = Join-Path $PSScriptRoot 'state'
        [void][IO.Directory]::CreateDirectory($state)
        try { $lock = [IO.File]::Open((Join-Path $state 'space'), 'OpenOrCreate', 'ReadWrite', 'None') }
        catch [IO.IOException] { 'ほかの仕事が控えを見ているので、減らしませんでした'; exit 1 }
        try {
            if (@(Get-ChildItem $state -Filter *.json).Count) { '動いている仕事があるので、減らしませんでした'; exit 1 }
            Limit-Copies $root '' @()
        }
        finally { $lock.Dispose() }
    }
    $copies = @(Get-Copies $root); Measure-Copies $copies
    $copies | Sort-Object tool, name | ForEach-Object { '{0,-14}{1,6:0.0}GB  {2}' -f $_.tool, ($_.bytes / 1GB), $_.name }
    $SIZE_HOURS = 0
    'theo-work 全体 {0:0.0}GB(上限 {1}GB)' -f (Get-WorkSize $root).gb, $LIMIT_ALL
}
