<#
.SYNOPSIS
  Pre-push leak check for LUNA Focus Fader repository.
  Scans git-tracked and untracked non-ignored files for secrets, keys, tokens,
  and machine-specific private paths.
#>

[CmdletBinding()]
param()

$ErrorActionPreference = "Stop"

# Not from git output: PowerShell garbles non-ASCII paths there.
$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

$Issues = New-Object System.Collections.Generic.List[string]

try {
    $Files = git ls-files --cached --others --exclude-standard

    $ForbiddenFilePatterns = @(
        '\.key$',
        '\.pem$',
        '\.p12$',
        '\.pfx$',
        '^\.env($|\.)',
        'id_rsa',
        'id_ed25519',
        'secrets?\.(json|ya?ml|toml)$'
    )

    $ContentRules = @(
        @{ Name = "Private key header"; Pattern = '-----BEGIN [A-Z ]*PRIVATE KEY-----' },
        @{ Name = "Tauri minisign secret key"; Pattern = 'untrusted comment:\s*minisign (encrypted )?secret key' },
        @{ Name = "GitHub token"; Pattern = '(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}' },
        @{ Name = "AWS access key"; Pattern = 'AKIA[0-9A-Z]{16}' },
        @{ Name = "OpenAI / Anthropic / Slack token"; Pattern = 'sk-[A-Za-z0-9]{20,}|xox[baprs]-[A-Za-z0-9-]{10,}' },
        @{ Name = "Hardcoded Windows user path"; Pattern = '[A-Za-z]:\\Users\\[A-Za-z0-9._-]+\\' },
        @{ Name = "Hardcoded Linux/macOS home path"; Pattern = '(/home/[a-zA-Z0-9._-]+/|/Users/[a-zA-Z0-9._-]+/)' },
        @{ Name = "Hardcoded local D: workspace path"; Pattern = 'D:\\05_' }
    )

    foreach ($RelPath in $Files) {
        if (-not (Test-Path -LiteralPath $RelPath -PathType Leaf)) { continue }

        foreach ($Pat in $ForbiddenFilePatterns) {
            if ($RelPath -match $Pat) {
                $Issues.Add("FORBIDDEN FILE: $RelPath (matches $Pat)")
            }
        }

        # Skip check scripts themselves and binary assets
        if ($RelPath -match '(check_leaks\.(ps1|sh)|\.(png|ico|jpg|jpeg|webp|woff2?|zip|exe|msi))$') {
            continue
        }

        $Lines = Get-Content -LiteralPath $RelPath -ErrorAction SilentlyContinue
        if ($null -eq $Lines) { continue }

        for ($i = 0; $i -lt $Lines.Count; $i++) {
            $Line = $Lines[$i]
            foreach ($Rule in $ContentRules) {
                if ($Line -match $Rule.Pattern) {
                    $LineNo = $i + 1
                    $Issues.Add("[$($Rule.Name)] ${RelPath}:${LineNo}")
                }
            }
        }
    }

    if ($Issues.Count -gt 0) {
        Write-Host "LEAK CHECK FAILED ($($Issues.Count) issue(s) found):" -ForegroundColor Red
        foreach ($Item in $Issues) {
            Write-Host "  - $Item" -ForegroundColor Red
        }
        exit 1
    }

    Write-Host "LEAK CHECK PASSED: No secrets, keys, or private local paths detected." -ForegroundColor Green
    exit 0
}
finally {
    Pop-Location
}
