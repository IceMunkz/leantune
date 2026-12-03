<#
.SYNOPSIS
    Writes a ready-to-send antivirus false-positive kit for one Leantune release.

.DESCRIPTION
    Looks up the release installer's name, size and SHA-256 (from the GitHub
    release, or from a local file given with -Installer), checks whether GitHub
    has a build provenance attestation for it, and writes
    false-positives/<version>.md: per vendor, the subject, the message, where to
    send it and a mailto: link.

    It never sends, submits or uploads anything. It only writes that one local
    file and prints its path. false-positives/ is gitignored.

.PARAMETER Version
    Release version, like 0.6.0. Default: the version in Cargo.toml's
    [workspace.package].

.PARAMETER Installer
    Path to a local installer to hash instead of reading the release asset.

.PARAMETER Vendors
    Only these vendors (the engines that flag this version on VirusTotal).
    Add a detection name with "=": -Vendors 'Sophos=Generic ML PUA (PUA)',Ikarus
    Under "powershell -File", pass one string with commas or semicolons
    between vendors. Default: every vendor in the list below.

.PARAMETER Force
    Overwrite an existing kit for this version (it may hold your notes).

.EXAMPLE
    .\scripts\false-positive-kit.ps1 -Version 0.6.0 -Vendors 'Sophos,Ikarus=Trojan.Hijacker,G DATA'
#>
[CmdletBinding()]
param(
    [string]$Version,
    [string]$Installer,
    [string[]]$Vendors,
    [switch]$Force
)

# ---------------------------------------------------------------------------
# Vendor list. Edit here. Contacts come from VirusTotal's public list:
# https://docs.virustotal.com/docs/false-positive-contacts
#   Name    - vendor name as shown in the kit
#   Aliases - other spellings accepted by -Vendors (VirusTotal engine names)
#   Channel - 'email' or 'web form'
#   Contact - email address or web form URL
#   Notes   - anything to remember for this vendor
# ---------------------------------------------------------------------------
$VendorList = @(
    @{ Name = 'CrowdStrike Falcon'; Aliases = @('CrowdStrike');   Channel = 'email';    Contact = 'VTscanner@crowdstrike.com';     Notes = 'Rarely replies, but acts on the recheck.' }
    @{ Name = 'Cynet';              Aliases = @();                Channel = 'email';    Contact = 'soc@cynet.com';                 Notes = 'Rarely replies, but acts on the recheck.' }
    @{ Name = 'G DATA';             Aliases = @('GData', 'G-Data'); Channel = 'web form'; Contact = 'https://www.gdata.de/help/en/general/GeneralInformation/submitFileAppURL/'; Notes = 'Attach the installer. The form has a captcha you must tick yourself.' }
    @{ Name = 'Google';             Aliases = @();                Channel = 'email';    Contact = 'google-at-virustotal@google.com'; Notes = '' }
    @{ Name = 'Ikarus';             Aliases = @();                Channel = 'email';    Contact = 'fp@ikarus.at';                  Notes = '' }
    @{ Name = 'MaxSecure';          Aliases = @('Max Secure');    Channel = 'email';    Contact = 'tech@maxpcsecure.com';          Notes = 'Rarely replies, but acts on the recheck.' }
    @{ Name = 'SecureAge';          Aliases = @('SecureAge APEX'); Channel = 'web form'; Contact = 'https://www.secureage.com/contact-us'; Notes = 'Contact form. Attach the installer. Rarely replies, but acts on the recheck.' }
    @{ Name = 'Sophos';             Aliases = @();                Channel = 'email';    Contact = 'samples@sophos.com';            Notes = '' }
    @{ Name = 'Tencent';            Aliases = @();                Channel = 'email';    Contact = 'TAVfp@tencent.com';             Notes = '' }
    @{ Name = 'Trapmine';           Aliases = @();                Channel = 'email';    Contact = 'fp@trapmine.com';               Notes = 'Rarely replies, but acts on the recheck.' }
    @{ Name = 'Varist';             Aliases = @();                Channel = 'email';    Contact = 'virus@avsubmit.com';            Notes = 'Rarely replies, but acts on the recheck.' }
    @{ Name = 'WithSecure';         Aliases = @('F-Secure');      Channel = 'email';    Contact = 'vsamples@f-secure.com';         Notes = 'Their web form needs a business account, so email instead.' }
)

$Repo = 'IceMunkz/leantune'
$RepoUrl = 'https://github.com/' + $Repo
$Placeholder = '[detection name]'

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Inv = [Globalization.CultureInfo]::InvariantCulture

function Get-GhPath {
    $cmd = Get-Command gh -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $fallback = Join-Path $env:ProgramFiles 'GitHub CLI\gh.exe'
    if (Test-Path $fallback) { return $fallback }
    return $null
}

