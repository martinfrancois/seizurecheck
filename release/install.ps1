# Installs seizurecheck {version} on Windows for the user who runs it, with no administrator
# rights, from PowerShell:
#
#   irm https://github.com/{repository}/releases/latest/download/install.ps1 | iex
#
# It downloads the Windows release archive and checksums.txt, refuses the archive unless its
# SHA-256 matches, checks the build provenance attestation with the GitHub CLI when `gh` is
# installed, unpacks the archive into %LOCALAPPDATA%\Programs\seizurecheck, with the licence files
# the program needs beside it, and adds that folder to the user's Path and to the Path of the
# running session, unless SEIZURECHECK_NO_MODIFY_PATH is set to a value. Running it again
# installs the release it belongs to over the one that is there, and leaves the installed one as
# it was when it cannot replace it.
#
# The script runs inside the caller's PowerShell session through `iex`, so it never calls `exit`,
# which would close the window: a failure throws instead.
#
# `cargo xtask installers` fills in the version, the repository and the download address, and
# the release workflow publishes the result with each release. The reasons are in
# docs/adr/0378-each-release-publishes-an-install-script-for-each-system.md

& {
    $ErrorActionPreference = 'Stop'
    # PowerShell 7.4 and later can turn a program's exit code into an error; the script reads the
    # exit codes of gh and tar itself.
    $PSNativeCommandUseErrorActionPreference = $false
    # Windows PowerShell 5.1 redraws its progress bar for each block it downloads, which slows a
    # large download down (PowerShell issue 2138).
    $ProgressPreference = 'SilentlyContinue'

    $version = '{version}'
    $download = '{download}'
    $repository = '{repository}'

    function Say([string] $text) {
        Write-Host "seizurecheck installer: $text"
    }

    function Fail([string] $text) {
        throw "seizurecheck installer: $text"
    }

    if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
        Fail 'this script installs the Windows program. On Linux or macOS, use install.sh'
    }
    $architecture = $env:PROCESSOR_ARCHITECTURE
    if ($env:PROCESSOR_ARCHITEW6432) { $architecture = $env:PROCESSOR_ARCHITEW6432 }
    if ($architecture -ne 'AMD64' -and $architecture -ne 'ARM64') {
        Fail "the release has a Windows program for x86-64, not for $architecture"
    }
    # Windows 11 on ARM64 runs x86-64 programs through its emulation; Windows 10 on ARM64 does not.
    if ($architecture -eq 'ARM64' -and [Environment]::OSVersion.Version.Build -lt 22000) {
        Fail 'the release has a Windows program for x86-64, which Windows 10 on ARM64 cannot run'
    }
    # A 32-bit PowerShell sees the 32-bit System32, which has no tar.exe; Sysnative is the real one.
    $system = 'System32'
    if ([Environment]::Is64BitOperatingSystem -and -not [Environment]::Is64BitProcess) {
        $system = 'Sysnative'
    }
    $tar = Join-Path $env:SystemRoot "$system\tar.exe"
    if (-not (Test-Path $tar)) {
        Fail 'it needs tar.exe, which Windows 10 has from version 1803 on'
    }

    $target = 'x86_64-pc-windows-msvc'
    $top = "seizurecheck-$version-$target"
    $archive = "$top.tar.gz"
    $programs = Join-Path $env:LOCALAPPDATA 'Programs'
    $folder = Join-Path $programs 'seizurecheck'
    $temporary = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
    # Unpacked next to its place, so that moving it into place is a rename on one drive.
    $staged = Join-Path $programs ('seizurecheck.' + [Guid]::NewGuid().ToString())
    $previous = Join-Path $programs 'seizurecheck.previous'
    $mark = '.seizurecheck-installer'

    # Do not follow a junction during a recursive walk on Windows PowerShell 5.1.
    function Get-InstallFiles([string] $directory, [string] $prefix = '') {
        foreach ($item in (Get-ChildItem -LiteralPath $directory -Force)) {
            if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
                Fail "$($item.FullName) is a link. Move it before installing"
            }
            # A parent's path may use an 8.3 name while FullName uses its long spelling.
            $relative = $prefix + $item.Name
            if ($relative -ceq $mark) { continue }
            $relative
            if ($item.PSIsContainer) { Get-InstallFiles $item.FullName ($relative + '\') }
        }
    }

    function Confirm-InstallFolder([string] $path) {
        $directory = Get-Item -LiteralPath $path -Force
        $marker = Join-Path $path $mark
        if (-not $directory.PSIsContainer -or ($directory.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            -not [IO.File]::Exists($marker) -or ([IO.File]::GetAttributes($marker) -band [IO.FileAttributes]::ReparsePoint)) {
            Fail "$path is already in use. Move it before installing"
        }
        $owned = [IO.File]::ReadAllLines($marker)
        if ($owned.Count -eq 0 -or $owned[0] -cne 'seizurecheck install.ps1') {
            Fail "$path is already in use. Move it before installing"
        }
        $known = @($owned | Select-Object -Skip 1)
        foreach ($file in (Get-InstallFiles $path)) {
            if ($file -notin $known) {
                Fail "$path contains an extra file or directory ($file). Move it before installing"
            }
        }
    }

    function Remove-MovedAside {
        Confirm-InstallFolder $previous
        # Retire the whole marked backup in one rename. An interrupted or locked deletion in
        # our private staging folder then leaves the recovery path free for the next install.
        [IO.Directory]::Move($previous, (Join-Path $staged ([Guid]::NewGuid().ToString())))
    }
    # Windows PowerShell 5.1 may offer only older TLS versions, which GitHub refuses. The setting
    # belongs to the whole PowerShell process, so it is put back at the end.
    $movedAside = $false
    $placed = $false
    $protocols = [Net.ServicePointManager]::SecurityProtocol
    # A process that stops releases its mutex. Only one installer can change this user's backup
    # or restore it while another installer is publishing a replacement.
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    $mutex = [Threading.Mutex]::new($false, "Global\seizurecheck-install-$identity")
    $held = $false
    $created = @()
    try {
        try { $held = $mutex.WaitOne() } catch [Threading.AbandonedMutexException] { $held = $true }
        [IO.Directory]::CreateDirectory($programs) | Out-Null
        New-Item -ItemType Directory -Path $staged | Out-Null
        $created += $staged
        if (Get-Item -LiteralPath $folder -Force -ErrorAction SilentlyContinue) { Confirm-InstallFolder $folder }
        if (Get-Item -LiteralPath $previous -Force -ErrorAction SilentlyContinue) {
            Confirm-InstallFolder $previous
            if ([IO.Directory]::Exists($folder)) { Remove-MovedAside }
            else { [IO.Directory]::Move($previous, $folder) }
        }
        [Net.ServicePointManager]::SecurityProtocol = $protocols -bor [Net.SecurityProtocolType]::Tls12
        New-Item -ItemType Directory -Path $temporary | Out-Null
        $created += $temporary

        function Get-ReleaseFile([string] $name) {
            try {
                Invoke-WebRequest -UseBasicParsing -Uri "$download/$name" -OutFile (Join-Path $temporary $name)
            } catch {
                Fail "could not download $download/$name`: $($_.Exception.Message)"
            }
        }

        Say "downloading $archive"
        Get-ReleaseFile $archive
        Get-ReleaseFile 'checksums.txt'

        $prefix = "SHA256 ($archive) = "
        $expected = Get-Content (Join-Path $temporary 'checksums.txt') |
            Where-Object { $_.StartsWith($prefix, [StringComparison]::Ordinal) } |
            ForEach-Object { $_.Substring($prefix.Length) } |
            Where-Object { $_ -cmatch '^[0-9a-f]{64}$' } | Select-Object -First 1
        if (-not $expected) { Fail "checksums.txt has no SHA-256 line for $archive. Nothing was installed" }
        $actual = (Get-FileHash -Algorithm SHA256 (Join-Path $temporary $archive)).Hash.ToLowerInvariant()
        if ($actual -cne $expected) {
            Fail "the SHA-256 of $archive is $actual, but checksums.txt gives $expected. Nothing was installed"
        }
        Say 'the SHA-256 matches checksums.txt'

        # An older gh has no attestation command. With the release's own attestation file, gh
        # needs no account; it fetches Sigstore's keys.
        $gh = Get-Command gh -CommandType Application -ErrorAction SilentlyContinue
        # Redirected native stderr is an error stream in Windows PowerShell 5.1. gh prints
        # verification progress there even on success. Its exit status decides the result.
        function Invoke-Gh([string[]] $arguments) {
            $ErrorActionPreference = 'Continue'
            & $gh.Source @arguments *> $null
            return $LASTEXITCODE
        }
        $canVerify = $gh -and (Invoke-Gh @('attestation', 'verify', '--help')) -eq 0
        if ($canVerify) {
            Get-ReleaseFile 'provenance.sigstore.json'
            $status = Invoke-Gh @('attestation', 'verify', (Join-Path $temporary $archive), '--repo', $repository,
                '--bundle', (Join-Path $temporary 'provenance.sigstore.json'))
            if ($status -ne 0) {
                Fail "gh attestation verify did not confirm that $archive was built by $repository. Nothing was installed"
            }
            Say "gh confirmed that $repository built the archive"
        } else {
            Say 'the build provenance was not checked: that needs the GitHub CLI (gh) with its attestation command'
        }

        & $tar -xzf (Join-Path $temporary $archive) -C $staged
        if ($LASTEXITCODE -ne 0) { Fail "tar could not unpack $archive" }
        $unpacked = Join-Path $staged $top
        if (-not (Test-Path (Join-Path $unpacked 'seizurecheck.exe'))) {
            Fail "$archive holds no program at $top\seizurecheck.exe"
        }
        # Windows PowerShell 5.1 is not documented to leave its downloads without the mark that
        # makes Windows ask before a program runs, so the files are unblocked all the same, before
        # anything installed is touched.
        Get-ChildItem -Recurse -File $unpacked | Unblock-File
        $inventory = @('seizurecheck install.ps1') + @(Get-InstallFiles $unpacked)
        [IO.File]::WriteAllLines((Join-Path $unpacked $mark), [string[]] $inventory)
        if ([IO.Directory]::Exists($folder)) {
            Confirm-InstallFolder $folder
            try {
                # Unlike Move-Item, this fails when the target exists instead of moving into it.
                [IO.Directory]::Move($folder, $previous)
                $movedAside = $true
            } catch {
                Fail "could not move $folder aside, maybe because seizurecheck is running. Close it and run this again. The installed program was left as it was"
            }
        }
        try {
            [IO.Directory]::Move($unpacked, $folder)
            $placed = $true
        } catch {
            Fail "could not move the program into $folder. The installed program was left as it was"
        }
        Say "installed seizurecheck $version in $folder"
    } finally {
        [Net.ServicePointManager]::SecurityProtocol = $protocols
        # The folder this run moved aside goes back when the new one is not in its place, also
        # after Ctrl+C, and is removed once the new one is. A folder left behind carries the mark,
        # so the next run finishes the job.
        if ($movedAside) {
            if ($placed) {
                try { Remove-MovedAside } catch { }
            } elseif (-not (Test-Path -LiteralPath $folder)) {
                try { [IO.Directory]::Move($previous, $folder) } catch {
                    Say "the installed program is in $previous"
                }
            }
        }
        foreach ($leftover in $created) {
            Remove-Item -LiteralPath $leftover -Recurse -Force -ErrorAction SilentlyContinue
        }
        if ($held) { $mutex.ReleaseMutex() }
        $mutex.Dispose()
    }

    $inSession = ($env:Path -split ';') -contains $folder
    if ($env:SEIZURECHECK_NO_MODIFY_PATH) {
        if ($inSession) {
            Say 'run it with: seizurecheck my-video.mp4'
        } else {
            Say "$folder is not on Path. Add it, or run the program as: & '$folder\seizurecheck.exe' my-video.mp4"
        }
        return
    }
    # The user's Path as stored, with names such as %USERPROFILE% kept unexpanded and its kind
    # kept, so that writing it back changes nothing but the one added folder.
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $stored = ''
        $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
        if ($key.GetValueNames() -contains 'Path') {
            $stored = $key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            $kind = $key.GetValueKind('Path')
        }
        $expand = $kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString
        $listed = @($stored -split ';' | Where-Object {
                $entry = $_
                if ($expand) { $entry = [Environment]::ExpandEnvironmentVariables($entry) }
                $entry.TrimEnd('\') -ieq $folder
            })
        if ($listed.Count -eq 0) {
            if ($stored -eq '') { $updated = $folder } else { $updated = "$stored;$folder" }
            $key.SetValue('Path', $updated, $kind)
            # Setting a variable through .NET tells the running programs that the environment
            # changed, so that windows opened from now on see the new Path. The name is new each
            # time, so no variable of the user's is touched.
            $signal = 'SEIZURECHECK_INSTALLER_' + [Guid]::NewGuid().ToString('N')
            [Environment]::SetEnvironmentVariable($signal, '1', 'User')
            [Environment]::SetEnvironmentVariable($signal, $null, 'User')
            Say "added $folder to your Path"
        }
    } finally {
        $key.Close()
    }
    if (-not $inSession) { $env:Path = "$env:Path;$folder" }
    Say 'run it with: seizurecheck my-video.mp4'
}
