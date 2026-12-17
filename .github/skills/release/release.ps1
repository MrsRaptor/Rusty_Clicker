<#
.SYNOPSIS
  Prepares a Rusty Clicker release locally. Never uploads or publishes anything
  (no git push, no git tag, no gh release create) and never touches config.json.

.PARAMETER Version        New semver version, e.g. 0.2.0 (leading 'v' allowed).
.PARAMETER DryRun         Only report what would happen; changes nothing (no bump, build, tests or dist).
.PARAMETER SkipTests      Skip cargo test.
.PARAMETER RestoreVersion Put Cargo.toml / Cargo.lock back to their original content at the end (throwaway runs).
.PARAMETER AllowDirty     Continue even if the working tree has uncommitted changes (they are always listed).
.PARAMETER Retag          The tag vX.Y.Z already exists: repackage it and compare the previous tag to it (tag-to-tag).
.PARAMETER FromTag        Compare from this tag instead of the automatically detected previous tag.

  Plain-language notes: write .github\skills\release\whats-new\vX.Y.Z.md (see the existing file for the format:
  "## Heading", paragraphs, "- bullets", **bold**). It is shown as "What's new for everyone" at the top of the HTML
  and the Markdown notes, above the technical commit list.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [switch]$DryRun,
    [switch]$SkipTests,
    [switch]$RestoreVersion,
    [switch]$AllowDirty,
    [switch]$Retag,
    [string]$FromTag
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
Set-Location $repo
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

function Step($m) { Write-Host "`n== $m" -ForegroundColor Cyan }
function Info($m) { Write-Host "   $m" }
function Warn($m) { Write-Host "   WARNING: $m" -ForegroundColor Yellow; $script:warnings++ }
function Do-Run($what, [scriptblock]$sb) {
    if ($DryRun) { Info "[dry-run] would run: $what"; return }
    Info "running: $what"
    & $sb
    if ($LASTEXITCODE -ne 0) { throw "$what failed (exit $LASTEXITCODE)" }
}
$script:warnings = 0

