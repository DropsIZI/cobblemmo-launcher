$ErrorActionPreference = "Stop"

try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $regPath = "HKLM:\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64"
    $installed = 0
    if (Test-Path $regPath) {
        $installed = (Get-ItemProperty -Path $regPath -Name "Installed" -ErrorAction SilentlyContinue).Installed
    }

    if ($installed -eq 1) {
        exit 0
    }

    $tmp = Join-Path $env:TEMP "cobblemmo-vc_redist.x64.exe"
    Invoke-WebRequest -Uri "https://aka.ms/vs/17/release/vc_redist.x64.exe" -OutFile $tmp -UseBasicParsing
    $proc = Start-Process -FilePath $tmp -ArgumentList "/install", "/quiet", "/norestart" -Verb RunAs -Wait -PassThru
    Remove-Item $tmp -Force -ErrorAction SilentlyContinue

    if ($proc.ExitCode -ne 0 -and $proc.ExitCode -ne 3010 -and $proc.ExitCode -ne 1638) {
        exit $proc.ExitCode
    }
    exit 0
}
catch {
    exit 1
}
