# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           packaging/install/install.ps1
# Responsibility:   Script install.ps1.
# Dependencies:     none
# Author:           Danaco Official
# Version:          0.1.15, 2026-12-04
# License:          see the LICENSE file or https://www.danaco-group.pl

<#
.SYNOPSIS
Installs the nurt executable of a Danaco Nurt release.

.DESCRIPTION
Downloads the release archive for the processor architecture, verifies its
SHA-256 digest against the checksums.txt file of the release, installs
nurt.exe and the documentation and adds the installation directory to PATH.

The default scope is the current user: no administrator privileges are needed
and the files go to %LOCALAPPDATA%\Programs\Nurt. The scope "machine" installs
for all users into %ProgramFiles%\Nurt, changes the PATH of the machine and
needs a terminal that runs as administrator. nurt.exe runs with the rights of
the terminal that starts it, so operations that need administrator rights
(services, the machine part of the registry, system directories) are run from
a terminal started with "Run as administrator".

    irm https://nurt.danaco-group.pl/install.ps1 | iex

    $env:NURT_SCOPE = 'machine'; irm https://nurt.danaco-group.pl/install.ps1 | iex

Environment variables:
    NURT_VERSION        release version to install (default: the latest release)
    NURT_SCOPE          user (default) or machine
    NURT_INSTALL_DIR    installation directory of nurt.exe
                        (default: %LOCALAPPDATA%\Programs\Nurt\bin, or
                        %ProgramFiles%\Nurt\bin for the scope machine); when
                        its name is bin, the documentation goes to the doc
                        directory next to it
    NURT_NO_PATH_UPDATE set to 1 to leave PATH unchanged
    NURT_NO_COMPAT      set to 1 to skip the names cmd, pwsh, powershell, node,
                        npm, npx, sh and bash (folder compat, at the end of
                        PATH); nurt-compat.ps1 unregister removes them
    NURT_DOTNET         set to 0 to skip the check for a C# compiler. Add-Type
                        with C# and the .NET objects of PowerShell use the .NET
                        SDK or the .NET Framework that Windows contains; when
                        the machine has neither, the script downloads the .NET
                        SDK with the installation script of Microsoft, and
                        installs nothing when the download fails
    NURT_DOTNET_INSTALLER
                        URL or file of that script (default:
                        https://dot.net/v1/dotnet-install.ps1)
    NURT_RELEASES_URL   release location; URL or directory with the layout of
                        GitHub releases (default:
                        https://github.com/DanacoOfficial/danaco-nurt/releases)
#>

function Get-NurtFile {
    param([string]$Location, [string]$Destination)
    if ($Location -match '^https?://') {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -UseBasicParsing -Uri $Location -OutFile $Destination
    }
    else {
        # file:///C:/dir is the path C:/dir; file:///dir is /dir.
        $localPath = $Location -replace '^file:///(?=[A-Za-z]:)', '' -replace '^file://', ''
        Copy-Item -LiteralPath $localPath -Destination $Destination
    }
}

function Test-NurtAdministrator {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    return ([Security.Principal.WindowsPrincipal]$identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Test-NurtCSharp {
    $command = Get-Command -Name dotnet -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    $roots = @($env:DOTNET_ROOT, $(if ($command) { Split-Path -Parent $command.Source }), (Join-Path $env:ProgramFiles 'dotnet'), (Join-Path $env:LOCALAPPDATA 'Microsoft\dotnet')) | Where-Object { $_ }
    foreach ($root in $roots) {
        if (Test-Path -Path (Join-Path $root 'sdk\*\Roslyn\bincore\csc.dll')) { return $true }
    }
    foreach ($directory in 'Framework64', 'Framework') {
        if (Test-Path -LiteralPath (Join-Path $env:SystemRoot "Microsoft.NET\$directory\v4.0.30319\csc.exe")) { return $true }
    }
    return $false
}

function Install-NurtDotnet {
    # Runs before nurt is copied, so that a failure leaves the machine as it was.
    param([string]$Scope)
    if (Test-NurtCSharp) { return }
    $location = if ($env:NURT_DOTNET_INSTALLER) { $env:NURT_DOTNET_INSTALLER } else { 'https://dot.net/v1/dotnet-install.ps1' }
    $target = if ($Scope -eq 'machine') { Join-Path $env:ProgramFiles 'dotnet' } else { Join-Path $env:LOCALAPPDATA 'Microsoft\dotnet' }
    $script = Join-Path ([IO.Path]::GetTempPath()) "$([IO.Path]::GetRandomFileName()).ps1"
    Write-Host "installing the .NET SDK for Add-Type and the .NET objects of PowerShell into $target"
    $reason = 'the installation script left no SDK'
    try {
        foreach ($attempt in 1..3) {
            try {
                Get-NurtFile $location $script
                & $script -Channel LTS -InstallDir $target -NoPath | Out-Null
                if (Test-NurtCSharp) {
                    Write-Host "installed the .NET SDK into $target"
                    return
                }
            }
            catch { $reason = $_.Exception.Message }
            Write-Host "attempt $attempt of 3 to download the .NET SDK failed"
        }
        throw "the .NET SDK could not be downloaded: $reason; nurt is not installed. Check the network connection and run the script again"
    }
    finally {
        Remove-Item -LiteralPath $script -Force -ErrorAction SilentlyContinue
    }
}

function Install-Nurt {
    # Set here and not at the top of the file: when the script runs through
    # Invoke-Expression its top level is the caller's scope, and the values
    # would stay set in the session of the user.
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $scope = if ($env:NURT_SCOPE) { $env:NURT_SCOPE.ToLowerInvariant() } else { 'user' }
    if ($scope -notin 'user', 'machine') {
        throw "invalid NURT_SCOPE: $scope; use user or machine"
    }
    if ($scope -eq 'machine' -and -not (Test-NurtAdministrator)) {
        throw 'NURT_SCOPE=machine needs a terminal that runs as administrator: start PowerShell with "Run as administrator"'
    }
    $releasesUrl = if ($env:NURT_RELEASES_URL) { $env:NURT_RELEASES_URL.TrimEnd('/', '\') } else { 'https://github.com/DanacoOfficial/danaco-nurt/releases' }
    $version = if ($env:NURT_VERSION) { $env:NURT_VERSION.TrimStart('v') } else { '' }
    $defaultRoot = if ($scope -eq 'machine') { Join-Path $env:ProgramFiles 'Nurt' } else { Join-Path $env:LOCALAPPDATA 'Programs\Nurt' }
    $installDir = if ($env:NURT_INSTALL_DIR) { $env:NURT_INSTALL_DIR } else { Join-Path $defaultRoot 'bin' }

    if ($scope -eq 'machine') {
        # The directory is added to the PATH of every account; it must not be
        # one that a standard user can write to.
        $programRoots = @($env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:ProgramW6432) | Where-Object { $_ }
        $fullDir = [IO.Path]::GetFullPath($installDir).TrimEnd('\')
        $underProgramFiles = $programRoots | Where-Object { $fullDir -eq $_.TrimEnd('\') -or $fullDir.StartsWith($_.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase) }
        if (-not $underProgramFiles) {
            throw "NURT_SCOPE=machine installs only below Program Files, not to $installDir; use NURT_SCOPE=user or a directory below Program Files"
        }
    }

    if ($version -and $version -notmatch '^[0-9A-Za-z.+-]+$') {
        throw "invalid version: $version"
    }

    $processor = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
    switch ($processor) {
        'X64' { $arch = 'x86_64' }
        'Arm64' { $arch = 'aarch64' }
        default { throw "unsupported architecture: $processor" }
    }
    $target = "$arch-pc-windows-msvc"

    $work = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
    New-Item -ItemType Directory -Path $work | Out-Null
    try {
        if (-not $version) {
            $latest = Join-Path $work 'latest.txt'
            Get-NurtFile "$releasesUrl/latest/download/checksums.txt" $latest
            $pattern = '^[0-9A-Fa-f]{64}\s+\*?nurt-(?<version>.+)-' + [regex]::Escape($target) + '\.zip$'
            $match = Get-Content -LiteralPath $latest | ForEach-Object { [regex]::Match($_, $pattern) } | Where-Object { $_.Success } | Select-Object -First 1
            if (-not $match) { throw "the latest release has no archive for $target" }
            $version = $match.Groups['version'].Value
            if ($version -notmatch '^[0-9A-Za-z.+-]+$') { throw "invalid version in the latest release: $version" }
        }

        $archive = "nurt-$version-$target.zip"
        $downloadUrl = "$releasesUrl/download/v$version"

        $checksums = Join-Path $work 'checksums.txt'
        Get-NurtFile "$downloadUrl/checksums.txt" $checksums
        $entry = Get-Content -LiteralPath $checksums | ForEach-Object { [regex]::Match($_, '^(?<digest>[0-9A-Fa-f]{64})\s+\*?(?<name>\S+)$') } | Where-Object { $_.Success -and $_.Groups['name'].Value -eq $archive } | Select-Object -First 1
        if (-not $entry) { throw "version $version has no archive for $target" }
        $expected = $entry.Groups['digest'].Value.ToLowerInvariant()

        $archivePath = Join-Path $work $archive
        Get-NurtFile "$downloadUrl/$archive" $archivePath
        $actual = (Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -ne $expected) { throw "SHA-256 mismatch for ${archive}: expected $expected, found $actual" }

        $extract = Join-Path $work 'extract'
        Expand-Archive -LiteralPath $archivePath -DestinationPath $extract
        $binary = Get-ChildItem -LiteralPath $extract -Filter 'nurt.exe' -File -Recurse | Select-Object -First 1
        if (-not $binary) { throw "$archive does not contain nurt.exe" }

        # The OpenSSL component of the modules tls and https of Node.js programs is a part of the
        # installation; only the build for ARM64 and the versions up to 0.1.15 have none.
        $component = Join-Path $binary.Directory.FullName 'openssl'
        $hasComponent = Test-Path -LiteralPath (Join-Path $component 'nurt-openssl.dll')
        if (-not $hasComponent -and $arch -eq 'x86_64' -and $version -notmatch '^0\.1\.([0-9]|1[0-4])$') {
            throw "$archive lacks the OpenSSL component; nurt is not installed"
        }

        if ($env:NURT_DOTNET -ne '0') { Install-NurtDotnet $scope }

        New-Item -ItemType Directory -Force -Path $installDir | Out-Null
        Copy-Item -LiteralPath $binary.FullName -Destination (Join-Path $installDir 'nurt.exe') -Force
        if ($hasComponent) {
            Copy-Item -LiteralPath $component -Destination $installDir -Recurse -Force
        }
        $compatScript = Join-Path $binary.Directory.FullName 'nurt-compat.ps1'
        if (Test-Path -LiteralPath $compatScript) {
            Copy-Item -LiteralPath $compatScript -Destination (Join-Path $installDir 'nurt-compat.ps1') -Force
        }

        # The license texts travel with every copy; a root of Nurt alone (the program in a folder
        # bin) also gets the product texts and the images of the README in its root, and the
        # documentation in doc, as the setup wizard places them.
        $licenseTexts = @('LICENSE', 'NOTICE', 'THIRD-PARTY-NOTICES')
        $rootTexts = $licenseTexts + @('README.md', 'CHANGELOG.md', 'SECURITY.md', 'branding')
        if ((Split-Path -Leaf $installDir) -eq 'bin') {
            $rootDir = Split-Path -Parent $installDir
            $docDir = Join-Path $rootDir 'doc'
            New-Item -ItemType Directory -Force -Path $docDir | Out-Null
            foreach ($item in Get-ChildItem -LiteralPath $binary.Directory.FullName -Force | Where-Object { $_.Name -ne 'nurt.exe' -and $_.Name -ne 'nurt-compat.ps1' -and $_.Name -ne 'openssl' }) {
                if ($item.PSIsContainer -and $item.Name -eq 'doc') {
                    Copy-Item -Path (Join-Path $item.FullName '*') -Destination $docDir -Recurse -Force
                }
                elseif ($rootTexts -contains $item.Name) {
                    Copy-Item -LiteralPath $item.FullName -Destination $rootDir -Recurse -Force
                }
                else {
                    Copy-Item -LiteralPath $item.FullName -Destination $docDir -Recurse -Force
                }
            }
        }
        else {
            foreach ($name in $licenseTexts) {
                $text = Join-Path $binary.Directory.FullName $name
                if (Test-Path -LiteralPath $text) {
                    Copy-Item -LiteralPath $text -Destination (Join-Path $installDir $name) -Force
                }
            }
        }
    }
    finally {
        Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
    }

    if ($env:NURT_NO_PATH_UPDATE -ne '1') {
        $pathScope = if ($scope -eq 'machine') { 'Machine' } else { 'User' }
        # The value is read and written unexpanded and as REG_EXPAND_SZ, so
        # that entries such as %USERPROFILE%\bin keep their form.
        $key = if ($scope -eq 'machine') {
            [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SYSTEM\CurrentControlSet\Control\Session Manager\Environment', $true)
        }
        else {
            [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
        }
        $current = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $entries = if ($current) { $current.Split(';') } else { @() }
        $pathMissing = $entries -notcontains $installDir
        if ($pathMissing) {
            $updated = if ($current) { "$($current.TrimEnd(';'));$installDir" } else { $installDir }
            $key.SetValue('Path', $updated, [Microsoft.Win32.RegistryValueKind]::ExpandString)
        }
        $key.Close()
        if ($pathMissing) {
            # Deleting a variable that does not exist makes the system
            # announce the change of the environment to running programs.
            [Environment]::SetEnvironmentVariable('NURT_PATH_CHANGED', $null, $pathScope)
            Write-Host "added $installDir to the $($pathScope.ToLowerInvariant()) PATH; open a new terminal to use nurt"
        }
    }
    $compatInstalled = Join-Path $installDir 'nurt-compat.ps1'
    if ($env:NURT_NO_COMPAT -ne '1' -and (Test-Path -LiteralPath $compatInstalled)) {
        # The names cmd, pwsh, powershell, node, npm, npx, sh and bash go to the
        # folder compat below the installation directory, at the end of PATH.
        $env:NURT_COMPAT_PATH_SCOPE = if ($scope -eq 'machine') { 'Machine' } else { 'User' }
        try { & $compatInstalled register }
        finally { Remove-Item Env:NURT_COMPAT_PATH_SCOPE -ErrorAction SilentlyContinue }
    }
    Write-Host "installed nurt $version to $(Join-Path $installDir 'nurt.exe')"
}

Install-Nurt

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