# Runs gh and returns @{ Ok; Out }. PowerShell 5.1 turns native stderr into
# errors under 'Stop', so relax it just for this call.
function Invoke-Gh {
    param([string[]]$GhArgs)
    if (-not $script:Gh) { return @{ Ok = $false; Out = 'gh (GitHub CLI) not found' } }
    $old = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $raw = & $script:Gh @GhArgs 2>&1
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $old
    }
    $lines = @($raw | ForEach-Object { "$_" })
    return @{ Ok = ($code -eq 0); Out = ($lines -join "`n") }
}

function Get-NormalName([string]$s) {
    return ($s.ToLowerInvariant() -replace '[^a-z0-9]', '')
}

function Find-Vendor([string]$wanted) {
    $w = Get-NormalName $wanted
    if (-not $w) { return $null }
    foreach ($v in $VendorList) {
        $names = @($v.Name) + @($v.Aliases)
        foreach ($n in $names) {
            if ((Get-NormalName $n) -eq $w) { return $v }
        }
    }
    $hits = @($VendorList | Where-Object { (Get-NormalName $_.Name).StartsWith($w) })
    if ($hits.Count -eq 1) { return $hits[0] }
    return $null
}

function Format-Size([long]$bytes) {
    $mb = [string]::Format($Inv, '{0:0.00}', ($bytes / 1MB))
    $exact = [string]::Format($Inv, '{0:N0}', $bytes)
    return "$mb MB ($exact bytes)"
}

# --- Version ---------------------------------------------------------------
if (-not $Version) {
    $cargo = Join-Path $RepoRoot 'Cargo.toml'
    $inSection = $false
    foreach ($line in [IO.File]::ReadAllLines($cargo)) {
        if ($line -match '^\s*\[(.+)\]\s*$') { $inSection = ($Matches[1].Trim() -eq 'workspace.package'); continue }
        if ($inSection -and $line -match '^\s*version\s*=\s*"([^"]+)"') { $Version = $Matches[1]; break }
    }
    if (-not $Version) { throw "No version found in [workspace.package] of $cargo. Pass -Version." }
}
$Version = $Version.TrimStart('v', 'V')
if ($Version -notmatch '^\d+\.\d+\.\d+([-+][0-9A-Za-z.-]+)?$') { throw "'$Version' doesn't look like a version (X.Y.Z)." }
$Tag = 'v' + $Version

$script:Gh = Get-GhPath

# --- Release asset ---------------------------------------------------------
$asset = $null
$isDraft = $false
$releaseNote = ''
$view = Invoke-Gh @('release', 'view', $Tag, '--repo', $Repo, '--json', 'assets,isDraft')
if ($view.Ok) {
    $rel = $view.Out | ConvertFrom-Json
    $isDraft = [bool]$rel.isDraft
    $asset = @($rel.assets | Where-Object { $_.name -like '*-setup.exe' }) | Select-Object -First 1
    if ($asset) {
        $asset = @{ Name = $asset.name; Size = [long]$asset.size; Digest = "$($asset.digest)"; Url = $asset.url }
    }
} else {
    # 'release view' can miss drafts; look through the release list instead.
    $api = Invoke-Gh @('api', "repos/$Repo/releases?per_page=30")
    if ($api.Ok) {
        $rel = @($api.Out | ConvertFrom-Json) | Where-Object { $_.tag_name -eq $Tag } | Select-Object -First 1
        if ($rel) {
            $isDraft = [bool]$rel.draft
            $a = @($rel.assets | Where-Object { $_.name -like '*-setup.exe' }) | Select-Object -First 1
            if ($a) {
                $digest = ''
                if ($a.PSObject.Properties['digest']) { $digest = "$($a.digest)" }
                $asset = @{ Name = $a.name; Size = [long]$a.size; Digest = $digest; Url = $a.browser_download_url }
            }
        }
    }
    if (-not $asset) { $releaseNote = $view.Out }
}

