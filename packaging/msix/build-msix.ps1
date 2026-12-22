# ============================================================
# AgamemLock — MSIX package build (Microsoft Store channel)
#
# Usage:
#   .\packaging\msix\build-msix.ps1                       # x86-64
#   .\packaging\msix\build-msix.ps1 -Architecture arm64
#   .\packaging\msix\build-msix.ps1 -SignForLocalTest     # also: install locally
#
# Produces  dist\msix\AgamemLock-<version>-<arch>.msix
#
# ------------------------------------------------------------
# WHAT THIS CHANNEL IS
#
# The Microsoft Store is the only release channel (REL-01). A packaged
# AgamemLock is a different program from the plain agamemlock.exe in one
# respect that matters more than any other: `GetCurrentPackageFamilyName`
# succeeds, so `platform::vault_dir` resolves down the LocalState branch and the
# vault lives under %LOCALAPPDATA%\Packages\<family>\LocalState. The plain
# executable, run directly, resolves the %APPDATA% branch. Those are two
# different folders holding two different vaults, and a run of one proves
# nothing about the other.
#
# Four things can only be tested here, by hand on Windows:
#   * the vault directory resolving to LocalState,
#   * screen-capture exclusion inside the container,
#   * the platform crypto provider (TPM binding) under package identity,
#   * the single-instance mutex in the `Global\` namespace under package identity.
# ------------------------------------------------------------
# SIGNING. The certificate this script can create is EPHEMERAL, SELF-SIGNED,
# and exists for exactly one purpose: making a package installable on this
# machine so the four checks above can be performed. It is not release signing:
# the Store signs the package with the Partner Center identity on submission,
# and nothing else in this project signs anything.
#
# WHAT THE PACKAGE CARRIES: agamemlock.exe, the generated tile images, and the
# licence files that must travel with it — LICENSE (the GPL-3.0 text) and
# COPYRIGHT (the notice and the section 7 additional terms), which the GPL
# asks for, THIRD-PARTY-NOTICES.txt (the same file the About page's Licences
# view shows: src/notices) and assets\fonts\OFL.txt
# (release::every_statement_of_the_licence_agrees).
# It does NOT carry agamemlock-decrypt.exe: the emergency decryptor is not
# part of the Store package (REL-01); anyone can build it from the source.
# ============================================================

