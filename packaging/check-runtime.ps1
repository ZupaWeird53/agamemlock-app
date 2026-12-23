# Fails when an executable needs the Visual C++ Redistributable (`BUG-42`).
#
#   .\packaging\check-runtime.ps1 target\release\agamemlock.exe [more.exe ...]
#
# VCRUNTIME140.dll and the libraries that come with it are not part of Windows,
# and a program that imports one does not start on a computer where nothing else
# has installed them. A computer that builds AgamemLock always has them, so
# starting the program there proves nothing. An imported DLL is named in the file
# in plain ASCII, which is what this looks for.
#
# `.cargo/config.toml` links the C runtime into the executables. This is the check
# that it did: a RUSTFLAGS variable, for one, replaces those flags without a word.

param(
    [Parameter(Mandatory = $true, ValueFromRemainingArguments = $true)]
    [string[]]$Executable
)

$ErrorActionPreference = "Stop"

foreach ($exe in $Executable) {
    if (-not (Test-Path -LiteralPath $exe)) { throw "Binary not found: $exe" }
    $bytes = [System.IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $exe).Path)
    # Latin-1: one character for every byte, so nothing is lost or joined.
    $text = [System.Text.Encoding]::GetEncoding(28591).GetString($bytes)
    $needed = [regex]::Matches($text, '(?i)\b(vcruntime|msvcp|concrt|vcomp)\d+\w*\.dll\b') |
        ForEach-Object { $_.Value } | Sort-Object -Unique
    if ($needed) {
        throw (
            "$exe needs $($needed -join ', '), which is not part of Windows: it would " +
            "not start on a computer without the Visual C++ Redistributable. The C " +
            "runtime has to be linked in, as .cargo\config.toml asks."
        )
    }
    Write-Host "    OK: $exe needs nothing but Windows" -ForegroundColor Green
}
