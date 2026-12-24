# Makes the Windows installer from the folder that scripts/portable-windows.sh made.
# usage: scripts\build-msi.ps1 <the folder> <where the .msi goes> [-Wix <folder with WiX 3>]
param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][string]$Out, [string]$Wix = 'tools\wix3')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$version = (Select-String '^version = "(.+)"' (Join-Path $root 'Cargo.toml') | Select-Object -First 1).Matches.Groups[1].Value
$Folder = (Resolve-Path $Folder).Path
$Wix = (Resolve-Path $Wix).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
if (-not (Test-Path "$Folder\bin\Soranix.exe")) { throw "No Soranix in $Folder" }
if (Test-Path "$Folder\Soranix Data") { throw "$Folder was used: somebody's settings are in it" }

$obj = Join-Path ([IO.Path]::GetTempPath()) "soranix-msi-$PID"
New-Item -ItemType Directory -Force "$obj\files" | Out-Null
try {
    # All but the portable version's start file, and with the mark by which the updater knows that the
    # installer has to do its work (src/desktop/update.rs).
    Get-ChildItem $Folder | Where-Object Name -ne 'Start Soranix.cmd' | Copy-Item -Destination "$obj\files" -Recurse
    New-Item -ItemType Directory -Force "$obj\files\share\soranix" | Out-Null
    [IO.File]::WriteAllText("$obj\files\share\soranix\installed", "msi`n")

    & "$Wix\heat.exe" dir "$obj\files" -nologo -cg AppFiles -dr INSTALLFOLDER -srd -gg -sfrag -sreg -var var.SourceDir -out "$obj\files.wxs"
    if ($LASTEXITCODE) { throw 'heat failed' }
    # heat makes a component of every file, and Windows takes its time with each of them. One for every
    # folder is enough: a new version always replaces all of them.
    $list = [xml](Get-Content "$obj\files.wxs" -Raw)
    $names = New-Object Xml.XmlNamespaceManager $list.NameTable
    $names.AddNamespace('w', $list.DocumentElement.NamespaceURI)
    $gone = @{}
    foreach ($dir in $list.SelectNodes('//*[w:Component]', $names)) {
        $first, $others = @($dir.SelectNodes('w:Component', $names))
        $first.SetAttribute('Win64', 'yes')
        foreach ($c in $others) {
            foreach ($file in @($c.SelectNodes('w:File', $names))) {
                $file.RemoveAttribute('KeyPath')
                [void]$first.AppendChild($file)
            }
            if ($c.HasChildNodes) { throw "Something else than files in $($c.Id)" }
            $gone[$c.Id] = 1
            [void]$dir.RemoveChild($c)
        }
    }
    foreach ($ref in @($list.SelectNodes('//w:ComponentRef', $names))) {
        if ($gone[$ref.Id]) { [void]$ref.ParentNode.RemoveChild($ref) }
    }
    $list.Save("$obj\files.wxs")

    & "$Wix\candle.exe" -nologo -arch x64 -ext WixUIExtension -ext WixUtilExtension `
        "-dSourceDir=$obj\files" "-dVersion=$version" "-dIconFile=$root\crates\soranix-native\assets\icons\soranix.ico" `
        "-dLicenseFile=$root\installer\License.rtf" -out "$obj\" "$root\installer\Soranix.wxs" "$obj\files.wxs"
    if ($LASTEXITCODE) { throw 'candle failed' }

    # (without ICE validation: it doesn't understand files in the user's own folder)
    $msi = "$Out\Soranix-Rust-$version-windows-x64.msi"
    & "$Wix\light.exe" -nologo -sval -ext WixUIExtension -ext WixUtilExtension -spdb -out $msi "$obj\Soranix.wixobj" "$obj\files.wixobj"
    if ($LASTEXITCODE) { throw 'light failed' }
    $hash = (Get-FileHash $msi -Algorithm SHA256).Hash.ToLower()
    [IO.File]::WriteAllText("$msi.sha256", "$hash  $(Split-Path -Leaf $msi)`n")
    '{0}: {1:N0} MB' -f $msi, ((Get-Item $msi).Length / 1MB)
} finally {
    Remove-Item $obj -Recurse -Force
}