param(
    [ValidateSet("x64", "arm64")]
    [string]$Architecture = "x64",

    # Create a throwaway self-signed certificate, sign the package with it, and
    # leave it in the current user's store long enough to install. Requires an
    # elevated shell. Off by default: an unsigned .msix is the right artefact
    # to hand to Partner Center.
    [switch]$SignForLocalTest
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $RepoRoot

# The one parser of the version: Cargo.toml's [package] table, nothing else.
function Get-CrateVersion {
    param([string]$CargoToml)
    if (-not (Test-Path $CargoToml)) { throw "Cargo.toml not found at $CargoToml" }
    $inPackage = $false
    $found = @()
    foreach ($line in (Get-Content -LiteralPath $CargoToml)) {
        $trimmed = $line.Trim()
        if ($trimmed -match '^\[(.+)\]$') { $inPackage = ($Matches[1] -eq 'package'); continue }
        if ($inPackage -and $trimmed -match '^version\s*=\s*"([^"]+)"\s*$') { $found += $Matches[1] }
    }
    if ($found.Count -ne 1) {
        throw "Expected exactly one [package] version in $CargoToml, found $($found.Count)."
    }
    return $found[0]
}

# Resize assets\icons\agamemlock_512.png into the sizes the manifest names.
#
# Generated rather than committed so there is one piece of artwork in this
# repository and every derived size comes from it. If certification asks for a
# size or a scale variant that is not here, add it to $sizes — the manifest does
# not have to change unless the *set* of named assets changes.
function New-MsixAssets {
    param([string]$SourcePng, [string]$OutDir)

    Add-Type -AssemblyName System.Drawing
    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

    $sizes = @{
        "Square44x44Logo.png"   = @(44, 44)
        "Square150x150Logo.png" = @(150, 150)
        "Wide310x150Logo.png"   = @(310, 150)
        "StoreLogo.png"         = @(50, 50)
    }

    $src = [System.Drawing.Image]::FromFile((Resolve-Path -LiteralPath $SourcePng).Path)
    try {
        foreach ($name in $sizes.Keys) {
            $w, $h = $sizes[$name]
            $bmp = New-Object System.Drawing.Bitmap $w, $h
            try {
                $g = [System.Drawing.Graphics]::FromImage($bmp)
                try {
                    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                    $g.Clear([System.Drawing.Color]::Transparent)
                    # Letterboxed, not stretched: the wide tile is 310x150 and a
                    # stretched square logo on it looks like a mistake.
                    $scale = [Math]::Min($w / $src.Width, $h / $src.Height)
                    $dw = [int]($src.Width * $scale)
                    $dh = [int]($src.Height * $scale)
                    $g.DrawImage($src, [int](($w - $dw) / 2), [int](($h - $dh) / 2), $dw, $dh)
                } finally { $g.Dispose() }
                # Resolved, as the manifest write below is: .NET resolves a
                # relative path against the process's directory, which
                # Push-Location does not change, so a run started anywhere but
                # the repository root saved the tiles somewhere else or failed.
                $tile = Join-Path (Resolve-Path -LiteralPath $OutDir).Path $name
                $bmp.Save($tile, [System.Drawing.Imaging.ImageFormat]::Png)
            } finally { $bmp.Dispose() }
        }
    } finally { $src.Dispose() }
}

try {
    $Version = Get-CrateVersion -CargoToml (Join-Path $RepoRoot "Cargo.toml")

    # The Store version is four-part. The first three come from Cargo.toml; the
    # fourth is 0 — see the assumptions block in AppxManifest.xml, which says
    # plainly that this is an owner check rather than a fact this repository
    # can vouch for.
    $PackageVersion = "$Version.0"

    Write-Host ""
    Write-Host "  AgamemLock v$Version - MSIX ($Architecture)" -ForegroundColor Cyan
    Write-Host "  (version read from Cargo.toml)" -ForegroundColor DarkGray
    Write-Host ""

    # ------------------------------------------------------------
    # [1/5] The Partner Center gate.
    #
    # This runs FIRST, before anything is compiled, because the one thing worse
    # than failing is failing after twelve minutes of LTO.
    # ------------------------------------------------------------
    Write-Host "[1/5] Checking package identity..." -ForegroundColor Yellow

    $ManifestPath = Join-Path $PSScriptRoot "AppxManifest.xml"
    $ManifestText = Get-Content -LiteralPath $ManifestPath -Raw

    # Each placeholder, and the exact Partner Center field it comes from.
    $Placeholders = [ordered]@{
        "__PARTNER_CENTER_PACKAGE_IDENTITY_NAME__" =
            "Package/Identity/Name  --  Partner Center > your app > Product management > Product identity"
        "__PARTNER_CENTER_PACKAGE_IDENTITY_PUBLISHER__" =
            "Package/Identity/Publisher  --  same page. A full DN, e.g. CN=<GUID>. Must match the Store certificate exactly."
        "__PARTNER_CENTER_PUBLISHER_DISPLAY_NAME__" =
            "Package/Properties/PublisherDisplayName  --  same page. The name shown on the listing and the install prompt."
    }

    $unresolved = $Placeholders.Keys | Where-Object { $ManifestText.Contains($_) }
    if ($unresolved) {
        $lines = foreach ($p in $unresolved) { "  $p`n      <- $($Placeholders[$p])" }
        throw (
            "This package has no identity yet.`n`n" +
            "packaging\msix\AppxManifest.xml still contains " +
            "$($unresolved.Count) placeholder(s). Each one is a value only the " +
            "owner's Partner Center account can supply:`n`n" +
            ($lines -join "`n") +
            "`n`nReplace them in AppxManifest.xml and run this again.`n" +
            "Do NOT invent values to get a build: a package built under an " +
            "identity that is not the owner's installs to a LocalState folder " +
            "no later build can find, and is rejected on submission."
        )
    }
    Write-Host "    OK: no unresolved identity placeholders" -ForegroundColor Green

    # ------------------------------------------------------------
    # [2/5] Tooling.
    # ------------------------------------------------------------
    Write-Host "[2/5] Locating the Windows SDK packaging tools..." -ForegroundColor Yellow
    $makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter "makeappx.exe" -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match '\\x64\\' } |
        Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $makeappx) {
        throw ("makeappx.exe not found. Install the Windows 10/11 SDK " +
               "(the 'Windows SDK Signing Tools for Desktop Apps' component).")
    }
    Write-Host "    OK: $($makeappx.FullName)" -ForegroundColor Green

    # ------------------------------------------------------------
    # [3/5] Build the release binaries for this architecture.
    # ------------------------------------------------------------
    $Triple = if ($Architecture -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
    Write-Host "[3/5] Building release binaries for $Triple..." -ForegroundColor Yellow
    cargo build --release --frozen --target $Triple
    if ($LASTEXITCODE -ne 0) { throw "Cargo build failed with exit code $LASTEXITCODE" }

    # `BUG-42`: the package carries no DLL and names no framework package, so the
    # application has to start with what Windows itself has.
    & "packaging\check-runtime.ps1" "target\$Triple\release\agamemlock.exe"

    # ------------------------------------------------------------
    # [4/5] Lay out the package.
    # ------------------------------------------------------------
    Write-Host "[4/5] Staging the package layout..." -ForegroundColor Yellow
    $Layout = "dist\msix\layout-$Architecture"
    if (Test-Path $Layout) { Remove-Item $Layout -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $Layout | Out-Null

    # The application, and nothing else from target\: the decryptor stays out
    # of the package (owner-only, REL-01).
    $built = "target\$Triple\release\agamemlock.exe"
    if (-not (Test-Path $built)) { throw "Binary not found: $built" }
    Copy-Item $built (Join-Path $Layout "agamemlock.exe") -Force
    Write-Host "    OK: agamemlock.exe" -ForegroundColor Green

    # The licence files, at the package root. AgamemLock is GPL-3.0-only:
    # LICENSE is the GPL text and COPYRIGHT the notice with the section 7
    # additional terms, and the GPL asks that a copy of the licence travel with
    # the program. THIRD-PARTY-NOTICES.txt is the very file compiled into the
    # About page's Licences view (src/notices), so the two cannot differ; it
    # and OFL.txt are generated from vendor\ and checked by the test suite.
    foreach ($notice in @("LICENSE", "COPYRIGHT", "THIRD-PARTY-NOTICES.txt", "assets\fonts\OFL.txt")) {
        if (-not (Test-Path $notice)) { throw "Licence file not found: $notice" }
        Copy-Item $notice (Join-Path $Layout (Split-Path $notice -Leaf)) -Force
        Write-Host "    OK: $(Split-Path $notice -Leaf)" -ForegroundColor Green
    }

    New-MsixAssets -SourcePng "assets\icons\agamemlock_512.png" -OutDir (Join-Path $Layout "Assets")
    Write-Host "    OK: Assets\ (generated from assets\icons\agamemlock_512.png)" -ForegroundColor Green

    # Version and architecture are substituted into a copy; the manifest in the
    # repository keeps its placeholders so the gate above cannot be defeated by
    # a build that happened to run once.
    $msixArch = if ($Architecture -eq "arm64") { "arm64" } else { "x64" }
    $staged = $ManifestText.Replace("__VERSION__", $PackageVersion).Replace("__ARCHITECTURE__", $msixArch)
    [System.IO.File]::WriteAllText(
        (Join-Path (Resolve-Path -LiteralPath $Layout).Path "AppxManifest.xml"),
        $staged,
        (New-Object System.Text.UTF8Encoding $false)
    )
    Write-Host "    OK: AppxManifest.xml (version $PackageVersion, $msixArch)" -ForegroundColor Green

    # ------------------------------------------------------------
    # [5/5] Pack.
    # ------------------------------------------------------------
    Write-Host "[5/5] Packing..." -ForegroundColor Yellow
    $Msix = "dist\msix\AgamemLock-$Version-$Architecture.msix"
    if (Test-Path $Msix) { Remove-Item $Msix -Force }
    & $makeappx.FullName pack /d $Layout /p $Msix /o
    if ($LASTEXITCODE -ne 0) { throw "makeappx failed with exit code $LASTEXITCODE" }
    Write-Host "    OK: $Msix" -ForegroundColor Green

    if ($SignForLocalTest) {
        # ----------------------------------------------------------------
        # EPHEMERAL, SELF-SIGNED, LOCAL VALIDATION ONLY.
        #
        # Windows will not install an unsigned MSIX, so the packaged-mode pass
        # in the owner's release checklist (kept outside this repository) needs
        # *a* signature. This is that signature
        # and nothing else: a certificate generated in this run, valid for a
        # day, trusted only because the machine performing the test put it in
        # its own root store, and removed again by the checklist's last step.
        #
        # It is not release signing. The package submitted to Partner Center
        # is the UNSIGNED one built above — the Store signs it with the
        # publisher identity.
        # ----------------------------------------------------------------
        Write-Host ""
        Write-Host "Signing for LOCAL VALIDATION ONLY (ephemeral self-signed cert)..." -ForegroundColor Yellow

        $subject = ([xml]$staged).Package.Identity.Publisher
        $cert = New-SelfSignedCertificate `
            -Type Custom -Subject $subject `
            -KeyUsage DigitalSignature -FriendlyName "AgamemLock LOCAL TEST ONLY" `
            -CertStoreLocation "Cert:\CurrentUser\My" `
            -NotAfter (Get-Date).AddDays(1) `
            -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")

        # Every x64 signtool the SDK has, newest SDK version first — sorted by
        # version, not by name — and the first that signs is the one used.
        # Not simply the newest: on the owner's machine (2026-12-17) the
        # 10.0.28000.0 signtool answered "This file format cannot be signed
        # because it is not recognized" for this very package, and the
        # 10.0.26100.0 one beside it signed it at once.
        $signtools = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" -ErrorAction SilentlyContinue |
            Sort-Object { [version]$_.Directory.Parent.Name } -Descending
        if (-not $signtools) { throw "signtool.exe not found; install the Windows SDK signing tools." }

        $signed = $false
        foreach ($signtool in $signtools) {
            & $signtool.FullName sign /fd SHA256 /sha1 $cert.Thumbprint $Msix
            if ($LASTEXITCODE -eq 0) { $signed = $true; break }
            Write-Host "    $($signtool.FullName) did not sign it; trying the next SDK version" -ForegroundColor DarkYellow
        }
        if (-not $signed) { throw "signtool failed with every installed SDK version" }

        Write-Host "    OK: signed with $($cert.Thumbprint)" -ForegroundColor Green
        Write-Host ""
        Write-Host "  To install for testing (elevated):" -ForegroundColor Gray
        Write-Host "    Export-Certificate -Cert Cert:\CurrentUser\My\$($cert.Thumbprint) -FilePath local-test.cer" -ForegroundColor Gray
        Write-Host "    Import-Certificate -FilePath local-test.cer -CertStoreLocation Cert:\LocalMachine\Root" -ForegroundColor Gray
        Write-Host "    Add-AppxPackage $Msix" -ForegroundColor Gray
        Write-Host ""
        Write-Host "  REMOVE BOTH afterwards — the checklist's last step:" -ForegroundColor Yellow
        Write-Host "    Remove-AppxPackage <package full name>" -ForegroundColor Gray
        Write-Host "    Remove-Item Cert:\LocalMachine\Root\$($cert.Thumbprint)" -ForegroundColor Gray
        Write-Host "    Remove-Item Cert:\CurrentUser\My\$($cert.Thumbprint)" -ForegroundColor Gray
        Write-Host "    Remove-Item local-test.cer" -ForegroundColor Gray
    } else {
        Write-Host ""
        Write-Host "  The package is UNSIGNED, which is what Partner Center wants." -ForegroundColor DarkGray
        Write-Host "  For a local packaged-mode pass, re-run with -SignForLocalTest." -ForegroundColor DarkGray
    }
    Write-Host ""
}
finally {
    Pop-Location
}
