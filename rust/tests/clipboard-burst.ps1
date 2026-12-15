param([string]$Target='x86_64-pc-windows-gnullvm')
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$stage=Join-Path $root ('target/clipboard-burst-'+[guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($stage)
foreach($part in 'Cargo.toml','Cargo.lock','build.rs','assets','src'){
    Copy-Item -LiteralPath (Join-Path $root $part) -Destination $stage -Recurse
}
$testSource=Join-Path $stage 'src/clipboard.rs'
$extra=[IO.File]::ReadAllText((Join-Path $PSScriptRoot 'clipboard-burst.rs.inc'))
[IO.File]::AppendAllText($testSource,([System.Environment]::NewLine+$extra),[Text.UTF8Encoding]::new($false))
& cargo test --offline --locked --manifest-path (Join-Path $stage 'Cargo.toml') --release --target $Target --bin xingxu -- clipboard::synthetic_4k_burst --exact --nocapture
if($LASTEXITCODE){throw '大图队列回归未通过'}
