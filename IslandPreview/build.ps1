param([switch]$Test, [switch]$Package)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$oldPath = $env:PATH
$oldCargo = $env:CARGO_HOME
$oldTarget = $env:CARGO_TARGET_DIR
Push-Location -LiteralPath $PSScriptRoot
try {
    # Rune lives under the ignored .build tree. Restore its Windows overlay
    # drop targets after a fresh checkout or a vendor refresh, before Cargo.
    $patch = Join-Path $PSScriptRoot 'patches\rune-overlay-drop.patch'
    $apply = @('-C', $root, 'apply', '--directory=.build/vendor/rune', '--ignore-space-change')
    git.exe @apply --reverse --check --quiet $patch
    if ($LASTEXITCODE -ne 0) {
        git.exe @apply $patch
        if ($LASTEXITCODE -ne 0) { throw 'Rune overlay drop patch does not match the vendored source.' }
    }
    $env:PATH = "$root\.build\rust\bin;$root\.build\msys\mingw64\bin;$PSScriptRoot\KTP-Island;$oldPath"
    $env:CARGO_HOME = "$root\.build\cargo"
    $env:CARGO_TARGET_DIR = "$root\.build\target"
    $flags = @('--release','--locked','--offline','--message-format','short')
    $expManifest = Join-Path $root 'experimental\voice-input\Cargo.toml'
    if (Test-Path -LiteralPath $expManifest) {
        if ($Test) {
            cargo.exe test --manifest-path $expManifest --release --offline --message-format short
            if ($LASTEXITCODE) { throw '实验性语音模块测试失败' }
        }
        cargo.exe build --manifest-path $expManifest --release --offline --message-format short
        if ($LASTEXITCODE) { throw '编译实验性语音模块失败' }
        $expDist = Join-Path $root 'experimental\voice-input\dist'
        New-Item -ItemType Directory -Force -Path $expDist | Out-Null
        Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR\release\player-land-voice.exe" -Destination (Join-Path $expDist 'player-land-voice.exe') -Force
    }
    if ($Test) {
        cargo.exe test @flags
        if ($LASTEXITCODE) { throw '播放岛测试失败' }
    }
    cargo.exe build @flags
    if ($LASTEXITCODE) { throw '编译预览版失败' }
    Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR\release\ktp-island.exe" -Destination 'KTP-Island/KTP-Island.exe' -Force
    if ($Package) {
        Compress-Archive -LiteralPath 'KTP-Island' -DestinationPath 'KTP-Island-Windows-x64.zip' -Force
    }
} finally {
    $env:PATH = $oldPath
    $env:CARGO_HOME = $oldCargo
    $env:CARGO_TARGET_DIR = $oldTarget
    Pop-Location
}
