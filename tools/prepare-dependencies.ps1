Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Run in a fresh PowerShell process so toolchain settings stay local to this run.
$root = Split-Path -Parent $PSScriptRoot
$work = Join-Path $root '.local-tools'
$env:CARGO_HOME = Join-Path $work 'cargo'
$env:RUSTUP_HOME = Join-Path $work 'rustup'
$env:CARGO_REGISTRIES_CRATES_IO_PROTOCOL = 'sparse'
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
$bin = Join-Path $env:CARGO_HOME 'bin'
$env:Path = "$bin;C:\msys64\mingw64\bin;$env:Path"
$probe = Join-Path $work 'login-dependencies'
New-Item -ItemType Directory -Force -Path $probe | Out-Null

function Run-Checked($program, [string[]]$arguments) {
    & $program @arguments
    if ($LASTEXITCODE -ne 0) { throw "$program failed (exit $LASTEXITCODE)." }
}

$rustup = Join-Path $bin 'rustup.exe'
if (-not (Test-Path -LiteralPath $rustup)) {
    $url = 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu/rustup-init.exe'
    $installer = Join-Path $work 'rustup-init.exe'
    Run-Checked curl.exe @('--fail','--location','--retry','3','--output',$installer,$url)
    $checksum = Run-Checked curl.exe @('--fail','--silent','--show-error','--location',"$url.sha256")
    if ((Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash -ne ($checksum -split '\s+')[0]) {
        throw 'rustup-init checksum mismatch.'
    }
    Run-Checked $installer @('-y','--no-modify-path','--profile','minimal','--default-toolchain','none')
}
Run-Checked $rustup @('toolchain','install',$env:RUSTUP_TOOLCHAIN,'--profile','minimal','--target','wasm32-unknown-unknown')
$cargo = Join-Path $bin 'cargo.exe'
$manifest = Join-Path $probe 'Cargo.toml'
@'
[package]
name = "cgwsv-dependency-check"
version = "0.0.0"
edition = "2021"
publish = false

[lib]
path = "lib.rs"
crate-type = ["cdylib"]

[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"

[target.'cfg(not(target_arch = "wasm32"))'.dependencies]
axum = { version = "0.8", features = ["ws"] }
tokio = { version = "1", features = ["full"] }
futures-util = "0.3"

[target.'cfg(target_arch = "wasm32")'.dependencies]
wasm-bindgen = "0.2"
web-sys = { version = "0.3", features = ["Window", "Document", "Element", "Event", "HtmlInputElement", "MessageEvent", "WebSocket"] }

[workspace]
'@ | Set-Content -LiteralPath $manifest -Encoding ascii
@'
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn ready() -> bool { true }
'@ | Set-Content -LiteralPath (Join-Path $probe 'lib.rs') -Encoding ascii
Run-Checked $cargo @('fetch','--manifest-path',$manifest)
$meta = (Run-Checked $cargo @('metadata','--offline','--locked','--format-version','1','--manifest-path',$manifest)) | ConvertFrom-Json
$binding = @($meta.packages | Where-Object name -eq 'wasm-bindgen')
if ($binding.Count -ne 1) { throw 'Expected one wasm-bindgen version in dependency lock.' }
Run-Checked $cargo @('install','--locked','--version',$binding[0].version,'wasm-bindgen-cli')
Run-Checked $cargo @('check','--offline','--locked','--manifest-path',$manifest)
Run-Checked $cargo @('build','--offline','--locked','--manifest-path',$manifest,'--target','wasm32-unknown-unknown')
$wasm = Join-Path $meta.target_directory 'wasm32-unknown-unknown/debug/cgwsv_dependency_check.wasm'
Run-Checked (Join-Path $bin 'wasm-bindgen.exe') @('--target','web','--out-dir',(Join-Path $probe 'web'),$wasm)
Write-Host 'CGWSV dependencies ready.'
