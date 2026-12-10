# Install ptcg from the GitHub Release (Windows PowerShell / PowerShell 7).
#
#   irm https://raw.githubusercontent.com/Ryodkama/ptcg-ai-toolkit/main/install.ps1 | iex
#
# Uses gh (GitHub CLI) when it is logged in (works for a private repository),
# otherwise downloads the public release over HTTPS.
# Environment variables:
#   PTCG_REPO         repository (default Ryodkama/ptcg-ai-toolkit)
#   PTCG_VERSION      release tag, e.g. v0.1.0 (default: latest)
#   PTCG_INSTALL_DIR  install folder (default %LOCALAPPDATA%\Programs\ptcg)
#
# This file is kept ASCII-only: Windows PowerShell may decode the piped text
# with a non-UTF-8 code page.

& {
    $ErrorActionPreference = 'Stop'

    $repo = if ($env:PTCG_REPO) { $env:PTCG_REPO } else { 'Ryodkama/ptcg-ai-toolkit' }
    $tag = $env:PTCG_VERSION
    $dir = if ($env:PTCG_INSTALL_DIR) { $env:PTCG_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\ptcg' }
    $platform = 'windows-x86_64'

    if (-not [Environment]::Is64BitOperatingSystem) {
        throw 'ptcg is built for 64-bit Windows only.'
    }
    $useGh = $false
    if (Get-Command gh -ErrorAction SilentlyContinue) {
        gh auth status *> $null
        $useGh = ($LASTEXITCODE -eq 0)
    }
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $work = Join-Path ([IO.Path]::GetTempPath()) ('ptcg-install-' + [Guid]::NewGuid())
    New-Item -ItemType Directory -Path $work | Out-Null
    try {
        $label = if ($tag) { $tag } else { 'the latest release' }
        Write-Host "Downloading ptcg ($platform) from $repo ($label)"
        if ($useGh) {
            $ghArgs = @('release', 'download')
            if ($tag) { $ghArgs += $tag }
            $ghArgs += @('-R', $repo, '-D', $work, '-p', "ptcg-*-$platform.zip", '-p', 'SHA256SUMS')
            & gh @ghArgs
            if ($LASTEXITCODE -ne 0) {
                throw 'Download failed. Check that you can access the repository and that a release exists.'
            }
        }
        else {
            if (-not $tag) {
                try {
                    $tag = (Invoke-RestMethod -UseBasicParsing "https://api.github.com/repos/$repo/releases/latest").tag_name
                }
                catch {
                    throw 'Could not find the latest release. If the repository is private, run "gh auth login" first.'
                }
            }
            $name = "ptcg-$($tag.TrimStart('v'))-$platform.zip"
            $base = "https://github.com/$repo/releases/download/$tag"
            Invoke-WebRequest -UseBasicParsing -Uri "$base/$name" -OutFile (Join-Path $work $name)
            Invoke-WebRequest -UseBasicParsing -Uri "$base/SHA256SUMS" -OutFile (Join-Path $work 'SHA256SUMS')
        }

        $zip = Get-ChildItem -Path $work -Filter "ptcg-*-$platform.zip" | Select-Object -First 1
        $expected = $null
        foreach ($line in Get-Content (Join-Path $work 'SHA256SUMS')) {
            $parts = $line -split '\s+', 2
            if ($parts.Count -eq 2 -and ($parts[1] -eq $zip.Name -or $parts[1] -eq "./$($zip.Name)")) {
                $expected = $parts[0]
            }
        }
        if (-not $expected) { throw "$($zip.Name) is not listed in SHA256SUMS." }
        $actual = (Get-FileHash -Algorithm SHA256 -Path $zip.FullName).Hash
        if ($actual -ne $expected.ToUpper()) { throw "Checksum mismatch for $($zip.Name)." }

        $extract = Join-Path $work 'x'
        Expand-Archive -Path $zip.FullName -DestinationPath $extract
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        Copy-Item -Force (Join-Path $extract 'ptcg.exe') $dir
        $skills = Join-Path $dir 'skills'
        if (Test-Path (Join-Path $skills 'ptcg')) { Remove-Item -Recurse -Force (Join-Path $skills 'ptcg') }
        New-Item -ItemType Directory -Force -Path $skills | Out-Null
        Copy-Item -Recurse (Join-Path $extract 'skills\ptcg') $skills
    }
    finally {
        Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
    }

    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $entries = if ($userPath) { $userPath -split ';' } else { @() }
    if ($entries -notcontains $dir) {
        $newPath = (@($entries | Where-Object { $_ }) + $dir) -join ';'
        [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
        Write-Host "Added $dir to your user PATH. Open a new terminal to use ptcg."
    }
    $env:Path = "$dir;$env:Path"

    Write-Host ''
    Write-Host "Installed: $(Join-Path $dir 'ptcg.exe') ($($zip.Name))"
    Write-Host "Skill (SKILL.md): $(Join-Path $dir 'skills\ptcg')"
    & (Join-Path $dir 'ptcg.exe') info
}