$Version = $Version.TrimStart('v', 'V')
if ($Version -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') { throw "'$Version' is not a valid semver (expected X.Y.Z)." }
$tag = "v$Version"
if ($DryRun) { Write-Host "DRY RUN: nothing will be modified." -ForegroundColor Magenta }

$cargoToml = Join-Path $repo 'Cargo.toml'
$cargoLock = Join-Path $repo 'Cargo.lock'
$origToml = [IO.File]::ReadAllBytes($cargoToml)
$origLock = if (Test-Path $cargoLock) { [IO.File]::ReadAllBytes($cargoLock) } else { $null }

try {
    # --- 1. working tree
    Step "Working tree"
    $status = git status --porcelain
    if ($status) {
        Info "Uncommitted changes:"
        $status | ForEach-Object { Info "  $_" }
        if (-not $AllowDirty -and -not $DryRun) {
            throw "Working tree is not clean. Commit/stash first or re-run with -AllowDirty."
        }
        Warn "working tree is dirty (the release should be built from a clean, committed state)."
    } else { Info "clean" }
    Info ("branch: " + (git rev-parse --abbrev-ref HEAD))
    $allTags = @(git tag --list 'v*' --sort=-v:refname)
    $tagExists = [bool](git tag --list $tag)
    if ($tagExists -and -not $Retag) { throw "Tag $tag already exists locally. Use -Retag to repackage it (compares the previous tag to $tag)." }
    if ($tagExists) {
        # Repackaging an existing tag: compare the tag before it with the tag itself.
        $lastTag = $allTags | Where-Object { $_ -ne $tag } | Where-Object { [version]($_.TrimStart('v') -replace '-.*$') -lt [version]($Version -replace '-.*$') } | Select-Object -First 1
        $toRef = $tag
        Warn "tag $tag already exists; packaging the CURRENT working tree but listing changes $lastTag..$tag."
    } else {
        $lastTag = $allTags | Select-Object -First 1
        $toRef = 'HEAD'
    }
    if ($FromTag) { $lastTag = $FromTag }

    # --- 2. version bump
    Step "Version bump -> $Version"
    $toml = Get-Content $cargoToml -Raw
    if ($toml -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw "No version found in Cargo.toml" }
    $oldVersion = $Matches[1]
    Info "current: $oldVersion"
    if ($oldVersion -eq $Version) { Info "already at $Version" }
    elseif ($DryRun) { Info "[dry-run] would set Cargo.toml version to $Version" }
    else {
        $new = [regex]::Replace($toml, '(?m)^version\s*=\s*"[^"]+"', "version = `"$Version`"", 1)
        [IO.File]::WriteAllText($cargoToml, $new, (New-Object Text.UTF8Encoding($false)))
        Info "Cargo.toml updated"
    }

    # --- 3. docs check
    Step "Docs check"
    $docFiles = @('README.md', 'src\README.md') + @(Get-ChildItem docs -Filter *.md -Recurse -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
    foreach ($f in $docFiles) {
        if (-not (Test-Path $f)) { continue }
        $text = Get-Content $f -Raw
        $name = $f.Replace("$repo\", '')
        foreach ($m in [regex]::Matches($text, '(?i)\bv?(\d+\.\d+\.\d+)\b')) {
            if ($m.Groups[1].Value -eq $oldVersion -and $oldVersion -ne $Version) { Warn "$name mentions old version $oldVersion" }
        }
        foreach ($m in [regex]::Matches($text, '(?im)^.*(TODO|FIXME|TBD|XXX|lorem ipsum|PLACEHOLDER|<your[ -][^>]*>).*$')) {
            Warn "$name placeholder text: $($m.Value.Trim())"
        }
    }
    if (Test-Path 'src\main.rs') {
        $help = Select-String -Path 'src\main.rs' -Pattern 'CARGO_PKG_VERSION|\bv?\d+\.\d+\.\d+\b' | Select-Object -First 5
        if ($help) { Info "version references in src\main.rs (check Help tab):"; $help | ForEach-Object { Info "  $($_.LineNumber): $($_.Line.Trim())" } }
        else { Info "src\main.rs has no hard-coded version (Help tab shows none, or uses CARGO_PKG_VERSION)" }
    }
    Info "README screenshots: run the refresh-screenshots skill first if the UI changed."
    if (-not (Test-Path 'LICENSE')) { Warn "no LICENSE file found" }

    # --- 4. tests + build
    Step "Tests and release build"
    if (-not $SkipTests) { Do-Run 'cargo test' { cargo test } } else { Info "tests skipped" }
    Do-Run 'cargo build --release' { cargo build --release }
    $exe = Join-Path $repo 'target\release\rusty_clicker.exe'
    if (-not $DryRun -and -not (Test-Path $exe)) { throw "Missing $exe" }

    # --- 5. dist
    Step "Packaging (dist\)"
    if ((Test-Path .gitignore) -and -not (Select-String -Path .gitignore -Pattern '^/?dist/?\s*$' -Quiet)) {
        if ($DryRun) { Info "[dry-run] would add dist/ to .gitignore" }
        else { Add-Content .gitignore "`n# Release artifacts`ndist/"; Info "added dist/ to .gitignore" }
    }
    $zipName = "RustyClicker-$tag-windows-x64.zip"
    $dist = Join-Path $repo 'dist'
    $zip = Join-Path $dist $zipName
    $sumFile = "$zip.sha256"
    $notes = Join-Path $dist 'RELEASE_NOTES.md'
    if ($DryRun) {
        Info "[dry-run] would create $zipName (rusty_clicker.exe, README.md, LICENSE), $zipName.sha256 RELEASE_NOTES.md and RELEASE_NOTES.html in dist\"
    } else {
        New-Item -ItemType Directory $dist -Force | Out-Null
        $stage = Join-Path $dist '_stage'
        if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
        New-Item -ItemType Directory $stage | Out-Null
        Copy-Item $exe $stage
        foreach ($f in 'README.md', 'LICENSE') { if (Test-Path $f) { Copy-Item $f $stage } }
        if (Test-Path $zip) { Remove-Item $zip -Force }
        Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -Force
        Remove-Item $stage -Recurse -Force
        $hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
        Set-Content $sumFile "$hash *$zipName" -Encoding ascii
        Info "$zipName  sha256 $hash"

        # First release (no previous tag): ALL commits in history. Otherwise: lastTag..HEAD.
        $range = if ($lastTag) { "$lastTag..$toRef" } else { $toRef }
        $rangeText = if ($lastTag) { "$lastTag...$tag" + $(if ($toRef -eq 'HEAD') { ' (HEAD)' } else { '' }) } else { "full history up to $toRef" }
        $raw = @(git log $range --no-merges --pretty=format:'%h%x1f%s%x1f%an%x1f%ad' --date=short)
        $commits = @($raw | Where-Object { $_ } | ForEach-Object {
            $p = $_ -split [char]0x1f
            $type = 'other'; $subj = $p[1]
            if ($subj -match '^(?<t>feat|fix|perf|refactor|docs|style|test|build|ci|chore)(\([^)]*\))?!?:\s*(?<s>.+)$') { $type = $Matches.t; $subj = $Matches.s }
            [pscustomobject]@{ Hash = $p[0]; Subject = $subj; Author = $p[2]; Date = $p[3]; Type = $type }
        })
        $count = $commits.Count
        $date = Get-Date -Format 'yyyy-MM-dd'
        $typeTitles = [ordered]@{ feat = 'New features'; fix = 'Fixes'; perf = 'Performance'; refactor = 'Refactoring'; docs = 'Documentation'
            style = 'Style'; test = 'Tests'; build = 'Build'; ci = 'CI'; chore = 'Chores'; other = 'Changes' }
        $groups = @()
        foreach ($k in $typeTitles.Keys) {
            $items = @($commits | Where-Object { $_.Type -eq $k })
            if ($items.Count) { $groups += [pscustomobject]@{ Title = $typeTitles[$k]; Items = $items } }
        }
        # a single "Changes" group means no conventional types were used: show one plain list
        $hasTypes = ($groups.Count -gt 1) -or ($groups.Count -eq 1 -and $groups[0].Title -ne 'Changes')
        $countText = if ($lastTag) { "$count commit(s) since $lastTag" } else { "$count commit(s) in total (first release)" }
        $smart = 'The exe is not code-signed, so Windows SmartScreen or your antivirus may warn ("Windows protected your PC"). Choose More info -> Run anyway. You can verify the download against the SHA-256 above; the source is public in this repository.'
        $enc = { param($s) [System.Net.WebUtility]::HtmlEncode([string]$s) }

        # --- plain-language "What's new" (hand-written, per release): whats-new\vX.Y.Z.md
        $plainFile = Join-Path $PSScriptRoot "whats-new\$tag.md"
        $plainMd = ''; $plainHtml = ''
        if (Test-Path $plainFile) {
            $plainMd = (Get-Content $plainFile -Raw -Encoding utf8).Trim()
            $inl = { param($s) $e = & $enc $s; $e = [regex]::Replace($e, '\*\*(.+?)\*\*', '<strong>$1</strong>'); [regex]::Replace($e, '`([^`]+)`', '<code>$1</code>') }
            $sb = New-Object Text.StringBuilder; $inList = $false; $para = @()
            $flush = { if ($para.Count) { [void]$sb.Append("<p>$(& $inl ($para -join ' '))</p>"); $script:para = @() } }
            foreach ($line in ($plainMd -split "`r?`n")) {
                if ($line -match '^\s*(-|\d+\.)\s+(.*)$') {
                    $want = if ($Matches[1] -eq '-') { 'ul' } else { 'ol' }
                    $itemText = $Matches[2]
                    if ($para.Count) { [void]$sb.Append("<p>$(& $inl ($para -join ' '))</p>"); $para = @() }
                    if ($inList -and $inList -ne $want) { [void]$sb.Append("</$inList>"); $inList = $false }
                    if (-not $inList) { [void]$sb.Append("<$want class=`"plain`">"); $inList = $want }
                    [void]$sb.Append("<li>$(& $inl $itemText)</li>")
                    continue
                }
                if ($inList) { [void]$sb.Append("</$inList>"); $inList = $false }
                if ($line -match '^\s*#{2,3}\s+(.*)$') { if ($para.Count) { [void]$sb.Append("<p>$(& $inl ($para -join ' '))</p>"); $para = @() }; [void]$sb.Append("<h3>$(& $enc $Matches[1])</h3>"); continue }
                if ($line.Trim() -eq '') { if ($para.Count) { [void]$sb.Append("<p>$(& $inl ($para -join ' '))</p>"); $para = @() }; continue }
                $para += $line.Trim()
            }
            if ($inList) { [void]$sb.Append("</$inList>") }
            if ($para.Count) { [void]$sb.Append("<p>$(& $inl ($para -join ' '))</p>") }
            $plainHtml = $sb.ToString()
        } else {
            Warn "no plain-language notes found ($plainFile); the release notes will only have the technical list."
        }
        $plainMdBlock = if ($plainMd) { "## What's new for everyone`n`n$plainMd`n`n" } else { '' }
        $plainHtmlBlock = if ($plainHtml) { "<section class=`"card`"><h2>What's new for everyone</h2>$plainHtml</section>" } else { '' }

        # --- RELEASE_NOTES.md (GitHub release body)
        $mdLog = if ($count -eq 0) { '- (no commits)' }
        elseif ($hasTypes) { ($groups | ForEach-Object { "### $($_.Title)`n" + (($_.Items | ForEach-Object { "- $($_.Subject) (``$($_.Hash)``)" }) -join "`n") }) -join "`n`n" }
        else { ($commits | ForEach-Object { "- $($_.Subject) (``$($_.Hash)``)" }) -join "`n" }
        $body = @"
# Rusty Clicker $tag

Released $date - $countText ($rangeText)

$plainMdBlock## Technical changes (commit list)

$mdLog

## Download
- ``$zipName`` - extract and run ``rusty_clicker.exe`` (single exe, no installer).
- SHA-256: ``$hash``

## Windows SmartScreen
The exe is not code-signed, so Windows SmartScreen or your antivirus may warn ("Windows protected your PC").
Choose **More info -> Run anyway**. You can verify the download against the SHA-256 above
(``Get-FileHash $zipName -Algorithm SHA256``); the source is public in this repository.

Report problems at https://github.com/MrsRaptor/Rusty_Clicker/issues
"@
        Set-Content $notes $body -Encoding utf8
        Info "RELEASE_NOTES.md written"

        # --- RELEASE_NOTES.html (self-contained, light/dark)
        $li = { param($c) "<li><span class=`"hash`">$(& $enc $c.Hash)</span><span class=`"msg`">$(& $enc $c.Subject)</span><span class=`"meta`">$(& $enc $c.Author) &middot; $(& $enc $c.Date)</span></li>" }
        $commitHtml = if ($count -eq 0) { '<p class="muted">No commits.</p>' }
        elseif ($hasTypes) { ($groups | ForEach-Object { "<h3>$(& $enc $_.Title) <span class=`"badge`">$($_.Items.Count)</span></h3><ul class=`"commits`">" + (($_.Items | ForEach-Object { & $li $_ }) -join '') + '</ul>' }) -join "`n" }
        else { '<ul class="commits">' + (($commits | ForEach-Object { & $li $_ }) -join '') + '</ul>' }
        $htmlTemplate = @'
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Rusty Clicker {{TAG}} - Release notes</title>
<script>
(function () {
  var s = null;
  try { s = localStorage.getItem('rc-theme'); } catch (e) {}
  var dark = s ? s === 'dark' : window.matchMedia('(prefers-color-scheme: dark)').matches;
  document.documentElement.setAttribute('data-theme', dark ? 'dark' : 'light');
})();
</script>
<style>
:root { --bg:#f6f4f1; --card:#fff; --text:#1f2328; --muted:#6a6f76; --border:#e4dfd9; --accent:#c2410c; --accent2:#f97316; --code:#f1ede8; --shadow:0 6px 24px rgba(60,30,10,.08); }
[data-theme="dark"] { --bg:#14110f; --card:#1e1a17; --text:#ece7e2; --muted:#9a928a; --border:#332d28; --accent:#fb923c; --accent2:#f97316; --code:#2a2420; --shadow:0 6px 24px rgba(0,0,0,.4); }
* { box-sizing:border-box; }
body { margin:0; font:16px/1.6 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif; background:var(--bg); color:var(--text); transition:background .25s,color .25s; }
header.hero { background:linear-gradient(135deg,#7c2d12 0%,#c2410c 45%,#f97316 100%); color:#fff; padding:56px 20px 72px; position:relative; }
.wrap { max-width:880px; margin:0 auto; }
.hero h1 { margin:0; font-size:clamp(2rem,6vw,3.2rem); letter-spacing:-.02em; }
.hero p { margin:.4em 0 0; opacity:.92; }
.pills { margin-top:18px; display:flex; flex-wrap:wrap; gap:10px; }
.pill { background:rgba(255,255,255,.18); border:1px solid rgba(255,255,255,.3); border-radius:999px; padding:4px 14px; font-size:.9rem; backdrop-filter:blur(4px); }
#theme { position:absolute; top:18px; right:18px; background:rgba(255,255,255,.18); color:#fff; border:1px solid rgba(255,255,255,.4); border-radius:999px; padding:8px 16px; font:inherit; font-size:.9rem; cursor:pointer; }
#theme:hover { background:rgba(255,255,255,.3); }
main { position:relative; margin-top:-40px; padding:0 20px 48px; }
.card { background:var(--card); border:1px solid var(--border); border-radius:16px; padding:24px 28px; margin-bottom:22px; box-shadow:var(--shadow); transition:background .25s,border-color .25s; }
.card h2 { margin:0 0 4px; font-size:1.3rem; }
.card h3 { margin:22px 0 6px; font-size:1.02rem; color:var(--accent); }
.muted { color:var(--muted); font-size:.92rem; }
.badge { background:var(--code); color:var(--muted); border-radius:999px; padding:1px 9px; font-size:.78rem; font-weight:600; }
ul.commits { list-style:none; margin:8px 0 0; padding:0; }
ul.commits li { display:flex; flex-wrap:wrap; align-items:baseline; gap:4px 12px; padding:9px 0; border-top:1px solid var(--border); }
ul.commits li:first-child { border-top:0; }
ul.plain, ol.plain { margin:6px 0 10px; padding-left:22px; } ul.plain li, ol.plain li { margin:6px 0; }
.card p { margin:.5em 0; }
.hash { font:.82rem ui-monospace,Consolas,monospace; background:var(--code); color:var(--accent); border-radius:6px; padding:1px 7px; }
.msg { flex:1 1 280px; }
.meta { color:var(--muted); font-size:.82rem; }
code { font:.88rem ui-monospace,Consolas,monospace; background:var(--code); padding:2px 7px; border-radius:6px; word-break:break-all; }
.dl { display:grid; gap:10px; margin-top:12px; }
.note { border-left:4px solid var(--accent2); background:var(--code); border-radius:8px; padding:12px 16px; margin-top:12px; }
a { color:var(--accent); } a:hover { text-decoration:none; }
.links { display:flex; flex-wrap:wrap; gap:12px; margin-top:10px; }
.btn { display:inline-block; padding:9px 18px; border-radius:10px; background:linear-gradient(135deg,var(--accent),var(--accent2)); color:#fff; text-decoration:none; font-weight:600; }
.btn.alt { background:transparent; color:var(--accent); border:1px solid var(--accent); }
footer { text-align:center; color:var(--muted); font-size:.85rem; padding-bottom:30px; }
</style>
</head>
<body>
<header class="hero">
  <button id="theme" type="button" aria-label="Toggle light/dark theme">Toggle theme</button>
  <div class="wrap">
    <h1>Rusty Clicker</h1>
    <p>A Windows auto clicker written in Rust</p>
    <div class="pills"><span class="pill">{{TAG}}</span><span class="pill">{{DATE}}</span><span class="pill">{{COUNTTEXT}}</span></div>
  </div>
</header>
<main><div class="wrap">
  {{PLAIN}}
  <section class="card">
    <h2>Technical changes</h2>
    <p class="muted">Commit list for developers. Range: {{RANGE}}</p>
    {{COMMITS}}
  </section>
  <section class="card">
    <h2>Download</h2>
    <div class="dl">
      <div><strong>File:</strong> <code>{{ZIP}}</code></div>
      <div><strong>SHA-256:</strong> <code>{{HASH}}</code></div>
      <div class="muted">Extract and run <code>rusty_clicker.exe</code> (single exe, no installer).</div>
    </div>
    <div class="note"><strong>Windows SmartScreen:</strong> {{SMART}}</div>
  </section>
  <section class="card">
    <h2>Links</h2>
    <div class="links">
      <a class="btn" href="https://github.com/MrsRaptor/Rusty_Clicker/releases">Releases</a>
      <a class="btn alt" href="https://github.com/MrsRaptor/Rusty_Clicker/issues">Report an issue</a>
    </div>
  </section>
</div></main>
<footer>Rusty Clicker {{TAG}} &middot; generated {{DATE}}</footer>
<script>
(function () {
  var root = document.documentElement, btn = document.getElementById('theme');
  function label() { btn.textContent = root.getAttribute('data-theme') === 'dark' ? 'Light mode' : 'Dark mode'; }
  btn.addEventListener('click', function () {
    var next = root.getAttribute('data-theme') === 'dark' ? 'light' : 'dark';
    root.setAttribute('data-theme', next);
    try { localStorage.setItem('rc-theme', next); } catch (e) {}
    label();
  });
  label();
})();
</script>
</body>
</html>
'@
        $htmlOut = $htmlTemplate
        $map = [ordered]@{ '{{PLAIN}}' = $plainHtmlBlock; '{{COMMITS}}' = $commitHtml; '{{TAG}}' = (& $enc $tag); '{{DATE}}' = $date; '{{COUNTTEXT}}' = (& $enc $countText)
            '{{RANGE}}' = (& $enc $rangeText); '{{ZIP}}' = (& $enc $zipName); '{{HASH}}' = $hash; '{{SMART}}' = (& $enc $smart) }
        foreach ($k in $map.Keys) { $htmlOut = $htmlOut.Replace($k, [string]$map[$k]) }
        [IO.File]::WriteAllText((Join-Path $dist 'RELEASE_NOTES.html'), $htmlOut, (New-Object Text.UTF8Encoding($false)))
        Info "RELEASE_NOTES.html written"
    }
}
finally {
    if ($RestoreVersion -and -not $DryRun) {
        [IO.File]::WriteAllBytes($cargoToml, $origToml)
        if ($null -ne $origLock) { [IO.File]::WriteAllBytes($cargoLock, $origLock) }
        Write-Host "`nCargo.toml / Cargo.lock restored to original (-RestoreVersion)." -ForegroundColor Yellow
    }
}

Step "Done ($($script:warnings) warning(s)). Nothing was pushed, tagged or uploaded."
Write-Host @"

Manual steps (you do these on GitHub):
  1. Open dist\RELEASE_NOTES.html to preview; edit dist\RELEASE_NOTES.md if needed.
  2. git add -A; git commit -m "Release $tag"
  3. git tag $tag
  4. git push origin main --tags
  5. Open https://github.com/MrsRaptor/Rusty_Clicker/releases -> Draft a new release, choose tag $tag
  6. Attach dist\$zipName and dist\$zipName.sha256
  7. Paste the contents of dist\RELEASE_NOTES.md as the release body, publish.
  8. Verify: download the asset, check the hash, run the exe on a clean machine.
"@
