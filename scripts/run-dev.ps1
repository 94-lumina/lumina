# Builds and runs the app from the sources. R builds it again and restarts it; Q closes it and
# quits, as Ctrl+C does. Arguments go to cargo build.

Set-Location (Join-Path (Split-Path $PSScriptRoot) 'rust')
$exe = Join-Path (Get-Location) 'target\release\lumina.exe'
$buildArgs = $args
$script:app = $null
$script:told = $false

# Asked to close first, so that it puts back what it changed; ended if it does not.
function Stop-App {
    if ($null -eq $script:app -or $script:app.HasExited) { return }
    $null = $script:app.CloseMainWindow()
    if (-not $script:app.WaitForExit(5000)) {
        $script:app.Kill()
        $script:app.WaitForExit()
    }
}

function Start-App {
    # Closed before the build: a running exe cannot be replaced.
    Stop-App
    $script:app = $null
    cargo build --release -p lumina-app @buildArgs
    if ($LASTEXITCODE -ne 0) {
        Write-Host 'The build failed. R: try again, Q: quit.' -ForegroundColor Red
        return
    }
    $script:app = Start-Process $exe -PassThru
    $script:told = $false
    Write-Host 'Lumina is running. R: rebuild and restart, Q: quit.' -ForegroundColor Green
}

function Read-Choice {
    # A terminal that hands over whole lines, as Git Bash does: the letter, then Enter.
    if ([Console]::IsInputRedirected) {
        $line = [Console]::In.ReadLine()
        if ($null -eq $line) { return 'q' }
        return $line.Trim()
    }
    while (-not [Console]::KeyAvailable) {
        if ($null -ne $script:app -and $script:app.HasExited -and -not $script:told) {
            Write-Host 'Lumina has closed. R: start it again, Q: quit.'
            $script:told = $true
        }
        Start-Sleep -Milliseconds 200
    }
    return [Console]::ReadKey($true).Key.ToString()
}

try {
    Start-App
    while ($true) {
        $choice = Read-Choice
        if ($choice -eq 'q') { break }
        if ($choice -eq 'r') { Start-App }
    }
}
finally {
    Stop-App
}
