param([Parameter(Mandatory)][string]$File)
$ErrorActionPreference = 'Stop'
$dir = "$env:RUNNER_TEMP\signing"
& $env:SIGNTOOL sign /fd SHA256 /tr http://timestamp.acs.microsoft.com /td SHA256 /dlib "$dir\bin\x64\Azure.CodeSigning.Dlib.dll" /dmdf "$dir\metadata.json" $File
if ($LASTEXITCODE) { throw "Signing failed: $File" }
& $env:SIGNTOOL verify /pa /tw /v $File
if ($LASTEXITCODE) { throw "Signature verification failed: $File" }
