# PowerShell 7 on the Windows signing machine. Only run from a reviewed checkout.
param(
    [Parameter(Mandatory)][string]$OutputDir,
    [Parameter(Mandatory)][string]$Notes,
    [Parameter(Mandatory)][string]$MacBinary,
    [string]$WindowsBinary,
    [string]$LinuxBinary,
    [string]$GnuTar
)
$ErrorActionPreference='Stop'
if(!$IsWindows){throw 'Use PowerShell 7 on Windows'}
if(!$GnuTar){$GnuTar=Join-Path (Split-Path (Split-Path (Get-Command git.exe).Source)) 'usr/bin/tar.exe'}
if(!(Test-Path -LiteralPath $GnuTar)){throw 'Specify GNU tar with -GnuTar'}
$out=(New-Item -ItemType Directory -Force $OutputDir).FullName
$notesText=[IO.File]::ReadAllText((Resolve-Path -LiteralPath $Notes)).Trim()
if(!$notesText -or [Text.Encoding]::UTF8.GetByteCount($notesText) -gt 12000){throw 'Invalid notes'}
$env:NODE_OPTIONS=''
$base=(New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString()))).FullName
Push-Location (Join-Path $PSScriptRoot '..')
try {
$version=(Get-Content package.json -Raw|ConvertFrom-Json).version
if(!([IO.File]::ReadAllText((Resolve-Path Cargo.toml)).Contains('version = "'+$version+'"'))){throw 'Versions differ'}
if(!$WindowsBinary){
    & ./Build.ps1
    $WindowsBinary='target/release/koster.exe'
}
if(!$LinuxBinary){
    cargo build --locked --release --target x86_64-unknown-linux-musl
    if($LASTEXITCODE){throw 'Linux build failed. Supply a native build via -LinuxBinary'}
    $LinuxBinary='target/x86_64-unknown-linux-musl/release/koster'
}
$win=(Resolve-Path -LiteralPath $WindowsBinary).Path
$linux=(Resolve-Path -LiteralPath $LinuxBinary).Path
$mac=(Resolve-Path -LiteralPath $MacBinary).Path
if([Convert]::ToHexString([IO.File]::ReadAllBytes($mac),0,8) -ne 'CFFAEDFE0C000001'){throw 'Expected ARM64 Mach-O executable'}
foreach($exe in @($win,$linux,$mac)){
    $contents=[Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes($exe))
    if(!$contents.Contains($version) -or $contents.Contains($env:USERPROFILE+'\')){throw 'Wrong version or private path in binary'}
}
$stage=(New-Item -ItemType Directory -Path "$base/stage").FullName
Copy-Item LICENSE "$stage/LICENSE"
node tools/notice.cjs "$stage/THIRD-PARTY.txt"
if($LASTEXITCODE){throw 'Cannot generate third-party notices'}
$release='https://github.com/Framsix/campfire'
$docs=[IO.File]::ReadAllText((Resolve-Path docs/setup.md)).Replace('../README.md',"$release#readme").Replace('](build.md)',"]($release/blob/main/docs/build.md)")
[IO.File]::WriteAllText("$stage/SETUP.md",$docs)
$assets=[ordered]@{}
$files=@()
foreach ($item in @(@("Server-Windows-x64","Campfire.exe",$win),@("PC-Windows-x64","Campfire-PC.exe",$win),@("Server-Linux-x64","campfire",$linux),@("Server-macOS-arm64","campfire",$mac))){
$role=$item[0];$file=$item[1]
$descr=if ($role -eq 'PC-Windows-x64'){'Клиент администратора. Открой Campfire-PC.exe на своём ПК и выбери файл data/v2/Koster2.key, полученный с сервера. Не передавай этот файл игрокам. Клиент подключается только к Костру 2.0. Для игры он не нужен.'}else{
 $run=if ($role -eq 'Server-Windows-x64'){'Campfire.exe'}elseif ($role -eq 'Server-macOS-arm64'){'./campfire в Терминале из папки программы на Mac с Apple Silicon. При предупреждении macOS см. раздел про первый запуск в SETUP.md'}else{'./campfire из папки с программой в графической сессии Linux. Если требуется, выполни chmod +x campfire'}
 "1. Распакуй программу в отдельную папку с правом записи. Заранее устанавливать Java не нужно.`n2. Скопируй серверную сборку в servers/survival/ рядом с программой. Проверь, что JAR или libraries находятся внутри папки survival.`n3. Запусти $run. Откроется панель в браузере.`n4. Выбери сборку. Оставь Java в режиме «Авто» или укажи нужную версию. Если потребуется, Костёр скачает её при запуске. Проверь память, Java, «Мир и сервер», EULA и «Сеть и доступ». Сохрани параметры игры и нажми «Запустить».`n5. Для локальной игры используй 127.0.0.1:25565 при стандартном порте.`n`nЕсли Tailscale уже установлен, проверь доступ до запуска. Подключение через него по умолчанию включено. Перед обновлением сделай независимую копию мира. Не передавай другим людям файлы из data."
}
[IO.File]::WriteAllText("$stage/START.txt","Campfire · Костёр $version`n`n$descr`n`nЛицензия на Костёр в файле LICENSE. Только для некоммерческого использования.`nИнструкции и ответы на вопросы в SETUP.md и на $release`n",[Text.UTF8Encoding]::new($true))
Copy-Item -LiteralPath $item[2] -Destination "$stage/$file"
if($file -eq 'campfire'){
 $asset="$out/Campfire-$role.tar.gz";$tar=$GnuTar
 Push-Location $stage
 try{
 & $tar --owner=0 --group=0 --mode=0755 -cf server.tar campfire
 if($LASTEXITCODE){throw 'tar failed'}
 & $tar --owner=0 --group=0 --mode=0644 -rf server.tar START.txt SETUP.md THIRD-PARTY.txt LICENSE
 if($LASTEXITCODE){throw 'tar append failed'}
 & $tar -tvf server.tar
 node -e "const fs=require('fs');fs.writeFileSync(process.argv[1],require('zlib').gzipSync(fs.readFileSync('server.tar'),{level:9}))" $asset
 if($LASTEXITCODE){throw 'gzip failed'}
 }finally{Pop-Location}
}else{
 $asset="$out/Campfire-$role.zip"
 Compress-Archive -LiteralPath "$stage/$file","$stage/START.txt","$stage/SETUP.md","$stage/THIRD-PARTY.txt","$stage/LICENSE" -DestinationPath $asset -CompressionLevel Optimal -Force
}
$name=Split-Path $asset -Leaf
$assets[$name]=[ordered]@{size=(Get-Item $asset).Length;sha256=(Get-FileHash $asset).Hash.ToLowerInvariant();binary=(Get-FileHash $item[2]).Hash.ToLowerInvariant()}
$files+=$asset
$test=(New-Item -ItemType Directory -Force "$base/verify-$role").FullName
tar.exe -xf $asset -C $test
if($LASTEXITCODE -or (Get-ChildItem -LiteralPath $test).Count -ne 5 -or (Get-FileHash "$test/$file").Hash -ne (Get-FileHash $item[2]).Hash){throw "Mismatch $file"}
}

$manifest=[ordered]@{schema=1;repo='Framsix/campfire';version=$version;notes=$notesText;assets=$assets}
$json="$out/update.json"
[IO.File]::WriteAllText($json,($manifest|ConvertTo-Json -Depth 6))
$public=[IO.File]::ReadAllBytes((Resolve-Path src/release.pub))
$key=Join-Path $env:LOCALAPPDATA 'CampfireSigning/release-v1.dpapi'
$secret=[Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($key),$public,'CurrentUser')
try {
    [Convert]::ToBase64String($secret) | node tools/sign.cjs $json
    if($LASTEXITCODE){throw 'Signing failed'}
}finally{[Array]::Clear($secret,0,$secret.Length)}
$files+=@($json,"$json.sig")
$files|Get-FileHash|ForEach-Object {$_.Hash.ToLowerInvariant()+'  '+(Split-Path $_.Path -Leaf)}|Set-Content "$out/SHA256.txt" -Encoding ascii
Write-Output "Verified and signed $version"
}finally{
    Pop-Location
    $tmp=[IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
    if((Split-Path $base -Parent) -eq $tmp -and (Split-Path $base -Leaf) -match '^[a-f0-9-]{36}$' -and (Resolve-Path -LiteralPath $base).Path -eq $base){
        Remove-Item -LiteralPath $base -Recurse -Force
    }
}