# --- The file --------------------------------------------------------------
if ($Installer) {
    if (-not (Test-Path -LiteralPath $Installer -PathType Leaf)) { throw "Installer not found: $Installer" }
    $item = Get-Item -LiteralPath $Installer
    $FileName = $item.Name
    $FileSize = [long]$item.Length
    $Sha = (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash.ToUpperInvariant()
    $Source = "local file $($item.FullName)"
    if ($asset -and $asset.Digest -match '^sha256:([0-9a-fA-F]{64})$') {
        if ($Matches[1].ToUpperInvariant() -ne $Sha) {
            Write-Warning "This file's SHA-256 differs from the $Tag release asset ($($asset.Name)). The kit will describe the local file."
        }
    }
} else {
    if (-not $asset) {
        $why = ''
        if ($releaseNote) { $why = " (gh: $releaseNote)" }
        throw "No installer found on the $Tag release$why. If the release is still building, wait for its draft, or pass -Installer <path>."
    }
    if (-not ($asset.Digest -match '^sha256:([0-9a-fA-F]{64})$')) {
        throw "The $Tag release asset $($asset.Name) has no SHA-256 digest. Download it and pass -Installer <path>."
    }
    $Sha = $Matches[1].ToUpperInvariant()
    $FileName = $asset.Name
    $FileSize = $asset.Size
    $Source = "GitHub release $Tag"
    if ($isDraft) { $Source += ' (draft)' }
}
$ShaLower = $Sha.ToLowerInvariant()
$VtUrl = "https://www.virustotal.com/gui/file/$ShaLower"
$ReleaseUrl = "$RepoUrl/releases/tag/$Tag"

# --- Build provenance ------------------------------------------------------
$att = Invoke-Gh @('api', "repos/$Repo/attestations/sha256:$ShaLower", '--jq', '.attestations | length')
$Attested = $false
if ($att.Ok -and $att.Out.Trim() -match '^\d+$' -and [int]$att.Out.Trim() -gt 0) { $Attested = $true }

# --- Vendors ---------------------------------------------------------------
$Selected = @()
if ($Vendors) {
    $entries = @($Vendors | ForEach-Object { $_ -split '[,;]' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    $unknown = @()
    foreach ($e in $entries) {
        $name = $e
        $det = ''
        $eq = $e.IndexOf('=')
        if ($eq -ge 0) { $name = $e.Substring(0, $eq).Trim(); $det = $e.Substring($eq + 1).Trim() }
        $v = Find-Vendor $name
        if (-not $v) { $unknown += $name; continue }
        $existing = @($Selected | Where-Object { $_.Vendor.Name -eq $v.Name })
        if ($existing.Count -gt 0) {
            if ($det) { $existing[0].Detection = $det }
            continue
        }
        $Selected += @{ Vendor = $v; Detection = $det }
    }
    if ($unknown.Count -gt 0) {
        $known = ($VendorList | ForEach-Object { $_.Name }) -join ', '
        throw "Unknown vendor(s): $($unknown -join ', '). Known: $known. Add new ones to the list at the top of this script."
    }
} else {
    $Selected = @($VendorList | ForEach-Object { @{ Vendor = $_; Detection = '' } })
}

# --- Message ---------------------------------------------------------------
$Subject = "False positive - $FileName (SHA-256 $($Sha.Substring(0, 8))...)"

$intro = 'Leantune is a free, open-source (GPL-3.0) Windows optimization utility. The full source, build scripts and installer are public at ' + $RepoUrl + '.'
if ($Attested) {
    $buildText = @(
        ($intro + ' The installer is an unsigned NSIS package, built by GitHub Actions from the public repo, with build provenance attested; verify with:')
        ''
        "    gh attestation verify $FileName --repo $Repo"
    )
} else {
    $buildText = @(
        ($intro + ' The installer is an unsigned NSIS package built from that public repository.')
    )
}

function Get-Body([string]$detection) {
    if (-not $detection) { $detection = $Placeholder }
    $lines = @(
        'Hello,'
        ''
        "Your engine ($detection) flags this file as malicious. It is a false positive."
        ''
        "- File: $FileName"
        "- Size: $(Format-Size $FileSize)"
        "- SHA-256: $Sha"
        "- VirusTotal: $VtUrl"
        "- Release: $ReleaseUrl"
        ''
    ) + $buildText + @(
        ''
        'It applies documented Windows registry/performance tweaks, backs up every change and can undo them. It has no payload, no C2 and no persistence beyond a user-visible scheduled task.'
        ''
        'This detection appears to be a heuristic/ML false positive triggered by an unsigned installer that edits the registry and requests elevation. Please re-scan and allow-list it. Happy to provide anything further.'
        ''
        'Thank you,'
        'Leantune maintainer'
    )
    return $lines
}

function Get-MailTo([string]$to, [string]$subject, [string[]]$bodyLines) {
    $body = $bodyLines -join "`r`n"
    return 'mailto:' + $to + '?subject=' + (ConvertTo-UrlPart $subject) + '&body=' + (ConvertTo-UrlPart $body)
}

# Percent-encodes everything but A-Z a-z 0-9 - . _ ~ (so the link also survives
# inside a Markdown link, which ends at the first ')').
function ConvertTo-UrlPart([string]$s) {
    $sb = New-Object System.Text.StringBuilder
    foreach ($b in [Text.Encoding]::UTF8.GetBytes($s)) {
        $c = [char]$b
        if (($b -lt 128) -and ($c -match '[A-Za-z0-9\-._~]')) { [void]$sb.Append($c) }
        else { [void]$sb.Append('%' + $b.ToString('X2')) }
    }
    return $sb.ToString()
}

# --- Kit -------------------------------------------------------------------
$today = (Get-Date).ToString('yyyy-MM-dd', $Inv)
$md = New-Object System.Collections.Generic.List[string]
$add = { param($s) $md.Add($s) }

& $add "# False-positive kit - Leantune $Version"
& $add ''
& $add "Made $today by ``scripts/false-positive-kit.ps1``. Nothing has been sent: you send"
& $add 'the emails and fill in the web forms yourself. This file is gitignored, so'
& $add 'it is a safe place for your own notes.'
& $add ''
& $add '## The file'
& $add ''
& $add "- **Name:** ``$FileName``"
& $add "- **SHA-256:** ``$Sha``"
& $add "- **Size:** $(Format-Size $FileSize)"
& $add "- **VirusTotal:** $VtUrl"
& $add "- **Release:** $ReleaseUrl"
& $add "- **Read from:** $Source"
if ($Attested) {
    & $add "- **Build provenance:** attested by GitHub Actions (``gh attestation verify $FileName --repo $Repo``)"
} else {
    & $add '- **Build provenance:** no attestation found for this hash, so the message does not claim one'
}
if ($isDraft) {
    & $add ''
    & $add '**The release is still a draft.** Publish it before sending, or the release'
    & $add 'link in the message will not work for the vendors.'
}
& $add ''
& $add '## Steps'
& $add ''
& $add '1. Open the VirusTotal link above. If it has no result yet, upload the installer there.'
& $add '2. Note which engines flag it and their detection names. Drop vendors that pass it'
& $add '   (re-run the script with `-Vendors`), and fill in each `[detection name]` below.'
& $add '3. Send each email (the mailto link opens your mail app with it filled in) and fill in'
& $add '   each web form with the same text, attaching the installer.'
& $add '4. After a few days, click **Reanalyze** on VirusTotal and check the count dropped.'
& $add ''
& $add '## Vendors'
& $add ''
& $add '| Done | Vendor | Detection name | Channel | Send to |'
& $add '|---|---|---|---|---|'
foreach ($s in $Selected) {
    $det = $s.Detection
    if (-not $det) { $det = $Placeholder }
    & $add "| [ ] | $($s.Vendor.Name) | $det | $($s.Vendor.Channel) | $($s.Vendor.Contact) |"
}

foreach ($s in $Selected) {
    $v = $s.Vendor
    $body = Get-Body $s.Detection
    & $add ''
    & $add "## $($v.Name)"
    & $add ''
    if ($v.Channel -eq 'email') {
        & $add "- **Channel:** email to ``$($v.Contact)``"
        & $add "- **Open in mail app:** [mailto link]($(Get-MailTo $v.Contact $Subject $body))"
    } else {
        & $add "- **Channel:** web form at $($v.Contact)"
    }
    if (-not $s.Detection) { & $add '- **Detection name:** fill in from VirusTotal before sending' }
    if ($v.Notes) { & $add "- **Notes:** $($v.Notes)" }
    & $add ''
    & $add 'Subject:'
    & $add ''
    & $add '```text'
    & $add $Subject
    & $add '```'
    & $add ''
    & $add 'Message:'
    & $add ''
    & $add '```text'
    foreach ($l in $body) { & $add $l }
    & $add '```'
}
& $add ''
& $add '## Notes'
& $add ''
& $add ''

$outDir = Join-Path $RepoRoot 'false-positives'
$outFile = Join-Path $outDir "$Version.md"
if ((Test-Path -LiteralPath $outFile) -and -not $Force) {
    throw "$outFile already exists and may hold your notes. Pass -Force to overwrite it."
}
if (-not (Test-Path -LiteralPath $outDir)) { New-Item -ItemType Directory -Path $outDir | Out-Null }
[IO.File]::WriteAllText($outFile, (($md -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding $false))

Write-Host "File:     $FileName"
Write-Host "SHA-256:  $Sha"
Write-Host "Source:   $Source"
if ($Attested) { Write-Host 'Provenance: attested' } else { Write-Host 'Provenance: no attestation found (message leaves it out)' }
if ($isDraft) { Write-Warning "The $Tag release is still a draft. Publish it before sending." }
$missing = @($Selected | Where-Object { -not $_.Detection } | ForEach-Object { $_.Vendor.Name })
if ($missing.Count -gt 0) { Write-Host "Fill in the detection name for: $($missing -join ', ')" }
Write-Host 'Nothing was sent or uploaded. Kit written to:'
Write-Output $outFile
exit 0
